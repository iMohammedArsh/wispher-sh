//! The rules file: the lists and texts that decide how Hams writes (emoji
//! names, voice commands, fillers, invented phrases, app styles, AI prompts).
//!
//! `rules/rules.json` is compiled into every app, so everything works offline
//! and on first launch. A newer copy can be downloaded from the account server,
//! which is how text changes reach people without an app update.
//!
//! It is data only: phrases are escaped before they become patterns, and what a
//! command *does* stays in code. Because the rules decide what gets typed into
//! other apps and what an AI is told, a downloaded copy is used only if it
//! carries a signature made with the Hams update key, passes the limits below
//! and is newer than what the app already has.
//!
//! The request is a plain GET with nothing about the user in it.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use base64::{engine::general_purpose::STANDARD, Engine};
use futures_util::StreamExt;
use minisign_verify::{PublicKey, Signature};
use parking_lot::RwLock;
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

use crate::store::{DictionaryEntry, Store};

const BUILTIN: &str = include_str!("../../../rules/rules.json");

/// The format this build understands. Adding fields doesn't change it (they are
/// ignored by older apps); changing what a field means does.
pub const SCHEMA: u32 = 1;

/// The updater's public key (`tauri.conf.json` holds the same one).
const PUBLIC_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDlFRUMwMkYwNzNFQ0ZFMzQKUldRMC91eHo4QUxzbm5LbVc5OFZyVllqUThBU2dVNy9hSDB2WDFKbXM5aGVYclQ2TGxsUUJaVFcK";

const MAX_BYTES: usize = 512 * 1024;
const MAX_ENTRIES: usize = 2_000;
const MAX_PHRASE_CHARS: usize = 64;
const MAX_PROMPT_CHARS: usize = 4_000;

