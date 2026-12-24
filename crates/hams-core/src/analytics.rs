//! Anonymous usage counts, sent to PostHog, so we can tell whether Hams is being used and
//! where it fails. Off until the person says yes.
//!
//! What may leave the device is exactly what [`Event`] can hold: numbers put into ranges, and
//! fixed words. There is no field that takes text, so nothing a person said, typed or named
//! can be sent. Changing [`Event`] changes what both privacy pages promise: update them first.
//!
//! An event is tied to a random id made for this purpose only, never to the account, the email
//! or the device. Turning the switch off deletes the id. Sending is one try on its own thread:
//! dictation never waits for it, and an offline device just drops it.

use std::sync::OnceLock;
use std::time::Duration;

use serde_json::{json, Value};

use crate::llm::styles::Style;
use crate::settings::{AiProvider, Settings, SpeechEngine};
use crate::store::Store;

/// The PostHog project's key (`phc_…`). PostHog means it to be public. Empty switches the whole
/// thing off: nothing is asked and nothing is sent.
pub const KEY: &str = "";
/// The project's region: `https://us.i.posthog.com` or `https://eu.i.posthog.com`.
pub const HOST: &str = "https://us.i.posthog.com";

/// Where the random id is kept (`Store::erase_all` removes it too).
const ID: &str = "usage_id";
const TIMEOUT: Duration = Duration::from_secs(5);

static APP_VERSION: OnceLock<String> = OnceLock::new();

/// Each app says which version it is, once, before the first event.
pub fn set_app_version(version: &str) {
    let _ = APP_VERSION.set(version.to_string());
}

/// Whether there is anywhere to send to, so the apps know whether to ask.
pub fn configured() -> bool {
    !KEY.is_empty()
}

/// Something a person did, other than a dictation.
#[derive(Debug, Clone, Copy)]
pub enum Feature {
    /// Rewrote a dictation in another style.
    Rewrite,
    VoiceNote,
    MeetingNote,
    /// Added or changed a dictionary word.
    WordSaved,
    SnippetSaved,
    MyStyleMade,
    /// The keyboard's buttons.
    Fix,
    Polite,
    Mine,
}

impl Feature {
    fn name(self) -> &'static str {
        match self {
            Feature::Rewrite => "rewrite",
            Feature::VoiceNote => "voice_note",
            Feature::MeetingNote => "meeting_note",
            Feature::WordSaved => "word_saved",
            Feature::SnippetSaved => "snippet_saved",
            Feature::MyStyleMade => "my_style_made",
            Feature::Fix => "fix",
            Feature::Polite => "polite",
            Feature::Mine => "mine",
        }
    }
}

#[derive(Debug, Clone)]
pub enum Event {
    /// With how Hams is set up, in fixed words.
    AppStarted {
        speech: &'static str,
        ai: &'static str,
        learn_style: bool,
    },
    Dictation {
        words: i64,
        duration_ms: u64,
        style: Style,
        /// Which speech engine wrote it, in fixed words.
        engine: &'static str,
        /// The AI step ran.
        polished: bool,
        /// "pasted", "copied" or "failed".
        delivery: &'static str,
        /// Locked on, not held.
        hands_free: bool,
        /// A spoken instruction (command mode), not dictated text.
        command: bool,
    },
    /// `stage` is "speech" (turning it into text) or "other".
    DictationFailed {
        stage: &'static str,
    },
    Used(Feature),
    /// A setup screen was reached, or setup ended. One of [`SETUP_STEPS`].
    Setup(&'static str),
}

/// The setup screens, in fixed words. "done" is setup finished, "skipped" left early.
const SETUP_STEPS: [&str; 9] =
    ["language", "keyboard", "keyboard_choose", "permissions", "microphone", "speech", "try", "done", "skipped"];

impl Event {
    /// A step the app names; anything that isn't on the list is dropped.
    pub fn setup(step: &str) -> Option<Self> {
        SETUP_STEPS.iter().find(|s| **s == step).map(|s| Event::Setup(s))
    }

