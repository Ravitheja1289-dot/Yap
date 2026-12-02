//! # Storage Manager Module
//!
//! Provides thread-safe, 100% local-first ACID persistence backed by SQLite in
//! Write-Ahead Logging (WAL) mode (`yap.sqlite`), with transparent one-time migration
//! from legacy JSON files (`history.json`, `dictionary.json`, `settings.json`):
//! - Transcription history (`history` table + `has_reverted_ai` & telemetry)
//! - Custom vocabulary, snippets, and auto-learned edits (`dictionary` table)
//! - User settings and preferences (`settings` table)
//! - Quick voice notes (`notes` table)
//!
//! Persists to `%LOCALAPPDATA%\Yap\yap.sqlite` (with fallback to user home or cwd).

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

/// Maximum number of unstarred transcription history entries retained on disk and in memory.
///
/// Starred/bookmarked entries are exempt from this cap so user bookmarks are never evicted.
const MAX_UNSTARRED_HISTORY_ITEMS: usize = 2000;

/// Millisecond latency breakdown across pipeline stages.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct LatencyBreakdown {
    /// Audio buffer capture and preprocessing latency in ms.
    #[serde(default)]
    pub audio_ms: f64,
    /// Speech recognition model inference latency in ms.
    #[serde(default)]
    pub stt_ms: f64,
    /// Post-processing and normalization latency in ms.
    #[serde(default)]
    pub normalization_ms: f64,
    /// Synthetic caret injection latency in ms.
    #[serde(default)]
    pub injection_ms: f64,
    /// Total round-trip pipeline latency in ms.
    #[serde(default)]
    pub total_ms: f64,
}

/// Transcription history record persisted to SQLite (`history` table).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HistoryItem {
    /// Unique identifier for the transcription entry (e.g., "hist-1700000000000").
    pub id: String,
    /// Polished, normalized transcription text.
    #[serde(alias = "polishedText")]
    pub text: String,
    /// Raw unformatted transcription text directly from STT engine.
    #[serde(default, alias = "rawTranscript")]
    pub raw_text: String,
    /// Milliseconds since UNIX epoch when transcription occurred.
    pub timestamp: u64,
    /// Speech audio duration in seconds.
    #[serde(default)]
    pub duration_seconds: f64,
    /// Total word count of the final transcription.
    #[serde(default)]
    pub word_count: usize,
    /// Title or executable of target foreground application at injection time.
    #[serde(default = "default_target_app", alias = "targetApp")]
    pub target_app: String,
    /// Processing mode applied (e.g., "AUTO_POLISH", "RAW", "CODE", "FORMAL").
    #[serde(default = "default_mode")]
    pub mode: String,
    /// Whether this transcription item is starred/bookmarked by the user.
    #[serde(default, alias = "starred")]
    pub is_starred: bool,
    /// Whether the user toggled back to inspecting/using the unpolished raw transcript.
    #[serde(default, alias = "hasRevertedAi")]
    pub has_reverted_ai: bool,
    /// Optional UIA post-paste verification outcome.
    #[serde(
        default,
        alias = "verificationStatus",
        skip_serializing_if = "Option::is_none"
    )]
    pub verification_status: Option<String>,
    /// Millisecond latency profile across the end-to-end voice processing pipeline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latency: Option<LatencyBreakdown>,
}

fn default_target_app() -> String {
    "Active Window".to_string()
}

fn default_mode() -> String {
    "AUTO_POLISH".to_string()
}

/// Custom vocabulary, snippet macro, or auto-learned correction entry persisted to SQLite (`dictionary` table).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DictionaryItem {
    /// Unique identifier.
    #[serde(default = "default_dict_id")]
    pub id: String,
    /// Target spoken word, acronym, or trigger token.
    pub word: String,
    /// Replacement or expanded text snippet.
    pub replacement: String,
    /// Flag indicating whether this item represents a multi-word or multi-line snippet.
    #[serde(default)]
    pub is_snippet: bool,
    /// Origin of entry (`"USER"` for manual entries, `"USER_EDITS"` for auto-learned corrections).
    #[serde(default = "default_dict_source")]
    pub source: String,
    /// Number of times this dictionary entry has been applied or reinforced.
    #[serde(default, alias = "frequencyUsed")]
    pub frequency_used: u32,
    /// Epoch milliseconds when this entry was last modified or reinforced.
    #[serde(default, alias = "lastUsed", skip_serializing_if = "Option::is_none")]
    pub last_used: Option<u64>,
}

fn default_dict_source() -> String {
    "USER".to_string()
}

fn default_dict_id() -> String {
    format!("dict-{}", now_epoch_ms())
}

/// Persisted quick-note entry for Voice Notes inside Studio.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NoteItem {
    /// Unique identifier.
    pub id: String,
    /// Short note title.
    #[serde(default)]
    pub title: String,
    /// Markdown / plain-text note body.
    pub content: String,
    /// Creation time in epoch milliseconds.
    pub created_at: u64,
    /// Last modification time in epoch milliseconds.
    pub updated_at: u64,
    /// Whether this note is pinned at the top.
    #[serde(default)]
    pub is_pinned: bool,
}

/// User configuration and system preferences persisted to SQLite (`settings` table).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    /// Active dictation post-processing mode ("AUTO_POLISH", "RAW", "CODE", "FORMAL").
    #[serde(default = "default_active_mode", alias = "dictationMode", alias = "dictation_mode")]
    pub active_mode: String,
    /// Configured global push-to-talk hotkey combination.
    #[serde(default = "default_hotkey")]
    pub hotkey: String,
    /// VAD silence threshold amplitude (0.00 to 1.00).
    #[serde(default = "default_silence_threshold", alias = "silenceThreshold")]
    pub silence_threshold: f64,
    /// Whether Yap launches automatically on operating system startup.
    #[serde(default = "default_launch_on_startup", alias = "launchOnStartup")]
    pub launch_on_startup: bool,
    /// Selected audio input capture device identifier.
    #[serde(default = "default_audio_device", alias = "audioDevice")]
    pub audio_device: String,
    /// Active Whisper speech recognition model identifier.
    #[serde(default = "default_ai_model", alias = "aiModel")]
    pub ai_model: String,
    /// Whether transcribed text is automatically pasted to the active caret.
    #[serde(default = "default_auto_paste", alias = "autoPaste")]
    pub auto_paste: bool,
    /// Whether audio feedback sounds are played on recording start/stop.
    #[serde(default = "default_sound_effects", alias = "soundEffects")]
    pub sound_effects: bool,
    /// Whether the floating HUD overlay stays always on top.
    #[serde(default = "default_widget_always_on_top", alias = "widgetAlwaysOnTop")]
    pub widget_always_on_top: bool,
    /// Whether automatic punctuation restoration is enabled during post-processing.
    #[serde(default = "default_true", alias = "autoPunctuation")]
    pub auto_punctuation: bool,
    /// Whether spoken number formatting is enabled during post-processing.
    #[serde(default = "default_true", alias = "formatNumbers")]
    pub format_numbers: bool,
    /// Whether zero retention (ephemeral mode) is active. When true, transcription history is not saved to disk.
    #[serde(default = "default_zero_retention", alias = "zeroRetention")]
    pub zero_retention: bool,
    /// Number of days to retain transcription history items before pruning (0 = indefinite).
    #[serde(default = "default_retention_days", alias = "retentionDays")]
    pub retention_days: u32,
    /// Optional strictly-loopback local SLM base URL (e.g. `http://127.0.0.1:11434`) for Command Mode.
    #[serde(default, alias = "localLlmUrl", skip_serializing_if = "Option::is_none")]
    pub local_llm_url: Option<String>,
}