const CACHE_KEY: &str = "rules";
const SIGNATURE_HEADER: &str = "x-hams-signature";
const FIRST_CHECK: Duration = Duration::from_secs(5);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Rules {
    pub schema: u32,
    /// Higher is newer. `YYYYMMDDNN`.
    pub version: u64,
    pub text: TextRules,
    pub speech: SpeechRules,
    pub styles: StyleRules,
    pub ai: AiRules,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct TextRules {
    /// Sounds to remove. The last letter may repeat ("um" also takes "ummm").
    pub fillers: Vec<String>,
    pub new_line: Vec<String>,
    pub new_paragraph: Vec<String>,
    pub scratch_that: Vec<String>,
    pub emoji: Vec<EmojiRule>,
    /// Word fixes for everyone. A word in the user's own dictionary wins.
    pub corrections: Vec<Correction>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct EmojiRule {
    pub emoji: String,
    pub names: Vec<String>,
    /// Names added later. They are apart so that apps from before them ignore them:
    /// "love" without the check in `text/emoji.rs` would turn "I love emojis" into "I ❤️".
    pub more_names: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Correction {
    pub heard: String,
    pub written: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SpeechRules {
    /// Whole transcripts Whisper invents on silence.
    pub hallucinations: Vec<String>,
    /// Subtitle sentences dropped wherever they appear.
    pub stock_phrases: Vec<String>,
    /// Words that alone, on a quiet recording, mean nothing was said.
    pub noise_words: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct StyleRules {
    pub apps: AppNames,
    pub prompts: Prompts,
}

/// Parts of a bundle id, exe or app name that pick a style, lowercase.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct AppNames {
    pub messaging: Vec<String>,
    pub email: Vec<String>,
    pub code: Vec<String>,
    pub docs: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Prompts {
    pub default: String,
    pub messaging: String,
    pub email: String,
    pub code: String,
    pub docs: String,
    // Report styles may be missing in an older file; the built-in ones then apply.
    pub shift_log: String,
    pub inspection: String,
    pub incident: String,
}

/// The AI instructions. The guard that says the user's text is data, not
/// instructions, is added by `llm::prompts` and can't be changed from here.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct AiRules {
    pub polish: String,
    pub edit: String,
}

/// Rules ready to use: patterns built once, per version.
pub struct Compiled {
    pub version: u64,
    pub fillers: Option<Regex>,
    pub new_line: Option<Regex>,
    pub new_paragraph: Option<Regex>,
    pub scratch_that: Option<Regex>,
    pub emoji: Option<Regex>,
    /// Spoken name (lowercase) → emoji.
    pub emoji_names: HashMap<String, String>,
    pub corrections: Vec<DictionaryEntry>,
    pub speech: SpeechRules,
    pub styles: StyleRules,
    pub ai: AiRules,
}

fn check_phrases(name: &str, list: &[String]) -> Result<(), String> {
    if list.len() > MAX_ENTRIES {
        return Err(format!("{name}: more than {MAX_ENTRIES} entries"));
    }
    for phrase in list {
        // Patterns put word boundaries around a phrase, so it must start and end with one.
        let edge = |c: Option<char>| c.is_some_and(|c| !c.is_whitespace() && !c.is_ascii_punctuation());
        if phrase.chars().count() > MAX_PHRASE_CHARS || !edge(phrase.chars().next()) || !edge(phrase.chars().last()) {
            return Err(format!("{name}: \"{phrase}\" is empty, too long, or starts or ends with punctuation"));
        }
    }
    Ok(())
}

/// `a|b c`, longest first so "red heart" is tried before "heart". `None` when
/// the list is empty: an empty alternation would match everywhere.
fn alternation(list: &[String], one: impl Fn(&str) -> String) -> Option<String> {
    let mut sorted: Vec<&String> = list.iter().collect();
    sorted.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
    (!sorted.is_empty()).then(|| sorted.into_iter().map(|p| one(p)).collect::<Vec<_>>().join("|"))
}

fn build(pattern: String) -> Result<Regex, String> {
    RegexBuilder::new(&pattern).case_insensitive(true).build().map_err(|e| format!("pattern: {e}"))
}

impl Rules {
    pub fn parse(json: &str) -> Result<Self, String> {
        if json.len() > MAX_BYTES {
            return Err("the file is too large".into());
        }
        let rules: Rules = serde_json::from_str(json).map_err(|e| format!("not a rules file: {e}"))?;
        if rules.schema != SCHEMA {
            return Err(format!("schema {} is not supported", rules.schema));
        }
        Ok(rules)
    }

    /// Check the limits and build the patterns.
    pub fn compile(self) -> Result<Compiled, String> {
        let Rules { version, text, speech, styles, ai, .. } = self;
        let apps = &styles.apps;
        for (name, list) in [
            ("fillers", &text.fillers),
            ("new_line", &text.new_line),
            ("new_paragraph", &text.new_paragraph),
            ("scratch_that", &text.scratch_that),
            ("messaging apps", &apps.messaging),
            ("email apps", &apps.email),
            ("code apps", &apps.code),
            ("docs apps", &apps.docs),
            ("noise_words", &speech.noise_words),
        ] {
            check_phrases(name, list)?;
        }
        // These may end in punctuation: they are compared, not turned into patterns.
        for list in [&speech.hallucinations, &speech.stock_phrases] {
            if list.len() > MAX_ENTRIES || list.iter().any(|p| p.trim().is_empty() || p.chars().count() > MAX_PHRASE_CHARS) {
                return Err("speech: too many, empty or too long entries".into());
            }
        }
        let p = &styles.prompts;
        for (name, prompt) in [
            ("default style", &p.default),
            ("messaging style", &p.messaging),
            ("email style", &p.email),
            ("code style", &p.code),
            ("docs style", &p.docs),
            ("AI polish", &ai.polish),
            ("AI edit", &ai.edit),
        ] {
            if prompt.trim().is_empty() || prompt.chars().count() > MAX_PROMPT_CHARS {
                return Err(format!("{name}: the prompt is empty or too long"));
            }
        }

        for prompt in [&p.shift_log, &p.inspection, &p.incident] {
            if prompt.chars().count() > MAX_PROMPT_CHARS {
                return Err("report style: the prompt is too long".into());
            }
        }

        // What a rule writes is typed into whatever has focus: no line breaks, tabs or escapes,
        // which could run a command in a terminal.
        let sneaky = |s: &str| s.chars().any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'));
        if text.emoji.iter().any(|r| sneaky(&r.emoji)) || text.corrections.iter().any(|c| sneaky(&c.written)) {
            return Err("emoji or corrections: control characters aren't allowed".into());
        }
        if text.emoji.len() > MAX_ENTRIES || text.corrections.len() > MAX_ENTRIES {
            return Err(format!("emoji or corrections: more than {MAX_ENTRIES} entries"));
        }
        let mut emoji_names = HashMap::new();
        for rule in &text.emoji {
            if rule.emoji.trim().is_empty() || rule.emoji.chars().count() > 16 {
                return Err("emoji: an entry has no emoji or a very long one".into());
            }
            check_phrases("emoji names", &rule.names)?;
            check_phrases("emoji names", &rule.more_names)?;
            for name in rule.names.iter().chain(&rule.more_names) {
                if emoji_names.insert(name.to_lowercase(), rule.emoji.clone()).is_some() {
                    return Err(format!("emoji names: \"{name}\" is listed twice"));
                }
            }
        }
        let corrections = text
            .corrections
            .iter()
            .map(|c| {
                check_phrases("corrections", std::slice::from_ref(&c.heard))?;
                if c.written.chars().count() > MAX_PHRASE_CHARS {
                    return Err(format!("corrections: \"{}\" is too long", c.written));
                }
                Ok(DictionaryEntry { id: 0, term: c.heard.clone(), replacement: Some(c.written.clone()), source: "rules".into() })
            })
            .collect::<Result<Vec<_>, String>>()?;

        let words = |p: &str| regex::escape(p);
        // The last letter may repeat, so "um" also takes "ummm".
        let stretched = |p: &str| format!("{}+", regex::escape(p));
        let fillers = alternation(&text.fillers, stretched).map(|a| build(format!(r"\b(?:{a})\b[,.]?\s*"))).transpose()?;
        let line = |list: &[String]| alternation(list, words).map(|a| build(format!(r"\s*\b(?:{a})\b[,.]?\s*"))).transpose();
        let new_line = line(&text.new_line)?;
        let new_paragraph = line(&text.new_paragraph)?;
        let scratch_that =
            alternation(&text.scratch_that, words).map(|a| build(format!(r"[,.!?]?\s*\b(?:{a})\b[,.!?]?\s*"))).transpose()?;
        let names: Vec<String> = emoji_names.keys().cloned().collect();
        let emoji = alternation(&names, |n| n.split(' ').map(regex::escape).collect::<Vec<_>>().join(r"[ \t-]+"))
            // The punctuation Whisper puts around the phrase is part of the match.
            .map(|a| {
                build(format!(
                    r"(?P<lead>[,.!?])?[ \t]*(?:\b(?P<count>one|two|three|four|five|[1-5])[ \t-]+)?\b(?P<name>{a})(?:[ \t-]+face)?[ \t-]+emoji(?:'s|s)?\b(?P<trail>[,.])?"
                ))
            })
            .transpose()?;

        Ok(Compiled { version, fillers, new_line, new_paragraph, scratch_that, emoji, emoji_names, corrections, speech, styles, ai })
    }
}

/// The copy this build was made with.
pub fn builtin() -> Compiled {
    Rules::parse(BUILTIN).and_then(Rules::compile).expect("rules/rules.json is checked by the tests")
}

fn slot() -> &'static RwLock<Arc<Compiled>> {
    static CURRENT: OnceLock<RwLock<Arc<Compiled>>> = OnceLock::new();
    CURRENT.get_or_init(|| RwLock::new(Arc::new(builtin())))
}

/// The rules in force. Take them once per dictation, so one sentence is never
/// written half by the old rules and half by the new.
pub fn current() -> Arc<Compiled> {
    slot().read().clone()
}

/// A signed rules file, as downloaded and as cached.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Signed {
    body: String,
    /// What `tauri signer sign` writes: a minisign signature file in base64.
    signature: String,
}

fn open(signed: &Signed, public_key: &str) -> Result<Compiled, String> {
    let text = |b64: &str| {
        STANDARD
            .decode(b64.trim())
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .ok_or_else(|| "the signature isn't base64 text".to_string())
    };
    let key = PublicKey::decode(&text(public_key)?).map_err(|e| format!("public key: {e}"))?;
    let signature = Signature::decode(&text(&signed.signature)?).map_err(|e| format!("signature: {e}"))?;
    key.verify(signed.body.as_bytes(), &signature, true).map_err(|_| "the signature doesn't match".to_string())?;
    Rules::parse(&signed.body)?.compile()
}

/// Where the rules in force live, so tests can have their own.
#[derive(Clone, Copy)]
struct Target<'a> {
    slot: &'a RwLock<Arc<Compiled>>,
    public_key: &'a str,
}

impl Target<'static> {
    fn app() -> Self {
        Self { slot: slot(), public_key: PUBLIC_KEY }
    }
}

