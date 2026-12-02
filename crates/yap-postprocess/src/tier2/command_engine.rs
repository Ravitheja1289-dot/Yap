//! 100% Local Command Mode & Transform Engine with optional loopback SLM support.
//!
//! Executes deterministic voice commands and text transformations offline (`< 1 ms`),
//! and optionally delegates to a strictly loopback local SLM server (`127.0.0.1` / `localhost`)
//! when enabled and reachable, falling back cleanly if unavailable.

use crate::tier1::Tier1Engine;
use crate::tier2::prompt_builder::{
    BASE_SYSTEM_PROMPT, ContextProfile, ModelFamily, Tier2PromptBuilder,
};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::LazyLock;
use std::time::Duration;

/// Supported local transformation intents for Command Mode and Auto-Polish.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransformKind {
    /// Clean up grammar, punctuation, and disfluencies.
    Polish,
    /// Condense verbose text while keeping key facts.
    Shorten,
    /// Convert prose or items into structured Markdown bullets.
    Bulletize,
    /// Upgrade casual prose into formal/professional tone.
    Formalize,
    /// Format text as an inline code comment (`// ...`).
    CodeComment,
    /// Fix sentence capitalization and end punctuation.
    FixGrammar,
    /// Custom user-dictated instruction applied to selected text.
    Custom(String),
}

/// Strictly local loopback SLM configuration (e.g., local Ollama / llama.cpp HTTP server).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LocalSlmConfig {
    /// Whether optional local SLM refinement is enabled.
    pub enabled: bool,
    /// Loopback host and port (e.g., `"127.0.0.1:11434"`). Non-loopback hosts are rejected.
    pub host_port: String,
    /// Local model identifier (e.g., `"qwen2.5:0.5b"`).
    pub model: String,
    /// Request timeout in milliseconds.
    pub timeout_ms: u64,
}

impl Default for LocalSlmConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            host_port: "127.0.0.1:11434".to_string(),
            model: "qwen2.5:0.5b".to_string(),
            timeout_ms: 1500,
        }
    }
}

/// Output produced by [`LocalCommandEngine`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommandExecutionResult {
    /// Transformed output ready for injection.
    pub text: String,
    /// Transform kind applied.
    pub kind: TransformKind,
    /// `true` if a local loopback SLM refined the output; `false` for deterministic engine.
    pub used_local_slm: bool,
}

/// Parses a spoken command utterance into `(TransformKind, inline_target_text)`.
pub fn detect_voice_command(utterance: &str, selected_text: Option<&str>) -> Option<(TransformKind, String)> {
    let trimmed = utterance.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_lowercase();
    let sel = selected_text.unwrap_or("").trim();

    static RE_CMD_PREFIX: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?is)^(?:make\s+this\s+more\s+formal|make\s+this\s+formal|formalize\s+this|make\s+it\s+formal)\b[:,]?\s*(.*)$").unwrap()
    });
    if let Some(caps) = RE_CMD_PREFIX.captures(trimmed) {
        let target = non_empty_or(&caps[1], sel);
        return Some((TransformKind::Formalize, target));
    }

    if lower.starts_with("make this concise")
        || lower.starts_with("shorten this")
        || lower.starts_with("summarize this")
        || lower.starts_with("make it shorter")
    {
        let remainder = strip_first_n_words(trimmed, if lower.starts_with("make") { 3 } else { 2 });
        return Some((TransformKind::Shorten, non_empty_or(remainder, sel)));
    }

    if lower.starts_with("turn this into bullet")
        || lower.starts_with("turn into bullet")
        || lower.starts_with("bulletize")
        || lower.starts_with("make this a list")
    {
        let remainder = trimmed
            .split_once(':')
            .map(|(_, r)| r.trim())
            .unwrap_or("");
        return Some((TransformKind::Bulletize, non_empty_or(remainder, sel)));
    }

    if lower.starts_with("turn into a comment")
        || lower.starts_with("make this a comment")
        || lower.starts_with("comment this")
    {
        let remainder = trimmed
            .split_once(':')
            .map(|(_, r)| r.trim())
            .unwrap_or("");
        return Some((TransformKind::CodeComment, non_empty_or(remainder, sel)));
    }

    if lower.starts_with("polish this") || lower.starts_with("fix grammar") || lower.starts_with("clean this up") {
        let remainder = trimmed
            .split_once(':')
            .map(|(_, r)| r.trim())
            .unwrap_or("");
        return Some((TransformKind::Polish, non_empty_or(remainder, sel)));
    }

    if sel.is_empty() {
        if let Some((prefix, remainder)) = trimmed.split_once(':') {
            let prefix = prefix.trim();
            let remainder = remainder.trim();
            if !prefix.is_empty()
                && !remainder.is_empty()
                && parse_custom_transform_op(prefix).is_some()
            {
                return Some((
                    TransformKind::Custom(prefix.to_string()),
                    remainder.to_string(),
                ));
            }
        }
    }

    if !sel.is_empty() {
        return Some((TransformKind::Custom(trimmed.to_string()), sel.to_string()));
    }

    None
}