fn default_active_mode() -> String {
    "AUTO_POLISH".to_string()
}

fn default_hotkey() -> String {
    "Caps Lock (Hold to Dictate)".to_string()
}

fn default_silence_threshold() -> f64 {
    0.03
}

fn default_launch_on_startup() -> bool {
    false
}

fn default_audio_device() -> String {
    "Default Mic (System Default)".to_string()
}

fn default_ai_model() -> String {
    "large-v3-turbo-q5_0".to_string()
}

fn default_auto_paste() -> bool {
    true
}

fn default_sound_effects() -> bool {
    true
}

fn default_widget_always_on_top() -> bool {
    true
}

fn default_zero_retention() -> bool {
    false
}

fn default_retention_days() -> u32 {
    30
}

fn default_true() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            active_mode: default_active_mode(),
            hotkey: default_hotkey(),
            silence_threshold: default_silence_threshold(),
            launch_on_startup: default_launch_on_startup(),
            audio_device: default_audio_device(),
            ai_model: default_ai_model(),
            auto_paste: default_auto_paste(),
            sound_effects: default_sound_effects(),
            widget_always_on_top: default_widget_always_on_top(),
            auto_punctuation: default_true(),
            format_numbers: default_true(),
            zero_retention: default_zero_retention(),
            retention_days: default_retention_days(),
            local_llm_url: None,
        }
    }
}

struct StorageState {
    history: Vec<HistoryItem>,
    dictionary: Vec<DictionaryItem>,
    settings: Settings,
    notes: Vec<NoteItem>,
}

fn now_epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Thread-safe Storage Manager backed by local SQLite WAL (`yap.sqlite`) with
/// an in-memory read cache (`RwLock`) and monotonic [`AtomicU64`] dictionary versioning.
#[derive(Clone)]
pub struct StorageManager {
    base_dir: PathBuf,
    db_path: PathBuf,
    conn: Arc<Mutex<Connection>>,
    inner: Arc<RwLock<StorageState>>,
    dict_version: Arc<AtomicU64>,
}

impl StorageManager {
    /// Creates a new `StorageManager` bound to the designated application name.
    ///
    /// Resolves local storage directory via `%LOCALAPPDATA%\<app_name>`,
    /// falling back to user home or current directory.
    pub fn new(app_name: &str) -> Self {
        let base_dir = Self::resolve_storage_dir(app_name);
        Self::with_dir(base_dir)
    }

    /// Creates a `StorageManager` using an explicit root directory backed by `<base_dir>/yap.sqlite`.
    ///
    /// Configures WAL journal mode, initializes normalized schema, automatically migrates legacy
    /// `settings.json` / `history.json` / `dictionary.json` if present, applies startup
    /// `retention_days` pruning, enforces [`MAX_UNSTARRED_HISTORY_ITEMS`], and loads state into memory.
    pub fn with_dir(base_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&base_dir);
        let db_path = base_dir.join("yap.sqlite");

        let mut conn = Connection::open(&db_path)
            .unwrap_or_else(|_| Connection::open_in_memory().expect("in-memory sqlite fallback"));

        Self::init_sqlite(&conn);

        // Migrate any legacy JSON files present (and allow re-importing if a table is still empty
        // and the corresponding JSON file exists on disk).
        let settings = Self::load_or_migrate_settings(&mut conn, &base_dir);
        let history = Self::load_or_migrate_history(&mut conn, &base_dir, settings.retention_days);
        let dictionary = Self::load_or_migrate_dictionary(&mut conn, &base_dir);
        let notes = Self::load_notes_from_db(&conn);

        let state = StorageState {
            history,
            dictionary,
            settings,
            notes,
        };