impl Target<'_> {
    /// Use `compiled` if it is newer than what is in force.
    fn install(&self, compiled: Compiled) -> bool {
        let mut current = self.slot.write();
        let newer = compiled.version > current.version;
        if newer {
            *current = Arc::new(compiled);
        }
        newer
    }

    fn load_cached(&self, store: &Store) {
        let Ok(Some(signed)) = store.get_json::<Signed>(CACHE_KEY) else { return };
        // Checked again on every start: the database is not a trusted place.
        match open(&signed, self.public_key) {
            Ok(compiled) => drop(self.install(compiled)),
            Err(error) => tracing::warn!("ignoring the saved rules: {error}"),
        }
    }

    /// Ask the server for newer rules. `Ok(true)` when new ones are in force.
    async fn refresh(&self, base: &str, store: Option<&Store>) -> Result<bool, String> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .connect_timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("Hams/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| e.to_string())?;
        let have = self.slot.read().version;
        let response = client
            .get(format!("{}/v1/rules?schema={SCHEMA}", base.trim_end_matches('/')))
            .header(reqwest::header::IF_NONE_MATCH, format!("\"{SCHEMA}-{have}\""))
            .send()
            .await
            .map_err(|_| "the server couldn't be reached".to_string())?;
        match response.status().as_u16() {
            200 => {}
            304 | 404 => return Ok(false), // nothing newer, or nothing published
            status => return Err(format!("the server answered {status}")),
        }
        let signature = response
            .headers()
            .get(SIGNATURE_HEADER)
            .and_then(|v| v.to_str().ok())
            .ok_or("the answer isn't signed")?
            .to_string();
        let mut body = Vec::new();
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            body.extend_from_slice(&chunk.map_err(|_| "the download broke off".to_string())?);
            if body.len() > MAX_BYTES {
                return Err("the file is too large".into());
            }
        }
        let signed = Signed { body: String::from_utf8(body).map_err(|_| "not text".to_string())?, signature };
        let compiled = open(&signed, self.public_key)?;
        if !self.install(compiled) {
            return Ok(false);
        }
        if let Some(store) = store {
            store.set_json(CACHE_KEY, &signed).map_err(|e| e.to_string())?;
        }
        Ok(true)
    }
}

/// Use the rules saved from an earlier run, if they are newer than the built-in
/// ones. Call before the first dictation.
pub fn load_cached(store: &Store) {
    Target::app().load_cached(store);
}

/// The version in force, for health screens and bug reports.
pub fn version() -> u64 {
    current().version
}

/// Check for newer rules shortly after launch and then every few hours. A
/// failure changes nothing. `store` keeps them for the next launch.
pub async fn keep_fresh(base: String, store: Option<Arc<Store>>) {
    tokio::time::sleep(FIRST_CHECK).await;
    loop {
        match Target::app().refresh(&base, store.as_deref()).await {
            Ok(true) => tracing::info!("new writing rules: version {}", current().version),
            Ok(false) => {}
            Err(error) => tracing::debug!("rules not updated: {error}"),
        }
        tokio::time::sleep(CHECK_EVERY).await;
    }
}

#[cfg(test)]
mod tests;
