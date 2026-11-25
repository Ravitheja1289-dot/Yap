//! # Storage Manager Module
//!
//! Provides thread-safe, 100% local-first JSON persistence for:
//! - Transcription history (`history.json`)
//! - Custom vocabulary and snippets (`dictionary.json`)
//! - User settings and preferences (`settings.json`)
//!
//! Persists to `%LOCALAPPDATA%\Yap` (with fallback to user home or current directory).

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};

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

/// Transcription history record persisted to `history.json`.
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

/// Custom vocabulary or snippet macro expansion entry persisted to `dictionary.json`.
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
}

fn default_dict_id() -> String {
    format!(
        "dict-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    )
}

/// User configuration and system preferences persisted to `settings.json`.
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
    /// Whether zero retention (ephemeral mode) is active. When true, transcription history is not saved to disk.
    #[serde(default = "default_zero_retention", alias = "zeroRetention")]
    pub zero_retention: bool,
    /// Number of days to retain transcription history items before pruning (0 = indefinite).
    #[serde(default = "default_retention_days", alias = "retentionDays")]
    pub retention_days: u32,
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
    "Default Mic (Realtek High Definition)".to_string()
}

fn default_ai_model() -> String {
    "base.en".to_string()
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
            zero_retention: default_zero_retention(),
            retention_days: default_retention_days(),
        }
    }
}

/// Internal in-memory state snapshot guarded by RwLock.
#[derive(Debug, Default)]
struct StorageState {
    history: Vec<HistoryItem>,
    dictionary: Vec<DictionaryItem>,
    settings: Settings,
}

/// Thread-safe manager responsible for persisting and retrieving user data.
#[derive(Clone)]
pub struct StorageManager {
    base_dir: PathBuf,
    inner: Arc<RwLock<StorageState>>,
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

    /// Creates a `StorageManager` using an explicit root directory.
    pub fn with_dir(base_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&base_dir);

        let history = Self::load_history_from_disk(&base_dir);
        let dictionary = Self::load_dictionary_from_disk(&base_dir);
        let settings = Self::load_settings_from_disk(&base_dir);

        let state = StorageState {
            history,
            dictionary,
            settings,
        };

        Self {
            base_dir,
            inner: Arc::new(RwLock::new(state)),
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

    /// Returns the resolved directory where JSON files are persisted.
    pub fn base_dir(&self) -> &Path {
        &self.base_dir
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

    /// Saves or updates a transcription history item, persisting changes immediately to disk.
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

        let history_path = self.base_dir.join("history.json");
        let serialized = {
            let mut guard = match self.inner.write() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };

            if let Some(existing) = guard.history.iter_mut().find(|h| h.id == item.id) {
                *existing = item;
            } else {
                guard.history.insert(0, item);
            }

            serde_json::to_string_pretty(&guard.history).unwrap_or_else(|_| "[]".to_string())
        };

        let _ = Self::write_atomic(&history_path, &serialized);
    }

    /// Deletes a transcription history item by ID.
    pub fn delete_history_item(&self, id: &str) {
        let history_path = self.base_dir.join("history.json");
        let serialized = {
            let mut guard = match self.inner.write() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };

            guard.history.retain(|h| h.id != id);
            serde_json::to_string_pretty(&guard.history).unwrap_or_else(|_| "[]".to_string())
        };