/// 100% local command and transformation engine.
#[derive(Debug, Clone, Default)]
pub struct LocalCommandEngine {
    slm_config: LocalSlmConfig,
    tier1: Tier1Engine,
}

impl LocalCommandEngine {
    /// Creates a new engine with default deterministic transforms and SLM disabled.
    pub fn new(slm_config: LocalSlmConfig) -> Self {
        Self {
            slm_config,
            tier1: Tier1Engine::new(),
        }
    }

    /// Creates a new engine using a caller-supplied [`Tier1Engine`] instance.
    pub fn with_tier1(slm_config: LocalSlmConfig, tier1: Tier1Engine) -> Self {
        Self { slm_config, tier1 }
    }

    /// Returns a shared reference to the underlying [`Tier1Engine`].
    pub fn tier1(&self) -> &Tier1Engine {
        &self.tier1
    }

    /// Returns a mutable reference to the underlying [`Tier1Engine`].
    pub fn tier1_mut(&mut self) -> &mut Tier1Engine {
        &mut self.tier1
    }

    /// Executes a command or transform strictly locally.
    pub fn execute(
        &self,
        instruction_or_utterance: &str,
        selected_text: Option<&str>,
        profile: ContextProfile,
    ) -> CommandExecutionResult {
        let (kind, target) = detect_voice_command(instruction_or_utterance, selected_text)
            .unwrap_or_else(|| (TransformKind::Polish, instruction_or_utterance.trim().to_string()));

        if self.slm_config.enabled && !target.is_empty() {
            if let Some(slm_out) = self.try_loopback_slm(&kind, &target, profile) {
                return CommandExecutionResult {
                    text: slm_out,
                    kind,
                    used_local_slm: true,
                };
            }
        }

        let text = self.execute_deterministic(&kind, &target);
        CommandExecutionResult {
            text,
            kind,
            used_local_slm: false,
        }
    }

    /// Executes deterministic local transformation with zero external dependencies.
    pub fn execute_deterministic(&self, kind: &TransformKind, input: &str) -> String {
        let cleaned = self.tier1.process(input, "").text;
        match kind {
            TransformKind::Polish | TransformKind::FixGrammar => ensure_terminal_punctuation(&cleaned),
            TransformKind::Formalize => ensure_terminal_punctuation(&expand_formal_contractions(&cleaned)),
            TransformKind::Shorten => apply_shorten(&cleaned),
            TransformKind::Bulletize => to_bullet_list(&cleaned),
            TransformKind::CodeComment => to_code_comment(&cleaned),
            TransformKind::Custom(instruction) => {
                match parse_custom_transform_op(instruction) {
                    Some(CustomTransformOp::CodeComment) => to_code_comment(&cleaned),
                    Some(CustomTransformOp::Bulletize) => to_bullet_list(&cleaned),
                    Some(CustomTransformOp::Formalize) => {
                        ensure_terminal_punctuation(&expand_formal_contractions(&cleaned))
                    }
                    Some(CustomTransformOp::Shorten) => apply_shorten(&cleaned),
                    Some(CustomTransformOp::CamelCase) => to_camel_case(&cleaned),
                    Some(CustomTransformOp::SnakeCase) => to_snake_case(&cleaned),
                    Some(CustomTransformOp::TitleCase) => to_title_case(&cleaned),
                    Some(CustomTransformOp::UpperCase) => cleaned.to_uppercase(),
                    Some(CustomTransformOp::LowerCase) => cleaned.to_lowercase(),
                    Some(CustomTransformOp::OneLine) => {
                        cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
                    }
                    Some(CustomTransformOp::Polish) | None => {
                        ensure_terminal_punctuation(&cleaned)
                    }
                }
            }
        }
    }