    /// Which kind of engine and AI are set, never their addresses or keys.
    pub fn app_started(settings: &Settings) -> Self {
        let speech = match settings.speech.engine {
            SpeechEngine::Local => "local",
            SpeechEngine::Remote => "own_server",
            SpeechEngine::Cloud => "hams_cloud",
            SpeechEngine::Auto => "auto",
        };
        let ai = match settings.ai.provider {
            AiProvider::Off => "off",
            AiProvider::Hams => "hams_cloud",
            _ => "own_provider",
        };
        Event::AppStarted { speech, ai, learn_style: settings.learn_style }
    }
}

/// A range instead of the exact number: enough to learn from, and it says less about anyone.
fn range(n: i64, edges: &[i64]) -> String {
    let mut low = 0;
    for &edge in edges {
        if n < edge {
            return format!("{low}-{}", edge - 1);
        }
        low = edge;
    }
    format!("{low}+")
}

/// The request body. `languages` are the codes picked in Settings; anything that isn't a short
/// code is left out, so a hand-edited settings file can't smuggle words in.
fn body(key: &str, id: &str, platform: &str, version: &str, languages: &[String], event: &Event) -> Value {
    let languages: Vec<&String> =
        languages.iter().filter(|l| (2..=3).contains(&l.len()) && l.bytes().all(|b| b.is_ascii_lowercase())).collect();
    let mut properties = json!({
        "platform": platform,
        "app_version": version,
        "languages": languages,
        // No person profile and no looking up where the address is.
        "$process_person_profile": false,
        "$geoip_disable": true,
    });
    let name = match event {
        Event::AppStarted { speech, ai, learn_style } => {
            properties["speech"] = json!(speech);
            properties["ai"] = json!(ai);
            properties["learn_style"] = json!(learn_style);
            "app_started"
        }
        Event::DictationFailed { stage } => {
            properties["stage"] = json!(stage);
            "dictation_failed"
        }
        Event::Setup(step) => {
            properties["step"] = json!(step);
            "setup_step"
        }
        Event::Used(feature) => {
            properties["feature"] = json!(feature.name());
            "feature_used"
        }
        Event::Dictation { words, duration_ms, style, engine, polished, delivery, hands_free, command } => {
            properties["hands_free"] = json!(hands_free);
            properties["command"] = json!(command);
            properties["words"] = json!(range(*words, &[10, 30, 100, 300]));
            properties["seconds"] = json!(range((*duration_ms / 1000) as i64, &[5, 15, 60, 180]));
            properties["style"] = json!(style.id());
            properties["engine"] = json!(engine);
            properties["polished"] = json!(polished);
            properties["delivery"] = json!(delivery);
            "dictation"
        }
    };
    json!({ "api_key": key, "event": name, "distinct_id": id, "properties": properties })
}

fn random_id() -> Option<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).ok()?;
    Some(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// The id to send under, only if the person said yes. A no (or a yes taken back) forgets it.
fn id_if_allowed(settings: &Settings, store: &Store) -> Option<String> {
    let kept = store.get_json::<Option<String>>(ID).ok().flatten().flatten();
    if settings.share_usage != Some(true) {
        if kept.is_some() {
            let _ = store.set_json::<Option<String>>(ID, &None);
        }
        return None;
    }
    if kept.is_some() {
        return kept;
    }
    let id = random_id()?;
    store.set_json(ID, &Some(id.clone())).ok()?;
    Some(id)
}

/// Count one thing, if the person allows it. Never blocks and never fails.
pub fn track(settings: &Settings, store: &Store, event: Event) {
    if !configured() {
        return;
    }
    let Some(id) = id_if_allowed(settings, store) else { return };
    let version = APP_VERSION.get().map_or("unknown", String::as_str);
    let spoken = crate::insights::spoken(settings);
    let body = body(KEY, &id, std::env::consts::OS, version, &spoken, &event);
    std::thread::spawn(move || {
        let client = reqwest::blocking::Client::builder()
            .timeout(TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build();
        let sent = client.and_then(|c| c.post(format!("{HOST}/i/v0/e/")).json(&body).send());
        if let Err(e) = sent {
            tracing::debug!("Usage count not sent: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dictation() -> Event {
        Event::Dictation {
            words: 42,
            duration_ms: 12_400,
            style: Style::Email,
            engine: "local",
            polished: true,
            delivery: "pasted",
            hands_free: true,
            command: false,
        }
    }

    #[test]
    fn numbers_become_ranges() {
        assert_eq!(range(0, &[10, 30]), "0-9");
        assert_eq!(range(10, &[10, 30]), "10-29");
        assert_eq!(range(500, &[10, 30]), "30+");
    }

    #[test]
    fn a_dictation_sends_ranges_and_fixed_words_only() {
        let out = body("phc_test", "abc", "macos", "1.0.0", &["en".into(), "my secret plan".into()], &dictation());
        assert_eq!(out["event"], "dictation");
        assert_eq!(out["distinct_id"], "abc");
        let mut names: Vec<&str> = out["properties"].as_object().unwrap().keys().map(String::as_str).collect();
        names.sort_unstable();
        assert_eq!(
            names,
            [
                "$geoip_disable", "$process_person_profile", "app_version", "command", "delivery", "engine",
                "hands_free", "languages", "platform", "polished", "seconds", "style", "words",
            ],
            "a new property changes what the privacy pages promise"
        );
        assert_eq!(out["properties"]["words"], "30-99");
        assert_eq!(out["properties"]["seconds"], "5-14");
        assert_eq!(out["properties"]["languages"], json!(["en"]));
    }

    #[test]
    fn setup_and_features_are_fixed_words() {
        let mut settings = Settings::default();
        settings.speech.remote_url = "http://my-private-box:8080".into();
        settings.speech.engine = SpeechEngine::Remote;
        let out = body("k", "id", "android", "1", &[], &Event::app_started(&settings));
        assert_eq!(out["properties"]["speech"], "own_server");
        assert!(!out.to_string().contains("my-private-box"), "never an address");
        let used = body("k", "id", "android", "1", &[], &Event::Used(Feature::MeetingNote));
        assert_eq!(used["event"], "feature_used");
        assert_eq!(used["properties"]["feature"], "meeting_note");
    }

    #[test]
    fn only_listed_setup_steps_are_counted() {
        assert!(Event::setup("my name is Sam").is_none());
        let out = body("k", "id", "macos", "1", &[], &Event::setup("speech").unwrap());
        assert_eq!(out["event"], "setup_step");
        assert_eq!(out["properties"]["step"], "speech");
    }

    #[test]
    fn nothing_is_identified_until_they_say_yes_and_no_forgets() {
        let store = Store::open_in_memory().unwrap();
        let mut settings = Settings::default();
        assert_eq!(id_if_allowed(&settings, &store), None, "not asked yet");
        settings.share_usage = Some(true);
        let id = id_if_allowed(&settings, &store).unwrap();
        assert_eq!(id.len(), 32);
        assert_eq!(id_if_allowed(&settings, &store), Some(id.clone()), "the same one while allowed");
        settings.share_usage = Some(false);
        assert_eq!(id_if_allowed(&settings, &store), None);
        settings.share_usage = Some(true);
        assert_ne!(id_if_allowed(&settings, &store), Some(id), "a new one after saying no");
    }
}