        let _ = Self::write_atomic(&history_path, &serialized);
    }

    /// Toggles the starred status of a history item and returns its new starred state.
    pub fn toggle_star_history_item(&self, id: &str) -> bool {
        let history_path = self.base_dir.join("history.json");
        let (new_starred, serialized) = {
            let mut guard = match self.inner.write() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };

            let mut starred_state = false;
            if let Some(item) = guard.history.iter_mut().find(|h| h.id == id) {
                item.is_starred = !item.is_starred;
                starred_state = item.is_starred;
            }

            let json = serde_json::to_string_pretty(&guard.history).unwrap_or_else(|_| "[]".to_string());
            (starred_state, json)
        };

        let _ = Self::write_atomic(&history_path, &serialized);
        new_starred
    }

    /// Clears all transcription history items from memory and disk.
    pub fn clear_history(&self) {
        let history_path = self.base_dir.join("history.json");
        {
            let mut guard = match self.inner.write() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.history.clear();
        }
        let _ = Self::write_atomic(&history_path, "[]");
    }

    // =========================================================================
    // Dictionary & Snippets Persistence Methods
    // =========================================================================

    /// Returns the list of custom vocabulary words and snippet expansions.
    pub fn get_dictionary(&self) -> Vec<DictionaryItem> {
        self.inner
            .read()
            .map(|s| s.dictionary.clone())
            .unwrap_or_default()
    }

    /// Saves or updates a custom vocabulary word or snippet expansion.
    pub fn save_dictionary_word(&self, word: &str, replacement: &str) {
        let trimmed_word = word.trim();
        let trimmed_replacement = replacement.trim();
        if trimmed_word.is_empty() {
            return;
        }

        let dict_path = self.base_dir.join("dictionary.json");
        let serialized = {
            let mut guard = match self.inner.write() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };

            if let Some(existing) = guard
                .dictionary
                .iter_mut()
                .find(|item| item.word.eq_ignore_ascii_case(trimmed_word))
            {
                existing.replacement = trimmed_replacement.to_string();
                existing.is_snippet = trimmed_replacement.contains('\n')
                    || trimmed_replacement.split_whitespace().count() > 3;
            } else {
                let id = format!(
                    "dict-{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis())
                        .unwrap_or(0)
                );
                guard.dictionary.push(DictionaryItem {
                    id,
                    word: trimmed_word.to_string(),
                    replacement: trimmed_replacement.to_string(),
                    is_snippet: trimmed_replacement.contains('\n')
                        || trimmed_replacement.split_whitespace().count() > 3,
                });
            }

            serde_json::to_string_pretty(&guard.dictionary).unwrap_or_else(|_| "[]".to_string())
        };

        let _ = Self::write_atomic(&dict_path, &serialized);
    }

    /// Deletes a vocabulary word or snippet by word trigger or item ID.
    pub fn delete_dictionary_word(&self, word: &str) {
        let trimmed = word.trim();
        let dict_path = self.base_dir.join("dictionary.json");
        let serialized = {
            let mut guard = match self.inner.write() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };

            guard.dictionary.retain(|item| {
                !item.word.eq_ignore_ascii_case(trimmed) && item.id != trimmed
            });

            serde_json::to_string_pretty(&guard.dictionary).unwrap_or_else(|_| "[]".to_string())
        };

        let _ = Self::write_atomic(&dict_path, &serialized);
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

    /// Persists updated user configuration to disk.
    pub fn save_settings(&self, settings: Settings) {
        let settings_path = self.base_dir.join("settings.json");
        let serialized = {
            let mut guard = match self.inner.write() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.settings = settings;
            serde_json::to_string_pretty(&guard.settings).unwrap_or_else(|_| "{}".to_string())
        };

        let _ = Self::write_atomic(&settings_path, &serialized);
    }

    // =========================================================================
    // Internal Disk I/O Helpers
    // =========================================================================

    fn load_history_from_disk(base_dir: &Path) -> Vec<HistoryItem> {
        let path = base_dir.join("history.json");
        if path.exists() {
            if let Ok(mut file) = File::open(&path) {
                let mut content = String::new();
                if file.read_to_string(&mut content).is_ok() && !content.trim().is_empty() {
                    if let Ok(items) = serde_json::from_str::<Vec<HistoryItem>>(&content) {
                        return items;
                    }
                }
            }
        }
        Vec::new()
    }

    fn load_dictionary_from_disk(base_dir: &Path) -> Vec<DictionaryItem> {
        let path = base_dir.join("dictionary.json");
        if path.exists() {
            if let Ok(mut file) = File::open(&path) {
                let mut content = String::new();
                if file.read_to_string(&mut content).is_ok() && !content.trim().is_empty() {
                    if let Ok(items) = serde_json::from_str::<Vec<DictionaryItem>>(&content) {
                        return items;
                    }
                }
            }
        }

        // Initialize with default technical terms if dictionary is new
        let defaults = vec![
            DictionaryItem {
                id: "dict-init-1".to_string(),
                word: "Whisper".to_string(),
                replacement: "Whisper".to_string(),
                is_snippet: false,
            },
            DictionaryItem {
                id: "dict-init-2".to_string(),
                word: "Yap Studio".to_string(),
                replacement: "Yap Studio".to_string(),
                is_snippet: false,
            },
            DictionaryItem {
                id: "dict-init-3".to_string(),
                word: "Yap".to_string(),
                replacement: "Yap".to_string(),
                is_snippet: false,
            },
            DictionaryItem {
                id: "dict-init-4".to_string(),
                word: "Next.js".to_string(),
                replacement: "Next.js".to_string(),
                is_snippet: false,
            },
            DictionaryItem {
                id: "dict-init-5".to_string(),
                word: "TypeScript".to_string(),
                replacement: "TypeScript".to_string(),
                is_snippet: false,
            },
            DictionaryItem {
                id: "dict-init-6".to_string(),
                word: "JavaScript".to_string(),
                replacement: "JavaScript".to_string(),
                is_snippet: false,
            },
            DictionaryItem {
                id: "dict-init-7".to_string(),
                word: "Rust".to_string(),
                replacement: "Rust".to_string(),
                is_snippet: false,
            },
            DictionaryItem {
                id: "dict-init-8".to_string(),
                word: "Tauri".to_string(),
                replacement: "Tauri".to_string(),
                is_snippet: false,
            },
        ];

        let _ = Self::write_atomic(
            &path,
            &serde_json::to_string_pretty(&defaults).unwrap_or_else(|_| "[]".to_string()),
        );

        defaults
    }

    fn load_settings_from_disk(base_dir: &Path) -> Settings {
        let path = base_dir.join("settings.json");
        if path.exists() {
            if let Ok(mut file) = File::open(&path) {
                let mut content = String::new();
                if file.read_to_string(&mut content).is_ok() && !content.trim().is_empty() {
                    if let Ok(settings) = serde_json::from_str::<Settings>(&content) {
                        return settings;
                    }
                }
            }
        }

        let defaults = Settings::default();
        let _ = Self::write_atomic(
            &path,
            &serde_json::to_string_pretty(&defaults).unwrap_or_else(|_| "{}".to_string()),
        );
        defaults
    }

    fn write_atomic(path: &Path, content: &str) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        let pid = std::process::id();
        let tmp_path = path.with_extension(format!("tmp.{}", pid));

        {
            let mut file = File::create(&tmp_path)?;
            file.write_all(content.as_bytes())?;
            file.flush()?;
            file.sync_all()?;
        }

        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;

            const MOVEFILE_REPLACE_EXISTING: u32 = 0x00000001;
            const MOVEFILE_WRITE_THROUGH: u32 = 0x00000008;

            extern "system" {
                fn MoveFileExW(
                    lpExistingFileName: *const u16,
                    lpNewFileName: *const u16,
                    dwFlags: u32,
                ) -> i32;
            }

            let mut src_wide: Vec<u16> = tmp_path.as_os_str().encode_wide().collect();
            src_wide.push(0);
            let mut dst_wide: Vec<u16> = path.as_os_str().encode_wide().collect();
            dst_wide.push(0);

            let ret = unsafe {
                MoveFileExW(
                    src_wide.as_ptr(),
                    dst_wide.as_ptr(),
                    MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
                )
            };

            if ret == 0 {
                let err = std::io::Error::last_os_error();
                let _ = fs::remove_file(&tmp_path);
                return Err(err);
            }
        }

        #[cfg(not(windows))]
        {
            fs::rename(&tmp_path, path)?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_storage() -> (StorageManager, tempfile_test::TempDirGuard) {
        let unique_name = format!(
            "yap_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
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

        // 1. Initial history is empty
        let initial = storage.get_history();
        assert_eq!(initial.len(), 0);

        // 2. Save an item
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
            latency: None,
        };
        storage.save_history_item(item1);

        let history = storage.get_history();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].id, "hist-1");
        assert_eq!(history[0].word_count, 6);
        assert_eq!(history[0].raw_text, "Hello world this is a test");
        assert!(!history[0].is_starred);

        // 3. Toggle star
        let starred = storage.toggle_star_history_item("hist-1");
        assert!(starred);
        let history = storage.get_history();
        assert!(history[0].is_starred);

        let unstarred = storage.toggle_star_history_item("hist-1");
        assert!(!unstarred);
        let history = storage.get_history();
        assert!(!history[0].is_starred);

        // 4. Save second item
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
            latency: None,
        };
        storage.save_history_item(item2);

        let history = storage.get_history();
        assert_eq!(history.len(), 2);
        // Newest inserted at index 0
        assert_eq!(history[0].id, "hist-2");

        // 5. Delete item
        storage.delete_history_item("hist-1");
        let history = storage.get_history();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].id, "hist-2");

        // 6. Clear history
        storage.clear_history();
        assert_eq!(storage.get_history().len(), 0);
    }

    #[test]
    fn test_dictionary_lifecycle() {
        let (storage, _guard) = create_test_storage();

        // Initial dictionary contains defaults
        let initial = storage.get_dictionary();
        assert!(initial.len() >= 8);
        assert!(initial.iter().any(|item| item.word == "Yap"));

        // Save a custom word
        storage.save_dictionary_word("k8s", "Kubernetes");
        let dict = storage.get_dictionary();
        let k8s = dict.iter().find(|item| item.word == "k8s").expect("k8s should exist");
        assert_eq!(k8s.replacement, "Kubernetes");
        assert!(!k8s.is_snippet);

        // Save a snippet macro
        storage.save_dictionary_word("signoff", "Best regards,\nThe Yap Team");
        let dict = storage.get_dictionary();
        let snippet = dict.iter().find(|item| item.word == "signoff").expect("signoff should exist");
        assert!(snippet.is_snippet);

        // Update word replacement
        storage.save_dictionary_word("k8s", "Kubernetes (Container Orchestration)");
        let dict = storage.get_dictionary();
        let k8s_updated = dict.iter().find(|item| item.word == "k8s").unwrap();
        assert_eq!(k8s_updated.replacement, "Kubernetes (Container Orchestration)");

        // Delete word
        storage.delete_dictionary_word("k8s");
        let dict = storage.get_dictionary();
        assert!(!dict.iter().any(|item| item.word == "k8s"));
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
        storage.save_settings(updated.clone());

        let retrieved = storage.get_settings();
        assert_eq!(retrieved.active_mode, "CODE");
        assert_eq!(retrieved.silence_threshold, 0.05);
        assert!(retrieved.launch_on_startup);
    }

    #[test]
    fn test_persistence_across_instances() {
        let (storage1, guard) = create_test_storage();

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

        let mut settings = storage1.get_settings();
        settings.active_mode = "FORMAL".to_string();
        storage1.save_settings(settings);

        // Instantiate a second StorageManager on the exact same directory
        let storage2 = StorageManager::with_dir(guard.0.clone());

        let loaded_history = storage2.get_history();
        assert_eq!(loaded_history.len(), 1);
        assert_eq!(loaded_history[0].id, "persistent-1");
        assert!(loaded_history[0].is_starred);

        let loaded_dict = storage2.get_dictionary();
        assert!(loaded_dict.iter().any(|item| item.word == "graphql" && item.replacement == "GraphQL API"));

        let loaded_settings = storage2.get_settings();
        assert_eq!(loaded_settings.active_mode, "FORMAL");
    }

    #[test]
    fn test_zero_retention_settings() {
        let (storage, _guard) = create_test_storage();
        let settings = storage.get_settings();
        assert!(!settings.zero_retention);
        assert_eq!(settings.retention_days, 30);
    }
}