    /// Attempts local-only loopback inference (`127.0.0.1` or `localhost` strictly enforced).
    ///
    /// Tries Ollama `POST /api/generate` first, then falls back cleanly to OpenAI-compatible
    /// `POST /v1/chat/completions` on the same loopback socket.
    fn try_loopback_slm(
        &self,
        kind: &TransformKind,
        target: &str,
        profile: ContextProfile,
    ) -> Option<String> {
        let addr = resolve_loopback_addr(&self.slm_config.host_port)?;
        let timeout = Duration::from_millis(self.slm_config.timeout_ms.clamp(200, 5000));

        let prompt_builder = Tier2PromptBuilder::new(ModelFamily::Raw);
        let directive = match kind {
            TransformKind::Shorten => "Condense the text cleanly without adding facts:",
            TransformKind::Bulletize => "Convert the text into concise markdown bullets:",
            TransformKind::Formalize => "Rewrite the text in formal professional prose:",
            TransformKind::CodeComment => "Rewrite as concise source code comments:",
            TransformKind::Custom(instr) => instr.as_str(),
            TransformKind::Polish | TransformKind::FixGrammar => "Clean and polish:",
        };
        let full_prompt = prompt_builder.build_prompt(&format!("{directive}\n{target}"), profile);

        // 1. Ollama `/api/generate`
        let ollama_body = serde_json::json!({
            "model": self.slm_config.model,
            "prompt": full_prompt,
            "stream": false,
            "options": { "temperature": 0.1, "num_predict": 256 }
        })
        .to_string();

        if let Some((status, json_body)) =
            post_loopback_json(addr, &self.slm_config.host_port, "/api/generate", &ollama_body, timeout)
        {
            if (200..300).contains(&status) {
                if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&json_body) {
                    if let Some(generated) = parsed
                        .get("response")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        return Some(generated.to_string());
                    }
                }
            }
        }

        // 2. OpenAI-compatible `/v1/chat/completions` fallback (local LM Studio / llama.cpp server)
        let system_prompt = format!("{BASE_SYSTEM_PROMPT}\n\n{}\nTask: {directive}", profile.directive());
        let openai_body = serde_json::json!({
            "model": self.slm_config.model,
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": target }
            ],
            "temperature": 0.1,
            "max_tokens": 256,
            "stream": false
        })
        .to_string();

        if let Some((status, json_body)) = post_loopback_json(
            addr,
            &self.slm_config.host_port,
            "/v1/chat/completions",
            &openai_body,
            timeout,
        ) {
            if (200..300).contains(&status) {
                if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&json_body) {
                    if let Some(generated) = parsed
                        .get("choices")
                        .and_then(|c| c.as_array())
                        .and_then(|arr| arr.first())
                        .and_then(|first| first.get("message"))
                        .and_then(|msg| msg.get("content"))
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        return Some(generated.to_string());
                    }
                }
            }
        }

        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CustomTransformOp {
    CodeComment,
    Bulletize,
    Formalize,
    Shorten,
    CamelCase,
    SnakeCase,
    TitleCase,
    UpperCase,
    LowerCase,
    OneLine,
    Polish,
}