        Self {
            base_dir,
            db_path,
            conn: Arc::new(Mutex::new(conn)),
            inner: Arc::new(RwLock::new(state)),
            dict_version: Arc::new(AtomicU64::new(1)),
        }
    }

    /// Resolves the canonical application directory path.
    pub fn resolve_storage_dir(app_name: &str) -> PathBuf {
        let base_dir = if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            PathBuf::from(local_app_data).join(app_name)
        } else if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
            PathBuf::from(home).join(format!(".{}", app_name.to_lowercase()))
        } else if let Ok(cwd) = std::env::current_dir() {
            cwd.join(app_name)
        } else {
            PathBuf::from(".")
        };

        let _ = fs::create_dir_all(&base_dir);
        base_dir
    }

    /// Returns the resolved directory where `yap.sqlite` is persisted.
    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    /// Returns the path to `yap.sqlite`.
    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    fn init_sqlite(conn: &Connection) {
        let _ = conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA auto_vacuum = INCREMENTAL;
            PRAGMA busy_timeout = 5000;

            CREATE TABLE IF NOT EXISTS history (
                id TEXT PRIMARY KEY,
                text TEXT NOT NULL,
                raw_text TEXT NOT NULL,
                timestamp INTEGER NOT NULL,
                duration_seconds REAL NOT NULL,
                word_count INTEGER NOT NULL,
                target_app TEXT NOT NULL,
                mode TEXT NOT NULL,
                is_starred INTEGER NOT NULL DEFAULT 0,
                has_reverted_ai INTEGER NOT NULL DEFAULT 0,
                verification_status TEXT,
                latency_json TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_history_ts_starred
                ON history(timestamp DESC, is_starred);

            CREATE TABLE IF NOT EXISTS dictionary (
                id TEXT PRIMARY KEY,
                word TEXT NOT NULL UNIQUE COLLATE NOCASE,
                replacement TEXT NOT NULL,
                is_snippet INTEGER NOT NULL DEFAULT 0,
                source TEXT NOT NULL DEFAULT 'USER',
                frequency_used INTEGER NOT NULL DEFAULT 0,
                last_used INTEGER
            );

            CREATE TABLE IF NOT EXISTS settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                settings_json TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS notes (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                content TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                is_pinned INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS metadata (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            "#,
        );
    }

    /// Runs `PRAGMA incremental_vacuum(pages)` to reclaim freed SQLite pages without blocking.
    pub fn vacuum_incremental(&self) {
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute_batch("PRAGMA incremental_vacuum(64);");
        }
    }

    // =========================================================================
    // History Persistence Methods
    // =========================================================================

    /// Returns all persisted transcription history items, newest first.
    pub fn get_history(&self) -> Vec<HistoryItem> {
        self.inner
            .read()
            .map(|s| s.history.clone())
            .unwrap_or_default()
    }

    /// Saves or updates a transcription history item, persisting atomically to SQLite WAL.
    ///
    /// Enforces [`MAX_UNSTARRED_HISTORY_ITEMS`] by evicting oldest unstarred entries while
    /// preserving all starred entries.
    pub fn save_history_item(&self, mut item: HistoryItem) {
        if item.id.is_empty() {
            item.id = format!("hist-{}", item.timestamp);
        }
        if item.raw_text.is_empty() {
            item.raw_text = item.text.clone();
        }
        if item.word_count == 0 && !item.text.is_empty() {
            item.word_count = item.text.split_whitespace().count();
        }

        let dropped_ids: Vec<String> = {
            let mut guard = match self.inner.write() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };

            if let Some(existing) = guard.history.iter_mut().find(|h| h.id == item.id) {
                *existing = item.clone();
            } else {
                guard.history.insert(0, item.clone());
            }

            Self::enforce_history_cap_returning_dropped(&mut guard.history)
        };

        if let Ok(mut conn) = self.conn.lock() {
            if let Ok(tx) = conn.transaction() {
                let _ = Self::upsert_history_tx(&tx, &item);
                for dropped in &dropped_ids {
                    let _ = tx.execute("DELETE FROM history WHERE id = ?1", params![dropped]);
                }
                let _ = tx.commit();
            }
            if !dropped_ids.is_empty() {
                let _ = conn.execute_batch("PRAGMA incremental_vacuum(32);");
            }
        }
    }

    /// Deletes a transcription history item by ID from memory and SQLite WAL.
    pub fn delete_history_item(&self, id: &str) {
        {
            let mut guard = match self.inner.write() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.history.retain(|h| h.id != id);
        }

        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute("DELETE FROM history WHERE id = ?1", params![id]);
            let _ = conn.execute_batch("PRAGMA incremental_vacuum(32);");
        }
    }

    /// Toggles the starred status of a history item and returns its new starred state.
    pub fn toggle_star_history_item(&self, id: &str) -> bool {
        let new_starred = {
            let mut guard = match self.inner.write() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };

            let mut starred_state = false;
            if let Some(item) = guard.history.iter_mut().find(|h| h.id == id) {
                item.is_starred = !item.is_starred;
                starred_state = item.is_starred;
            }
            starred_state
        };

        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "UPDATE history SET is_starred = ?1 WHERE id = ?2",
                params![i64::from(new_starred), id],
            );
        }
        new_starred
    }

    /// Toggles `has_reverted_ai` on a history item so users can compare/prefer raw transcript vs polished text.
    pub fn toggle_revert_ai_history_item(&self, id: &str) -> bool {
        let new_reverted = {
            let mut guard = match self.inner.write() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };
            let mut reverted_state = false;
            if let Some(item) = guard.history.iter_mut().find(|h| h.id == id) {
                item.has_reverted_ai = !item.has_reverted_ai;
                reverted_state = item.has_reverted_ai;
            }
            reverted_state
        };

        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "UPDATE history SET has_reverted_ai = ?1 WHERE id = ?2",
                params![i64::from(new_reverted), id],
            );
        }
        new_reverted
    }

    /// Clears all transcription history items from memory and SQLite, reclaiming freed pages.
    pub fn clear_history(&self) {
        {
            let mut guard = match self.inner.write() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.history.clear();
        }
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute("DELETE FROM history", []);
            let _ = conn.execute_batch("PRAGMA incremental_vacuum(128);");
        }
    }

    /// Prunes expired unstarred transcription history entries older than `retention_days`
    /// from both memory and SQLite, reclaiming freed pages if any rows were removed.
    ///
    /// A `retention_days` value of `0` disables age-based pruning.
    pub fn prune_history_by_retention(&self, retention_days: u32) {
        if retention_days == 0 {
            return;
        }

        let cutoff_ms = Self::retention_cutoff_ms(retention_days);
        {
            let mut guard = match self.inner.write() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard
                .history
                .retain(|item| item.is_starred || item.timestamp >= cutoff_ms);
        }

        if let Ok(conn) = self.conn.lock() {
            if Self::delete_expired_history_from_db(&conn, cutoff_ms) > 0 {
                let _ = conn.execute_batch("PRAGMA incremental_vacuum(64);");
            }
        }
    }

    // =========================================================================
    // Dictionary & Auto-Learned Vocabulary Persistence Methods
    // =========================================================================

    /// Returns a monotonically increasing version number for the custom dictionary.
    pub fn dictionary_version(&self) -> u64 {
        self.dict_version.load(Ordering::Acquire)
    }

    /// Returns the list of custom vocabulary words and snippet expansions.
    pub fn get_dictionary(&self) -> Vec<DictionaryItem> {
        self.inner
            .read()
            .map(|s| s.dictionary.clone())
            .unwrap_or_default()
    }

    /// Saves or updates a manual (`"USER"`) custom vocabulary word or snippet expansion.
    pub fn save_dictionary_word(&self, word: &str, replacement: &str) {
        self.save_dictionary_word_with_options(word, replacement, None, "USER");
    }

    /// Saves or updates a vocabulary word or snippet with an explicit origin tag
    /// (`"USER"` or `"USER_EDITS"`), incrementing `frequency_used` and bumping [`Self::dictionary_version`].
    pub fn save_dictionary_word_with_source(&self, word: &str, replacement: &str, source: &str) {
        self.save_dictionary_word_with_options(word, replacement, None, source);
    }

    /// Saves or updates a vocabulary word or snippet with an optional explicit `is_snippet`
    /// classification and origin tag (`"USER"` or `"USER_EDITS"`), incrementing
    /// `frequency_used` and bumping [`Self::dictionary_version`].
    ///
    /// When `is_snippet` is `None`, snippet classification is inferred when `replacement`
    /// contains a newline or more than three whitespace-delimited words.
    pub fn save_dictionary_word_with_options(
        &self,
        word: &str,
        replacement: &str,
        is_snippet: Option<bool>,
        source: &str,
    ) {
        let trimmed_word = word.trim();
        let trimmed_replacement = replacement.trim();
        if trimmed_word.is_empty() || trimmed_replacement.is_empty() {
            return;
        }

        let now = now_epoch_ms();
        let is_snippet = is_snippet.unwrap_or_else(|| {
            trimmed_replacement.contains('\n')
                || trimmed_replacement.split_whitespace().count() > 3
        });

        let saved_item: DictionaryItem = {
            let mut guard = match self.inner.write() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };

            let item = if let Some(existing) = guard
                .dictionary
                .iter_mut()
                .find(|item| item.word.eq_ignore_ascii_case(trimmed_word))
            {
                existing.replacement = trimmed_replacement.to_string();
                existing.is_snippet = is_snippet;
                existing.frequency_used = existing.frequency_used.saturating_add(1);
                existing.last_used = Some(now);
                // Manual USER edits take ownership over previous USER_EDITS auto-learns
                if source == "USER" {
                    existing.source = "USER".to_string();
                }
                existing.clone()
            } else {
                let new_item = DictionaryItem {
                    id: format!("dict-{now}-{}", guard.dictionary.len()),
                    word: trimmed_word.to_string(),
                    replacement: trimmed_replacement.to_string(),
                    is_snippet,
                    source: source.to_string(),
                    frequency_used: 1,
                    last_used: Some(now),
                };
                guard.dictionary.push(new_item.clone());
                new_item
            };

            self.dict_version.fetch_add(1, Ordering::Release);
            item
        };

        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                r#"
                INSERT INTO dictionary (id, word, replacement, is_snippet, source, frequency_used, last_used)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                ON CONFLICT(word) DO UPDATE SET
                    replacement = excluded.replacement,
                    is_snippet = excluded.is_snippet,
                    source = CASE WHEN excluded.source = 'USER' THEN 'USER' ELSE dictionary.source END,
                    frequency_used = excluded.frequency_used,
                    last_used = excluded.last_used
                "#,
                params![
                    saved_item.id,
                    saved_item.word,
                    saved_item.replacement,
                    i64::from(saved_item.is_snippet),
                    saved_item.source,
                    saved_item.frequency_used as i64,
                    saved_item.last_used.map(|t| t as i64),
                ],
            );
        }
    }

    /// Removes a vocabulary word or snippet by word trigger or item ID.
    pub fn delete_dictionary_word(&self, word: &str) {
        let trimmed = word.trim();
        {
            let mut guard = match self.inner.write() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };

            guard.dictionary.retain(|item| {
                !item.word.eq_ignore_ascii_case(trimmed) && item.id != trimmed
            });

            self.dict_version.fetch_add(1, Ordering::Release);
        }

        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "DELETE FROM dictionary WHERE lower(word) = lower(?1) OR id = ?1",
                params![trimmed],
            );
        }
    }

    // =========================================================================
    // Settings Persistence Methods
    // =========================================================================

    /// Returns the active user settings snapshot.
    pub fn get_settings(&self) -> Settings {
        self.inner
            .read()
            .map(|s| s.settings.clone())
            .unwrap_or_default()
    }

    /// Persists updated user configuration to SQLite WAL and immediately applies
    /// history retention pruning when `retention_days > 0`.
    pub fn save_settings(&self, settings: Settings) {
        let retention_days = settings.retention_days;
        let json = serde_json::to_string(&settings).unwrap_or_else(|_| "{}".to_string());
        {
            let mut guard = match self.inner.write() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.settings = settings;
        }

        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                r#"
                INSERT INTO settings (id, settings_json, updated_at)
                VALUES (1, ?1, ?2)
                ON CONFLICT(id) DO UPDATE SET
                    settings_json = excluded.settings_json,
                    updated_at = excluded.updated_at
                "#,
                params![json, now_epoch_ms() as i64],
            );
        }

        if retention_days > 0 {
            self.prune_history_by_retention(retention_days);
        }
    }

    // =========================================================================
    // Quick Notes Persistence Methods
    // =========================================================================

    /// Returns all persisted voice notes ordered pinned-first then most recently updated.
    pub fn get_notes(&self) -> Vec<NoteItem> {
        self.inner
            .read()
            .map(|s| s.notes.clone())
            .unwrap_or_default()
    }

    /// Creates or updates a quick note entry in SQLite WAL.
    pub fn save_note(&self, mut note: NoteItem) -> NoteItem {
        let now = now_epoch_ms();
        if note.id.trim().is_empty() {
            note.id = format!("note-{now}");
        }
        if note.created_at == 0 {
            note.created_at = now;
        }
        note.updated_at = now;

        {
            let mut guard = match self.inner.write() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };
            if let Some(existing) = guard.notes.iter_mut().find(|n| n.id == note.id) {
                *existing = note.clone();
            } else {
                guard.notes.insert(0, note.clone());
            }
            guard.notes.sort_by(|a, b| {
                b.is_pinned
                    .cmp(&a.is_pinned)
                    .then_with(|| b.updated_at.cmp(&a.updated_at))
            });
        }

        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                r#"
                INSERT INTO notes (id, title, content, created_at, updated_at, is_pinned)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                ON CONFLICT(id) DO UPDATE SET
                    title = excluded.title,
                    content = excluded.content,
                    updated_at = excluded.updated_at,
                    is_pinned = excluded.is_pinned
                "#,
                params![
                    note.id,
                    note.title,
                    note.content,
                    note.created_at as i64,
                    note.updated_at as i64,
                    i64::from(note.is_pinned),
                ],
            );
        }

        note
    }

    /// Deletes a note by ID.
    pub fn delete_note(&self, id: &str) {
        {
            let mut guard = match self.inner.write() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.notes.retain(|n| n.id != id);
        }

        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute("DELETE FROM notes WHERE id = ?1", params![id]);
        }
    }

    // =========================================================================
    // Internal SQLite Helpers & Legacy JSON Migration
    // =========================================================================

    fn upsert_history_tx(tx: &rusqlite::Transaction<'_>, item: &HistoryItem) -> rusqlite::Result<()> {
        let latency_json = item
            .latency
            .as_ref()
            .and_then(|l| serde_json::to_string(l).ok());
        tx.execute(
            r#"
            INSERT INTO history (
                id, text, raw_text, timestamp, duration_seconds, word_count,
                target_app, mode, is_starred, has_reverted_ai, verification_status, latency_json
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
            ON CONFLICT(id) DO UPDATE SET
                text = excluded.text,
                raw_text = excluded.raw_text,
                timestamp = excluded.timestamp,
                duration_seconds = excluded.duration_seconds,
                word_count = excluded.word_count,
                target_app = excluded.target_app,
                mode = excluded.mode,
                is_starred = excluded.is_starred,
                has_reverted_ai = excluded.has_reverted_ai,
                verification_status = excluded.verification_status,
                latency_json = excluded.latency_json
            "#,
            params![
                item.id,
                item.text,
                item.raw_text,
                item.timestamp as i64,
                item.duration_seconds,
                item.word_count as i64,
                item.target_app,
                item.mode,
                i64::from(item.is_starred),
                i64::from(item.has_reverted_ai),
                item.verification_status,
                latency_json,
            ],
        )?;
        Ok(())
    }

    /// Enforces [`MAX_UNSTARRED_HISTORY_ITEMS`], returning the IDs of evicted entries.
    fn enforce_history_cap_returning_dropped(history: &mut Vec<HistoryItem>) -> Vec<String> {
        let unstarred_count = history.iter().filter(|item| !item.is_starred).count();
        if unstarred_count <= MAX_UNSTARRED_HISTORY_ITEMS {
            return Vec::new();
        }

        let mut unstarred_indices: Vec<(u64, usize)> = history
            .iter()
            .enumerate()
            .filter(|(_, item)| !item.is_starred)
            .map(|(idx, item)| (item.timestamp, idx))
            .collect();

        unstarred_indices.select_nth_unstable_by(MAX_UNSTARRED_HISTORY_ITEMS, |a, b| {
            b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1))
        });

        let mut keep = vec![true; history.len()];
        let mut dropped_ids = Vec::with_capacity(unstarred_indices.len() - MAX_UNSTARRED_HISTORY_ITEMS);
        for &(_, idx) in &unstarred_indices[MAX_UNSTARRED_HISTORY_ITEMS..] {
            keep[idx] = false;
            dropped_ids.push(history[idx].id.clone());
        }

        let mut idx = 0usize;
        history.retain(|_| {
            let retain_item = keep[idx];
            idx += 1;
            retain_item
        });
        dropped_ids
    }

    fn read_json_file<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
        if !path.exists() {
            return None;
        }
        let mut file = File::open(path).ok()?;
        let mut content = String::new();
        file.read_to_string(&mut content).ok()?;
        if content.trim().is_empty() {
            return None;
        }
        serde_json::from_str(&content).ok()
    }

    fn mark_legacy_migrated(path: &Path) {
        let migrated = PathBuf::from(format!("{}.migrated", path.display()));
        if path.exists() && !migrated.exists() {
            let _ = fs::rename(path, &migrated);
        }
    }

    fn load_or_migrate_settings(conn: &mut Connection, base_dir: &Path) -> Settings {
        let existing_json: Option<String> = conn
            .query_row(
                "SELECT settings_json FROM settings WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .unwrap_or(None);

        if let Some(raw) = existing_json {
            if let Ok(settings) = serde_json::from_str::<Settings>(&raw) {
                return settings;
            }
        }

        let json_path = base_dir.join("settings.json");
        let settings = Self::read_json_file::<Settings>(&json_path).unwrap_or_default();
        if json_path.exists() {
            Self::mark_legacy_migrated(&json_path);
        }

        let serialized = serde_json::to_string(&settings).unwrap_or_else(|_| "{}".to_string());
        let _ = conn.execute(
            "INSERT OR REPLACE INTO settings (id, settings_json, updated_at) VALUES (1, ?1, ?2)",
            params![serialized, now_epoch_ms() as i64],
        );

        settings
    }

    fn retention_cutoff_ms(retention_days: u32) -> u64 {
        now_epoch_ms().saturating_sub((retention_days as u64).saturating_mul(86_400_000))
    }

    fn delete_expired_history_from_db(conn: &Connection, cutoff_ms: u64) -> usize {
        conn.execute(
            "DELETE FROM history WHERE is_starred = 0 AND timestamp < ?1",
            params![cutoff_ms as i64],
        )
        .unwrap_or(0)
    }

    fn load_or_migrate_history(
        conn: &mut Connection,
        base_dir: &Path,
        retention_days: u32,
    ) -> Vec<HistoryItem> {
        let db_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM history", [], |row| row.get(0))
            .unwrap_or(0);

        let json_path = base_dir.join("history.json");
        if db_count == 0 && json_path.exists() {
            if let Some(mut legacy_items) = Self::read_json_file::<Vec<HistoryItem>>(&json_path) {
                for item in &mut legacy_items {
                    if item.id.is_empty() {
                        item.id = format!("hist-{}", item.timestamp);
                    }
                    if item.raw_text.is_empty() {
                        item.raw_text = item.text.clone();
                    }
                }
                if let Ok(tx) = conn.transaction() {
                    for item in &legacy_items {
                        let _ = Self::upsert_history_tx(&tx, item);
                    }
                    let _ = tx.commit();
                }
                Self::mark_legacy_migrated(&json_path);
            }
        }

        let mut pruned_any = false;
        if retention_days > 0 {
            let cutoff_ms = Self::retention_cutoff_ms(retention_days);
            pruned_any |= Self::delete_expired_history_from_db(conn, cutoff_ms) > 0;
        }

        let mut items = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT id, text, raw_text, timestamp, duration_seconds, word_count,
                    target_app, mode, is_starred, has_reverted_ai, verification_status, latency_json
             FROM history ORDER BY timestamp DESC",
        ) {
            if let Ok(rows) = stmt.query_map([], |row| {
                let latency_raw: Option<String> = row.get(11)?;
                let latency = latency_raw.and_then(|s| serde_json::from_str(&s).ok());
                Ok(HistoryItem {
                    id: row.get(0)?,
                    text: row.get(1)?,
                    raw_text: row.get(2)?,
                    timestamp: row.get::<_, i64>(3)?.max(0) as u64,
                    duration_seconds: row.get(4)?,
                    word_count: row.get::<_, i64>(5)?.max(0) as usize,
                    target_app: row.get(6)?,
                    mode: row.get(7)?,
                    is_starred: row.get::<_, i64>(8)? != 0,
                    has_reverted_ai: row.get::<_, i64>(9)? != 0,
                    verification_status: row.get(10)?,
                    latency,
                })
            }) {
                for row in rows.flatten() {
                    items.push(row);
                }
            }
        }

        let dropped_ids = Self::enforce_history_cap_returning_dropped(&mut items);
        if !dropped_ids.is_empty() {
            if let Ok(tx) = conn.transaction() {
                for dropped in &dropped_ids {
                    let _ = tx.execute("DELETE FROM history WHERE id = ?1", params![dropped]);
                }
                let _ = tx.commit();
            }
            pruned_any = true;
        }

        if pruned_any {
            let _ = conn.execute_batch("PRAGMA incremental_vacuum(64);");
        }

        items
    }

    fn load_or_migrate_dictionary(conn: &mut Connection, base_dir: &Path) -> Vec<DictionaryItem> {
        let db_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM dictionary", [], |row| row.get(0))
            .unwrap_or(0);

        let is_seeded = conn
            .query_row(
                "SELECT value FROM metadata WHERE key = 'default_dictionary_seeded'",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .unwrap_or(None)
            .as_deref()
            == Some("1");

        let json_path = base_dir.join("dictionary.json");
        if db_count == 0 {
            let legacy_items = Self::read_json_file::<Vec<DictionaryItem>>(&json_path);
            let is_legacy = legacy_items.is_some();
            let seed_items = if let Some(legacy) = legacy_items {
                Some(legacy)
            } else if !is_seeded {
                Some(Self::default_dictionary_items())
            } else {
                None
            };

            if let Some(items_to_seed) = seed_items {
                if let Ok(tx) = conn.transaction() {
                    for entry in &items_to_seed {
                        let _ = tx.execute(
                            "INSERT OR IGNORE INTO dictionary (id, word, replacement, is_snippet, source, frequency_used, last_used)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                            params![
                                entry.id,
                                entry.word,
                                entry.replacement,
                                i64::from(entry.is_snippet),
                                entry.source,
                                entry.frequency_used as i64,
                                entry.last_used.map(|t| t as i64),
                            ],
                        );
                    }
                    let _ = tx.execute(
                        "INSERT OR REPLACE INTO metadata (key, value) VALUES ('default_dictionary_seeded', '1')",
                        [],
                    );
                    if tx.commit().is_ok() && is_legacy {
                        Self::mark_legacy_migrated(&json_path);
                    }
                }
            }
        } else if !is_seeded {
            let _ = conn.execute(
                "INSERT OR IGNORE INTO metadata (key, value) VALUES ('default_dictionary_seeded', '1')",
                [],
            );
        }

        let mut items = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT id, word, replacement, is_snippet, source, frequency_used, last_used
             FROM dictionary ORDER BY rowid ASC",
        ) {
            if let Ok(rows) = stmt.query_map([], |row| {
                Ok(DictionaryItem {
                    id: row.get(0)?,
                    word: row.get(1)?,
                    replacement: row.get(2)?,
                    is_snippet: row.get::<_, i64>(3)? != 0,
                    source: row.get(4)?,
                    frequency_used: row.get::<_, i64>(5)?.max(0) as u32,
                    last_used: row.get::<_, Option<i64>>(6)?.map(|v| v.max(0) as u64),
                })
            }) {
                for row in rows.flatten() {
                    items.push(row);
                }
            }
        }

        items
    }

    fn load_notes_from_db(conn: &Connection) -> Vec<NoteItem> {
        let mut items = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT id, title, content, created_at, updated_at, is_pinned
             FROM notes ORDER BY is_pinned DESC, updated_at DESC",
        ) {
            if let Ok(rows) = stmt.query_map([], |row| {
                Ok(NoteItem {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    content: row.get(2)?,
                    created_at: row.get::<_, i64>(3)?.max(0) as u64,
                    updated_at: row.get::<_, i64>(4)?.max(0) as u64,
                    is_pinned: row.get::<_, i64>(5)? != 0,
                })
            }) {
                for row in rows.flatten() {
                    items.push(row);
                }
            }
        }
        items
    }

    fn default_dictionary_items() -> Vec<DictionaryItem> {
        [
            ("dict-init-1", "Whisper", "Whisper"),
            ("dict-init-2", "Yap Studio", "Yap Studio"),
            ("dict-init-3", "Yap", "Yap"),
            ("dict-init-4", "Next.js", "Next.js"),
            ("dict-init-5", "TypeScript", "TypeScript"),
            ("dict-init-6", "JavaScript", "JavaScript"),
            ("dict-init-7", "Rust", "Rust"),
            ("dict-init-8", "Tauri", "Tauri"),
        ]
        .into_iter()
        .map(|(id, word, replacement)| DictionaryItem {
            id: id.to_string(),
            word: word.to_string(),
            replacement: replacement.to_string(),
            is_snippet: false,
            source: "USER".to_string(),
            frequency_used: 0,
            last_used: None,
        })
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn create_test_storage() -> (StorageManager, tempfile_test::TempDirGuard) {
        let count = TEST_COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let unique_name = format!(
            "yap_storage_test_{}_{}_{}",
            std::process::id(),
            count,
            now_epoch_ms()
        );
        let path = std::env::temp_dir().join(unique_name);
        let _ = fs::create_dir_all(&path);
        let manager = StorageManager::with_dir(path.clone());
        (manager, tempfile_test::TempDirGuard(path))
    }

    mod tempfile_test {
        use std::path::PathBuf;
        pub struct TempDirGuard(pub PathBuf);
        impl Drop for TempDirGuard {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    #[test]
    fn test_history_lifecycle() {
        let (storage, _guard) = create_test_storage();

        assert_eq!(storage.get_history().len(), 0);

        let item1 = HistoryItem {
            id: "hist-1".to_string(),
            text: "Hello world this is a test".to_string(),
            raw_text: "".to_string(),
            timestamp: 1700000000000,
            duration_seconds: 2.5,
            word_count: 0,
            target_app: "VS Code".to_string(),
            mode: "AUTO_POLISH".to_string(),
            is_starred: false,
            has_reverted_ai: false,
            verification_status: Some("Verified".to_string()),
            latency: None,
        };
        storage.save_history_item(item1);

        let history = storage.get_history();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].id, "hist-1");
        assert_eq!(history[0].word_count, 6);
        assert_eq!(history[0].raw_text, "Hello world this is a test");
        assert!(!history[0].is_starred);
        assert!(!history[0].has_reverted_ai);

        assert!(storage.toggle_star_history_item("hist-1"));
        assert!(storage.get_history()[0].is_starred);
        assert!(!storage.toggle_star_history_item("hist-1"));

        assert!(storage.toggle_revert_ai_history_item("hist-1"));
        assert!(storage.get_history()[0].has_reverted_ai);

        let item2 = HistoryItem {
            id: "hist-2".to_string(),
            text: "Second entry".to_string(),
            raw_text: "second entry".to_string(),
            timestamp: 1700000005000,
            duration_seconds: 1.0,
            word_count: 2,
            target_app: "Notepad".to_string(),
            mode: "RAW".to_string(),
            is_starred: true,
            has_reverted_ai: false,
            verification_status: None,
            latency: None,
        };
        storage.save_history_item(item2);

        let history = storage.get_history();
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].id, "hist-2");

        storage.delete_history_item("hist-1");
        assert_eq!(storage.get_history().len(), 1);

        storage.clear_history();
        assert_eq!(storage.get_history().len(), 0);
    }

    #[test]
    fn test_dictionary_lifecycle_and_auto_learn_source() {
        let (storage, _guard) = create_test_storage();

        let initial = storage.get_dictionary();
        assert!(initial.len() >= 8);
        assert!(initial.iter().any(|item| item.word == "Yap"));

        storage.save_dictionary_word("k8s", "Kubernetes");
        let dict = storage.get_dictionary();
        let k8s = dict.iter().find(|item| item.word == "k8s").expect("k8s should exist");
        assert_eq!(k8s.replacement, "Kubernetes");
        assert!(!k8s.is_snippet);
        assert_eq!(k8s.source, "USER");

        storage.save_dictionary_word_with_source("antigravity", "Antigravity", "USER_EDITS");
        let learned = storage
            .get_dictionary()
            .into_iter()
            .find(|item| item.word == "antigravity")
            .unwrap();
        assert_eq!(learned.source, "USER_EDITS");
        assert_eq!(learned.frequency_used, 1);

        storage.save_dictionary_word("signoff", "Best regards,\nThe Yap Team");
        let snippet = storage
            .get_dictionary()
            .into_iter()
            .find(|item| item.word == "signoff")
            .unwrap();
        assert!(snippet.is_snippet);

        storage.delete_dictionary_word("k8s");
        assert!(!storage.get_dictionary().iter().any(|item| item.word == "k8s"));
    }

    #[test]
    fn test_settings_lifecycle() {
        let (storage, _guard) = create_test_storage();

        let initial_settings = storage.get_settings();
        assert_eq!(initial_settings.active_mode, "AUTO_POLISH");
        assert_eq!(initial_settings.hotkey, "Caps Lock (Hold to Dictate)");

        let mut updated = initial_settings;
        updated.active_mode = "CODE".to_string();
        updated.silence_threshold = 0.05;
        updated.launch_on_startup = true;
        storage.save_settings(updated);

        let retrieved = storage.get_settings();
        assert_eq!(retrieved.active_mode, "CODE");
        assert_eq!(retrieved.silence_threshold, 0.05);
        assert!(retrieved.launch_on_startup);
    }

    #[test]
    fn test_persistence_across_instances_and_sqlite_wal() {
        let (storage1, guard) = create_test_storage();

        assert!(guard.0.join("yap.sqlite").exists());
        {
            let conn = storage1.conn.lock().unwrap();
            let journal: String = conn
                .query_row("PRAGMA journal_mode;", [], |row| row.get(0))
                .unwrap();
            assert_eq!(journal.to_lowercase(), "wal");
        }

        let item = HistoryItem {
            id: "persistent-1".to_string(),
            text: "Persistent content".to_string(),
            raw_text: "persistent content".to_string(),
            timestamp: 1711111111111,
            duration_seconds: 3.2,
            word_count: 2,
            target_app: "Terminal".to_string(),
            mode: "CODE".to_string(),
            is_starred: true,
            has_reverted_ai: true,
            verification_status: Some("VerifiedBeforeAfter".to_string()),
            latency: Some(LatencyBreakdown {
                audio_ms: 12.5,
                stt_ms: 85.0,
                normalization_ms: 1.2,
                injection_ms: 4.8,
                total_ms: 103.5,
            }),
        };
        storage1.save_history_item(item);
        storage1.save_dictionary_word("graphql", "GraphQL API");

        let note = storage1.save_note(NoteItem {
            id: "note-1".to_string(),
            title: "Standup".to_string(),
            content: "Ship local-first SQLite WAL".to_string(),
            created_at: 1000,
            updated_at: 1000,
            is_pinned: true,
        });
        assert_eq!(note.title, "Standup");

        let mut settings = storage1.get_settings();
        settings.active_mode = "FORMAL".to_string();
        storage1.save_settings(settings);

        let storage2 = StorageManager::with_dir(guard.0.clone());

        let loaded_history = storage2.get_history();
        assert_eq!(loaded_history.len(), 1);
        assert_eq!(loaded_history[0].id, "persistent-1");
        assert!(loaded_history[0].is_starred);
        assert!(loaded_history[0].has_reverted_ai);

        let loaded_dict = storage2.get_dictionary();
        assert!(loaded_dict
            .iter()
            .any(|item| item.word == "graphql" && item.replacement == "GraphQL API"));

        let loaded_settings = storage2.get_settings();
        assert_eq!(loaded_settings.active_mode, "FORMAL");

        let loaded_notes = storage2.get_notes();
        assert_eq!(loaded_notes.len(), 1);
        assert_eq!(loaded_notes[0].content, "Ship local-first SQLite WAL");
    }

    #[test]
    fn test_zero_retention_settings() {
        let (storage, _guard) = create_test_storage();
        let settings = storage.get_settings();
        assert!(!settings.zero_retention);
        assert_eq!(settings.retention_days, 30);
    }

    fn make_history_item(id: &str, timestamp: u64, is_starred: bool) -> HistoryItem {
        HistoryItem {
            id: id.to_string(),
            text: format!("Entry {id}"),
            raw_text: format!("entry {id}"),
            timestamp,
            duration_seconds: 1.5,
            word_count: 2,
            target_app: "Notepad".to_string(),
            mode: "AUTO_POLISH".to_string(),
            is_starred,
            has_reverted_ai: false,
            verification_status: None,
            latency: None,
        }
    }

    #[test]
    fn test_legacy_json_auto_migration_to_sqlite() {
        let count = TEST_COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "yap_legacy_mig_{}_{}",
            std::process::id(),
            count
        ));
        let _ = fs::create_dir_all(&path);
        let _guard = tempfile_test::TempDirGuard(path.clone());

        let legacy_item = make_history_item("mig-1", now_epoch_ms(), false);
        fs::write(
            path.join("history.json"),
            serde_json::to_string(&vec![legacy_item]).unwrap(),
        )
        .unwrap();
        fs::write(
            path.join("dictionary.json"),
            serde_json::to_string_pretty(&vec![DictionaryItem {
                id: "dict-mig".to_string(),
                word: "pg".to_string(),
                replacement: "PostgreSQL".to_string(),
                is_snippet: false,
                source: "USER".to_string(),
                frequency_used: 3,
                last_used: None,
            }])
            .unwrap(),
        )
        .unwrap();
        let mut legacy_settings = Settings::default();
        legacy_settings.hotkey = "Ctrl + Win (Hold to Dictate)".to_string();
        fs::write(
            path.join("settings.json"),
            serde_json::to_string_pretty(&legacy_settings).unwrap(),
        )
        .unwrap();

        let storage = StorageManager::with_dir(path.clone());
        assert_eq!(storage.get_history().len(), 1);
        assert_eq!(storage.get_history()[0].id, "mig-1");
        assert!(storage
            .get_dictionary()
            .iter()
            .any(|d| d.word == "pg" && d.replacement == "PostgreSQL"));
        assert_eq!(storage.get_settings().hotkey, "Ctrl + Win (Hold to Dictate)");
        assert!(path.join("history.json.migrated").exists());
        assert!(path.join("dictionary.json.migrated").exists());
        assert!(path.join("settings.json.migrated").exists());
    }

    #[test]
    fn test_retention_days_pruning_on_load() {
        let (storage1, guard) = create_test_storage();
        let now_ms = now_epoch_ms();
        let day_ms = 86_400_000u64;

        let old_unstarred =
            make_history_item("old-unstarred", now_ms.saturating_sub(45 * day_ms), false);
        let old_starred =
            make_history_item("old-starred", now_ms.saturating_sub(90 * day_ms), true);
        let recent_unstarred =
            make_history_item("recent-unstarred", now_ms.saturating_sub(5 * day_ms), false);

        storage1.save_history_item(old_unstarred);
        storage1.save_history_item(old_starred);
        storage1.save_history_item(recent_unstarred);
        assert_eq!(storage1.get_history().len(), 3);

        // Reload with default retention_days = 30: old unstarred should be pruned from SQLite
        let storage2 = StorageManager::with_dir(guard.0.clone());
        let loaded = storage2.get_history();
        assert_eq!(loaded.len(), 2);
        assert!(!loaded.iter().any(|h| h.id == "old-unstarred"));
        assert!(loaded.iter().any(|h| h.id == "old-starred"));
        assert!(loaded.iter().any(|h| h.id == "recent-unstarred"));

        // Now verify retention_days == 0 disables age-based pruning
        let mut settings = storage2.get_settings();
        settings.retention_days = 0;
        storage2.save_settings(settings);

        let ancient_unstarred = make_history_item("ancient-unstarred", 1_700_000_000_000, false);
        storage2.save_history_item(ancient_unstarred);

        let storage3 = StorageManager::with_dir(guard.0.clone());
        let loaded_unlimited = storage3.get_history();
        assert_eq!(loaded_unlimited.len(), 3);
        assert!(loaded_unlimited.iter().any(|h| h.id == "ancient-unstarred"));
    }

    #[test]
    fn test_history_unstarred_cap_preserves_starred() {
        let (storage1, guard) = create_test_storage();
        let mut settings = storage1.get_settings();
        settings.retention_days = 0;
        storage1.save_settings(settings);

        let base_ts = now_epoch_ms().saturating_sub(10_000_000);

        let mut raw_items = Vec::new();
        for s in 0..5u64 {
            raw_items.push(make_history_item(&format!("star-{s}"), base_ts + s, true));
        }
        for i in 0..(MAX_UNSTARRED_HISTORY_ITEMS + 25) {
            raw_items.push(make_history_item(
                &format!("unstar-{i}"),
                base_ts + 100 + (i as u64),
                false,
            ));
        }
        std::fs::write(
            guard.0.join("history.json"),
            serde_json::to_string(&raw_items).unwrap(),
        )
        .unwrap();

        let storage2 = StorageManager::with_dir(guard.0.clone());
        let loaded = storage2.get_history();
        assert_eq!(loaded.iter().filter(|h| h.is_starred).count(), 5);
        assert_eq!(
            loaded.iter().filter(|h| !h.is_starred).count(),
            MAX_UNSTARRED_HISTORY_ITEMS
        );
        assert!(!loaded.iter().any(|h| h.id == "unstar-0"));
        assert!(!loaded.iter().any(|h| h.id == "unstar-24"));
        assert!(loaded.iter().any(|h| h.id == "unstar-25"));

        for extra in 0..10u64 {
            storage2.save_history_item(make_history_item(
                &format!("extra-{extra}"),
                base_ts + 100_000 + extra,
                false,
            ));
        }

        let after_saves = storage2.get_history();
        assert_eq!(after_saves.iter().filter(|h| h.is_starred).count(), 5);
        assert_eq!(
            after_saves.iter().filter(|h| !h.is_starred).count(),
            MAX_UNSTARRED_HISTORY_ITEMS
        );
        assert!(!after_saves.iter().any(|h| h.id == "unstar-25"));
        assert!(!after_saves.iter().any(|h| h.id == "unstar-34"));
        assert!(after_saves.iter().any(|h| h.id == "unstar-35"));
        assert!(after_saves.iter().any(|h| h.id == "extra-9"));
    }

    #[test]
    fn test_dictionary_version_increments() {
        let (storage, _guard) = create_test_storage();
        assert_eq!(storage.dictionary_version(), 1);

        storage.save_dictionary_word("k8s", "Kubernetes");
        assert_eq!(storage.dictionary_version(), 2);

        storage.save_dictionary_word("   ", "Ignored");
        assert_eq!(storage.dictionary_version(), 2);

        storage.save_dictionary_word("k8s", "K8s Cluster");
        assert_eq!(storage.dictionary_version(), 3);

        storage.delete_dictionary_word("k8s");
        assert_eq!(storage.dictionary_version(), 4);
    }

    #[test]
    fn test_settings_auto_punctuation_and_format_numbers_serde_defaults() {
        let defaults = Settings::default();
        assert!(defaults.auto_punctuation);
        assert!(defaults.format_numbers);

        // Missing fields in legacy JSON must default to `true`
        let from_empty: Settings = serde_json::from_str("{}").unwrap();
        assert!(from_empty.auto_punctuation);
        assert!(from_empty.format_numbers);

        // CamelCase aliases must deserialize properly
        let from_camel: Settings = serde_json::from_str(
            r#"{"autoPunctuation": false, "formatNumbers": false}"#,
        )
        .unwrap();
        assert!(!from_camel.auto_punctuation);
        assert!(!from_camel.format_numbers);

        // Persistence round-trip through StorageManager
        let (storage1, guard) = create_test_storage();
        storage1.save_settings(from_camel);

        let storage2 = StorageManager::with_dir(guard.0.clone());
        let reloaded = storage2.get_settings();
        assert!(!reloaded.auto_punctuation);
        assert!(!reloaded.format_numbers);
    }

    #[test]
    fn test_one_time_dictionary_seeding_persists_empty_after_clear() {
        let (storage1, guard) = create_test_storage();
        let seeded = storage1.get_dictionary();
        assert!(!seeded.is_empty());

        for item in &seeded {
            storage1.delete_dictionary_word(&item.word);
        }
        assert!(storage1.get_dictionary().is_empty());

        // Reloading must NOT re-seed the default dictionary items
        let storage2 = StorageManager::with_dir(guard.0.clone());
        assert!(storage2.get_dictionary().is_empty());

        // Existing non-empty DB without metadata flag gets marked as seeded so later deletion stays empty
        {
            let conn = storage2.conn.lock().unwrap();
            conn.execute("DELETE FROM metadata WHERE key = 'default_dictionary_seeded'", [])
                .unwrap();
        }
        storage2.save_dictionary_word("custom", "Custom");
        let storage3 = StorageManager::with_dir(guard.0.clone());
        assert_eq!(storage3.get_dictionary().len(), 1);
        storage3.delete_dictionary_word("custom");
        let storage4 = StorageManager::with_dir(guard.0.clone());
        assert!(storage4.get_dictionary().is_empty());
    }

    #[test]
    fn test_immediate_prune_history_by_retention_on_save_settings() {
        let (storage1, guard) = create_test_storage();
        let mut init_settings = storage1.get_settings();
        init_settings.retention_days = 0;
        storage1.save_settings(init_settings);

        let now_ms = now_epoch_ms();
        let day_ms = 86_400_000u64;

        let old_unstarred =
            make_history_item("old-unstarred", now_ms.saturating_sub(45 * day_ms), false);
        let old_starred =
            make_history_item("old-starred", now_ms.saturating_sub(90 * day_ms), true);
        let recent_unstarred =
            make_history_item("recent-unstarred", now_ms.saturating_sub(5 * day_ms), false);

        storage1.save_history_item(old_unstarred);
        storage1.save_history_item(old_starred);
        storage1.save_history_item(recent_unstarred);
        assert_eq!(storage1.get_history().len(), 3);

        // `prune_history_by_retention(0)` is a no-op
        storage1.prune_history_by_retention(0);
        assert_eq!(storage1.get_history().len(), 3);

        // Saving settings with retention_days = 30 immediately prunes in memory & SQLite
        let mut updated_settings = storage1.get_settings();
        updated_settings.retention_days = 30;
        storage1.save_settings(updated_settings);

        let in_memory = storage1.get_history();
        assert_eq!(in_memory.len(), 2);
        assert!(!in_memory.iter().any(|h| h.id == "old-unstarred"));
        assert!(in_memory.iter().any(|h| h.id == "old-starred"));
        assert!(in_memory.iter().any(|h| h.id == "recent-unstarred"));

        let storage2 = StorageManager::with_dir(guard.0.clone());
        let from_disk = storage2.get_history();
        assert_eq!(from_disk.len(), 2);
        assert!(!from_disk.iter().any(|h| h.id == "old-unstarred"));
        assert!(from_disk.iter().any(|h| h.id == "old-starred"));
        assert!(from_disk.iter().any(|h| h.id == "recent-unstarred"));
    }

    #[test]
    fn test_save_dictionary_word_with_options_explicit_is_snippet() {
        let (storage1, guard) = create_test_storage();

        // Short single-word replacement forced as snippet
        storage1.save_dictionary_word_with_options("ty", "Thanks!", Some(true), "USER");
        // Long multi-word replacement forced as vocabulary (non-snippet)
        storage1.save_dictionary_word_with_options(
            "longterm",
            "one two three four five six",
            Some(false),
            "USER",
        );
        // Heuristic defaults when None
        storage1.save_dictionary_word_with_options("auto_vocab", "Rust", None, "USER");
        storage1.save_dictionary_word_with_options(
            "auto_snippet",
            "one two three four",
            None,
            "USER_EDITS",
        );

        let check = |dict: Vec<DictionaryItem>| {
            let ty = dict.iter().find(|d| d.word == "ty").unwrap();
            assert!(ty.is_snippet);
            assert_eq!(ty.source, "USER");

            let longterm = dict.iter().find(|d| d.word == "longterm").unwrap();
            assert!(!longterm.is_snippet);
            assert_eq!(longterm.source, "USER");

            let auto_vocab = dict.iter().find(|d| d.word == "auto_vocab").unwrap();
            assert!(!auto_vocab.is_snippet);

            let auto_snippet = dict.iter().find(|d| d.word == "auto_snippet").unwrap();
            assert!(auto_snippet.is_snippet);
            assert_eq!(auto_snippet.source, "USER_EDITS");
        };

        check(storage1.get_dictionary());

        let storage2 = StorageManager::with_dir(guard.0.clone());
        check(storage2.get_dictionary());
    }
}