fn parse_custom_transform_op(instruction: &str) -> Option<CustomTransformOp> {
    let lower = instruction.trim().to_lowercase();
    if lower.is_empty() {
        return None;
    }

    if lower.contains("comment") {
        return Some(CustomTransformOp::CodeComment);
    }
    if lower.contains("one line")
        || lower.contains("oneline")
        || lower.contains("single line")
        || lower.contains("single-line")
        || lower.contains("flatten")
    {
        return Some(CustomTransformOp::OneLine);
    }
    if lower.contains("bullet") || lower.contains("list") {
        return Some(CustomTransformOp::Bulletize);
    }
    if lower.contains("formal") || lower.contains("professional") {
        return Some(CustomTransformOp::Formalize);
    }
    if lower.contains("concise")
        || lower.contains("shorten")
        || lower.contains("shorter")
        || lower.contains("summarize")
        || lower.contains("brief")
    {
        return Some(CustomTransformOp::Shorten);
    }
    if lower.contains("camelcase") || lower.contains("camel case") {
        return Some(CustomTransformOp::CamelCase);
    }
    if lower.contains("snake_case") || lower.contains("snake case") {
        return Some(CustomTransformOp::SnakeCase);
    }
    if lower.contains("title case") || lower.contains("titlecase") {
        return Some(CustomTransformOp::TitleCase);
    }
    if lower.contains("uppercase")
        || lower.contains("upper case")
        || lower.contains("all caps")
        || lower.contains("caps")
    {
        return Some(CustomTransformOp::UpperCase);
    }
    if lower.contains("lowercase") || lower.contains("lower case") {
        return Some(CustomTransformOp::LowerCase);
    }
    if lower.contains("grammar") || lower.contains("polish") || lower.contains("clean") {
        return Some(CustomTransformOp::Polish);
    }

    None
}

/// Expands common conversational contractions formally while preserving the source word's casing.
///
/// Handles both ASCII apostrophe (`'`) and Unicode right single quotation mark (`’`).
pub(crate) fn expand_formal_contractions(input: &str) -> String {
    static RE_CONTRACTIONS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)\b(?:can['’]t|won['’]t|doesn['’]t|don['’]t|didn['’]t|isn['’]t|aren['’]t|i['’]m|it['’]s|we['’]re|they['’]re|you['’]re|gonna|wanna)\b",
        )
        .unwrap()
    });

    if !RE_CONTRACTIONS.is_match(input) {
        return input.to_string();
    }

    RE_CONTRACTIONS
        .replace_all(input, |caps: &regex::Captures| {
            let matched = &caps[0];
            let norm: String = matched
                .chars()
                .map(|c| if c == '’' { '\'' } else { c.to_ascii_lowercase() })
                .collect();

            if norm == "i'm" {
                let all_upper = matched
                    .chars()
                    .filter(|c| c.is_alphabetic())
                    .all(|c| c.is_uppercase());
                return if all_upper {
                    "I AM".to_string()
                } else {
                    "I am".to_string()
                };
            }

            let base = match norm.as_str() {
                "can't" => "cannot",
                "won't" => "will not",
                "don't" => "do not",
                "doesn't" => "does not",
                "didn't" => "did not",
                "isn't" => "is not",
                "aren't" => "are not",
                "it's" => "it is",
                "we're" => "we are",
                "they're" => "they are",
                "you're" => "you are",
                "gonna" => "going to",
                "wanna" => "want to",
                _ => return matched.to_string(),
            };

            apply_contraction_case(matched, base)
        })
        .into_owned()
}

fn apply_contraction_case(matched: &str, expanded: &str) -> String {
    let mut alphas = matched.chars().filter(|c| c.is_alphabetic());
    let first_alpha = alphas.next();
    let has_alpha = first_alpha.is_some();
    let all_upper = has_alpha
        && matched
            .chars()
            .filter(|c| c.is_alphabetic())
            .all(|c| c.is_uppercase());
    if all_upper {
        expanded.to_uppercase()
    } else if matched.chars().next().is_some_and(|c| c.is_uppercase()) {
        capitalize_first(expanded)
    } else {
        expanded.to_string()
    }
}

fn post_loopback_json(
    addr: SocketAddr,
    host_header: &str,
    path: &str,
    body: &str,
    timeout: Duration,
) -> Option<(u16, String)> {
    let mut stream = TcpStream::connect_timeout(&addr, timeout).ok()?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: {host_header}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    stream.write_all(req.as_bytes()).ok()?;
    read_http_response(&mut stream)
}

fn read_http_response(stream: &mut TcpStream) -> Option<(u16, String)> {
    const MAX_RESP_BYTES: usize = 1_048_576;
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];

    loop {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if buf.len() >= MAX_RESP_BYTES {
                    break;
                }
            }
            Err(_) => break,
        }
    }

    let raw = String::from_utf8_lossy(&buf);
    let (headers_part, body_part) = raw.split_once("\r\n\r\n")?;
    let status_line = headers_part.lines().next()?;
    let status: u16 = status_line.split_whitespace().nth(1)?.parse().ok()?;

    let mut is_chunked = false;
    let mut content_length: Option<usize> = None;
    for line in headers_part.lines().skip(1) {
        if let Some((name, val)) = line.split_once(':') {
            let name_lower = name.trim().to_ascii_lowercase();
            let val_lower = val.trim().to_ascii_lowercase();
            if name_lower == "transfer-encoding" && val_lower.contains("chunked") {
                is_chunked = true;
            } else if name_lower == "content-length" {
                content_length = val_lower.parse::<usize>().ok();
            }
        }
    }

    let body = if is_chunked {
        decode_chunked_body(body_part)?
    } else if let Some(len) = content_length {
        if body_part.len() >= len {
            body_part[..len].to_string()
        } else {
            body_part.to_string()
        }
    } else {
        body_part.to_string()
    };

    Some((status, body.trim().to_string()))
}

fn decode_chunked_body(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut pos = 0usize;
    let mut out = Vec::new();

    while pos < bytes.len() {
        let rel_crlf = bytes[pos..].windows(2).position(|w| w == b"\r\n")?;
        let size_line = std::str::from_utf8(&bytes[pos..pos + rel_crlf]).ok()?;
        let hex_part = size_line.split(';').next()?.trim();
        let chunk_len = usize::from_str_radix(hex_part, 16).ok()?;
        pos += rel_crlf + 2;

        if chunk_len == 0 {
            return String::from_utf8(out).ok();
        }
        if pos.checked_add(chunk_len)? > bytes.len() {
            return None;
        }
        out.extend_from_slice(&bytes[pos..pos + chunk_len]);
        pos += chunk_len;
        if pos + 2 <= bytes.len() && &bytes[pos..pos + 2] == b"\r\n" {
            pos += 2;
        }
    }

    String::from_utf8(out).ok()
}

fn apply_shorten(cleaned: &str) -> String {
    static RE_SHORTEN_FILLERS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)\b(?:basically|essentially|actually|just wanted to say that|please note that)\b,?[ \t]*",
        )
        .unwrap()
    });
    static RE_IN_ORDER_TO: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\bin order to\b").unwrap());
    static RE_MULTI_SPACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t]{2,}").unwrap());

    let no_fillers = RE_SHORTEN_FILLERS.replace_all(cleaned, "");
    let concise = RE_IN_ORDER_TO.replace_all(&no_fillers, "to");
    let collapsed = RE_MULTI_SPACE.replace_all(concise.trim(), " ");
    let trimmed = collapsed.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    ensure_terminal_punctuation(&capitalize_first(trimmed))
}

fn to_code_comment(cleaned: &str) -> String {
    cleaned
        .lines()
        .map(|line| {
            let t = line.trim();
            if t.starts_with("//") || t.is_empty() {
                t.to_string()
            } else {
                format!("// {t}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn split_identifier_words(input: &str) -> Vec<String> {
    let mut raw_tokens: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in input.chars() {
        if ch.is_alphanumeric() {
            cur.push(ch);
        } else if !cur.is_empty() {
            raw_tokens.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        raw_tokens.push(cur);
    }

    let mut words = Vec::new();
    for tok in raw_tokens {
        let chars: Vec<char> = tok.chars().collect();
        let mut part = String::new();
        for i in 0..chars.len() {
            let c = chars[i];
            if i > 0 && c.is_uppercase() {
                let prev = chars[i - 1];
                let next_lower = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
                if prev.is_lowercase() || prev.is_numeric() || (prev.is_uppercase() && next_lower) {
                    if !part.is_empty() {
                        words.push(std::mem::take(&mut part));
                    }
                }
            }
            part.push(c);
        }
        if !part.is_empty() {
            words.push(part);
        }
    }
    words
}

fn to_camel_case(input: &str) -> String {
    let words = split_identifier_words(input);
    if words.is_empty() {
        return String::new();
    }
    let mut out = words[0].to_lowercase();
    for w in &words[1..] {
        out.push_str(&capitalize_first(&w.to_lowercase()));
    }
    out
}

fn to_snake_case(input: &str) -> String {
    split_identifier_words(input)
        .into_iter()
        .map(|w| w.to_lowercase())
        .collect::<Vec<_>>()
        .join("_")
}

fn to_title_case(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut new_word = true;
    for ch in input.chars() {
        if ch.is_whitespace() {
            new_word = true;
            out.push(ch);
        } else if new_word && ch.is_alphabetic() {
            for uc in ch.to_uppercase() {
                out.push(uc);
            }
            new_word = false;
        } else {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            if ch.is_alphanumeric() {
                new_word = false;
            }
        }
    }
    out
}

/// Validates that `host_port` resolves exclusively to a loopback IP (`127.0.0.1` / `::1`).
pub fn resolve_loopback_addr(host_port: &str) -> Option<SocketAddr> {
    let addrs = host_port.to_socket_addrs().ok()?;
    addrs.into_iter().find(|a| a.ip().is_loopback())
}

fn non_empty_or(primary: &str, fallback: &str) -> String {
    let t = primary.trim();
    if !t.is_empty() {
        t.to_string()
    } else {
        fallback.trim().to_string()
    }
}

fn strip_first_n_words(s: &str, n: usize) -> &str {
    let mut rest = s.trim();
    for _ in 0..n {
        if let Some((_, after)) = rest.split_once(char::is_whitespace) {
            rest = after.trim_start();
        } else {
            return "";
        }
    }
    rest.trim_start_matches(|c: char| matches!(c, ':' | ',' | '-'))
        .trim()
}

fn ensure_terminal_punctuation(s: &str) -> String {
    let t = s.trim();
    if t.is_empty() {
        return String::new();
    }
    if t.ends_with(['.', '!', '?', ':', ';', '"', ')']) {
        t.to_string()
    } else {
        format!("{t}.")
    }
}

fn to_bullet_list(text: &str) -> String {
    let parts: Vec<String> = if text.contains('\n') {
        text.lines()
            .map(|l| l.trim().trim_start_matches(['-', '*', '•']).trim())
            .filter(|l| !l.is_empty())
            .map(capitalize_first)
            .collect()
    } else {
        text.split(['.', ';'])
            .flat_map(|seg| seg.split(", and "))
            .map(|s| s.trim().trim_end_matches(',').trim())
            .filter(|s| !s.is_empty())
            .map(capitalize_first)
            .collect()
    };

    if parts.is_empty() {
        String::new()
    } else {
        parts
            .into_iter()
            .map(|p| format!("- {p}"))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_command_detection_and_bulletize() {
        let engine = LocalCommandEngine::default();
        let res = engine.execute(
            "turn this into bullet points",
            Some("review the specs; benchmark latency, and deploy release"),
            ContextProfile::General,
        );
        assert_eq!(res.kind, TransformKind::Bulletize);
        assert!(!res.used_local_slm);
        assert_eq!(res.text, "- Review the specs\n- Benchmark latency\n- Deploy release");
    }

    #[test]
    fn test_formalize_command() {
        let engine = LocalCommandEngine::default();
        let res = engine.execute(
            "make this formal",
            Some("we can't ship today because it's not ready"),
            ContextProfile::DocumentsEmail,
        );
        assert_eq!(res.kind, TransformKind::Formalize);
        assert_eq!(res.text, "We cannot ship today because it is not ready.");
    }

    #[test]
    fn test_loopback_validation_blocks_external_hosts() {
        assert!(resolve_loopback_addr("127.0.0.1:11434").is_some());
        assert!(resolve_loopback_addr("example.com:443").is_none());
        assert!(resolve_loopback_addr("8.8.8.8:80").is_none());
    }

    #[test]
    fn test_with_tier1_uses_custom_dictionary() {
        let mut tier1 = Tier1Engine::new();
        tier1.dictionary_mut().add_dictionary_entry("acmecorp", "AcmeCorp");
        let engine = LocalCommandEngine::with_tier1(LocalSlmConfig::default(), tier1);
        assert_eq!(engine.tier1().dictionary().apply_dictionary("acmecorp"), "AcmeCorp");

        let res = engine.execute(
            "make this formal",
            Some("acmecorp won't delay"),
            ContextProfile::DocumentsEmail,
        );
        assert_eq!(res.text, "AcmeCorp will not delay.");
    }

    #[test]
    fn test_expand_formal_contractions_case_and_unicode() {
        assert_eq!(
            expand_formal_contractions("Can't stop, we can't wait, CAN'T fail."),
            "Cannot stop, we cannot wait, CANNOT fail."
        );
        assert_eq!(
            expand_formal_contractions("I'm ready, I’m sure, I'M HERE."),
            "I am ready, I am sure, I AM HERE."
        );
        assert_eq!(
            expand_formal_contractions("they're gonna ship what you're wanna build"),
            "they are going to ship what you are want to build"
        );
    }

    #[test]
    fn test_custom_transform_handlers_and_inline_detection() {
        let engine = LocalCommandEngine::default();

        assert_eq!(
            engine
                .execute("uppercase", Some("hello world"), ContextProfile::General)
                .text,
            "HELLO WORLD"
        );
        assert_eq!(
            engine
                .execute("all caps", Some("status green"), ContextProfile::General)
                .text,
            "STATUS GREEN"
        );
        assert_eq!(
            engine
                .execute("lowercase", Some("LOUD TEXT"), ContextProfile::General)
                .text,
            "loud text"
        );
        assert_eq!(
            engine
                .execute("title case", Some("HELLO WORLD"), ContextProfile::General)
                .text,
            "Hello World"
        );
        assert_eq!(
            engine
                .execute("camelcase", Some("get user profile"), ContextProfile::IdeCode)
                .text,
            "getUserProfile"
        );
        assert_eq!(
            engine
                .execute("snake_case", Some("getUserProfile"), ContextProfile::IdeCode)
                .text,
            "get_user_profile"
        );
        assert_eq!(
            engine
                .execute("one line", Some("first line\nsecond line"), ContextProfile::General)
                .text,
            "First line Second line"
        );
        assert_eq!(
            engine
                .execute("single line", Some("alpha\n  beta"), ContextProfile::General)
                .text,
            "Alpha Beta"
        );
        assert_eq!(
            engine
                .execute("bullet", Some("review specs; ship fix"), ContextProfile::General)
                .text,
            "- Review specs\n- Ship fix"
        );
        assert_eq!(
            engine
                .execute("list", Some("first item. second item"), ContextProfile::General)
                .text,
            "- First item\n- Second item"
        );
        assert_eq!(
            engine
                .execute(
                    "concise",
                    Some("basically focus on core tests"),
                    ContextProfile::General
                )
                .text,
            "Focus on core tests."
        );
        assert_eq!(
            engine
                .execute("shorten", Some("in order to ship fast"), ContextProfile::General)
                .text,
            "To ship fast."
        );
        assert_eq!(
            engine
                .execute("formal", Some("we won't stop"), ContextProfile::DocumentsEmail)
                .text,
            "We will not stop."
        );
        assert_eq!(
            engine
                .execute("comment", Some("line one\nline two"), ContextProfile::IdeCode)
                .text,
            "// Line one\n// Line two"
        );

        let detected = detect_voice_command("snake_case: my test variable", None);
        assert_eq!(
            detected,
            Some((
                TransformKind::Custom("snake_case".to_string()),
                "my test variable".to_string()
            ))
        );
    }

    fn read_http_request(stream: &mut TcpStream) -> String {
        let _ = stream.set_read_timeout(Some(Duration::from_millis(1000)));
        let mut raw = Vec::new();
        let mut buf = [0u8; 2048];
        let mut header_end = None;
        let mut content_len = 0usize;

        while let Ok(n) = stream.read(&mut buf) {
            if n == 0 {
                break;
            }
            raw.extend_from_slice(&buf[..n]);
            if header_end.is_none() {
                if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                    header_end = Some(pos + 4);
                    let hdrs = String::from_utf8_lossy(&raw[..pos]);
                    for line in hdrs.lines().skip(1) {
                        if let Some((k, v)) = line.split_once(':') {
                            if k.trim().eq_ignore_ascii_case("content-length") {
                                content_len = v.trim().parse().unwrap_or(0);
                            }
                        }
                    }
                }
            }
            if let Some(hend) = header_end {
                if raw.len() >= hend + content_len {
                    break;
                }
            }
        }
        String::from_utf8_lossy(&raw).into_owned()
    }

    #[test]
    fn test_loopback_slm_ollama_chunked_and_openai_fallback() {
        // 1. Ollama /api/generate with Transfer-Encoding: chunked
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let req = read_http_request(&mut stream);
            assert!(req.starts_with("POST /api/generate HTTP/1.1"));
            let json = r#"{"response":"Polished locally."}"#;
            let chunk = format!("{:X}\r\n{}\r\n0\r\n\r\n", json.len(), json);
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{}",
                chunk
            );
            stream.write_all(resp.as_bytes()).unwrap();
        });

        let engine = LocalCommandEngine::new(LocalSlmConfig {
            enabled: true,
            host_port: format!("127.0.0.1:{port}"),
            model: "qwen2.5:0.5b".to_string(),
            timeout_ms: 1000,
        });
        let res = engine.execute("polish this", Some("rough text"), ContextProfile::General);
        handle.join().unwrap();
        assert!(res.used_local_slm);
        assert_eq!(res.text, "Polished locally.");

        // 2. 404 on /api/generate -> fallback to OpenAI /v1/chat/completions
        let listener2 = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port2 = listener2.local_addr().unwrap().port();
        let handle2 = std::thread::spawn(move || {
            let (mut s1, _) = listener2.accept().unwrap();
            let r1 = read_http_request(&mut s1);
            assert!(r1.starts_with("POST /api/generate HTTP/1.1"));
            s1.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .unwrap();
            drop(s1);

            let (mut s2, _) = listener2.accept().unwrap();
            let r2 = read_http_request(&mut s2);
            assert!(r2.starts_with("POST /v1/chat/completions HTTP/1.1"));
            let oai_json = r#"{"choices":[{"message":{"content":"OpenAI loopback output."}}]}"#;
            let resp2 = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                oai_json.len(),
                oai_json
            );
            s2.write_all(resp2.as_bytes()).unwrap();
        });

        let engine2 = LocalCommandEngine::new(LocalSlmConfig {
            enabled: true,
            host_port: format!("127.0.0.1:{port2}"),
            model: "local-model".to_string(),
            timeout_ms: 1000,
        });
        let res2 = engine2.execute("polish this", Some("draft"), ContextProfile::General);
        handle2.join().unwrap();
        assert!(res2.used_local_slm);
        assert_eq!(res2.text, "OpenAI loopback output.");
    }
}
