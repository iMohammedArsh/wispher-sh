//! The engine driven the way a phone keyboard drives it: a fake [`Host`] holds
//! a text field and records what the engine asks of it.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use hams_core::stt::SttRequest;

use super::*;

/// A text field with a cursor at the end.
struct FakeHost {
    field: Mutex<FieldInfo>,
    text: Mutex<String>,
    clipboard: Mutex<Option<String>>,
    statuses: Mutex<Vec<DictationStatus>>,
    mic_allowed: AtomicBool,
    mic_open: AtomicBool,
    /// The engine, so mic_start can feed it speech like a real microphone.
    engine: Mutex<Option<std::sync::Weak<HamsEngine>>>,
}

impl FakeHost {
    fn new(kind: FieldKind) -> Arc<Self> {
        Arc::new(Self {
            field: Mutex::new(FieldInfo { token: 1, package: "com.whatsapp".into(), app_name: "WhatsApp".into(), kind, private: false }),
            text: Mutex::new(String::new()),
            clipboard: Mutex::new(None),
            statuses: Mutex::new(Vec::new()),
            mic_allowed: AtomicBool::new(true),
            mic_open: AtomicBool::new(false),
            engine: Mutex::new(None),
        })
    }

    fn last_phase(&self) -> Option<Phase> {
        self.statuses.lock().last().map(|s| s.phase)
    }

    fn wait_for(&self, phase: Phase) -> DictationStatus {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(status) = self.statuses.lock().iter().rev().find(|s| s.phase == phase) {
                return status.clone();
            }
            assert!(Instant::now() < deadline, "never reached {phase:?}; saw {:?}", self.statuses.lock());
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Host for FakeHost {
    fn mic_start(&self) -> bool {
        if !self.mic_allowed.load(Ordering::SeqCst) {
            return false;
        }
        self.mic_open.store(true, Ordering::SeqCst);
        // Like AudioRecord: frames start arriving shortly after the mic opens.
        if let Some(engine) = self.engine.lock().as_ref().and_then(|w| w.upgrade()) {
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(20));
                let speech: Vec<f32> = (0..32_000).map(|i| (i as f32 * 0.07).sin() * 0.4).collect();
                engine.push_audio(speech, 16_000);
            });
        }
        true
    }
    fn mic_stop(&self) {
        self.mic_open.store(false, Ordering::SeqCst);
    }
    fn field(&self) -> FieldInfo {
        self.field.lock().clone()
    }
    fn text_before_cursor(&self, max_utf16: u32) -> String {
        let text = self.text.lock();
        let units: Vec<u16> = text.encode_utf16().collect();
        let start = units.len().saturating_sub(max_utf16 as usize);
        String::from_utf16_lossy(&units[start..])
    }
    fn selected_text(&self) -> String {
        String::new()
    }
    fn field_text(&self) -> String {
        self.text.lock().clone()
    }
    fn commit(&self, token: u64, text: String) -> bool {
        if token != self.field.lock().token {
            return false;
        }
        self.text.lock().push_str(&text);
        true
    }
    fn delete_before_cursor(&self, token: u64, count: u32) -> bool {
        if token != self.field.lock().token {
            return false;
        }
        let mut text = self.text.lock();
        let units: Vec<u16> = text.encode_utf16().collect();
        let keep = units.len().saturating_sub(count as usize);
        *text = String::from_utf16_lossy(&units[..keep]);
        true
    }
    fn copy(&self, text: String) {
        *self.clipboard.lock() = Some(text);
    }
    fn on_status(&self, status: DictationStatus) {
        self.statuses.lock().push(status);
    }
    fn on_level(&self, _level: f32) {}
    fn on_note_progress(&self, _: String) {}
    fn on_partial(&self, _text: String) {}
    fn on_data_changed(&self) {}
    fn on_account_changed(&self) {}
    fn log(&self, _level: u8, _message: String) {}
}

#[derive(Default)]
struct FakeVault(Mutex<std::collections::HashMap<String, String>>);

impl SecretVault for FakeVault {
    fn get(&self, account: String) -> Option<String> {
        self.0.lock().get(&account).cloned()
    }
    fn set(&self, account: String, value: String) -> bool {
        if value.is_empty() {
            self.0.lock().remove(&account);
        } else {
            self.0.lock().insert(account, value);
        }
        true
    }
}

/// Always "hears" the same words.
struct FakeWhisper(&'static str);

impl Transcriber for FakeWhisper {
    fn transcribe(&self, _: &[f32], _: &SttRequest) -> AppResult<String> {
        Ok(self.0.to_string())
    }
}

fn temp_dir() -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "hams-mobile-test-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir.to_string_lossy().into_owned()
}

fn device() -> DeviceDetails {
    // An address on this computer where nothing listens: with no `test_server`, a signed-in engine
    // asks the real account server, which refuses the made-up sign-in and signs the test out.
    DeviceDetails { name: "Test Phone".into(), app_version: "1".into(), test_server: Some("http://127.0.0.1:9".into()), test_cloud: None }
}

/// Dictation needs an account: puts a cached one in the database before the engine opens it.
fn sign_in(data_dir: &str) {
    let _ = std::fs::create_dir_all(data_dir);
    let store = Store::open(&std::path::Path::new(data_dir).join("hams.sqlite3")).unwrap();
    store.set_json("account", &serde_json::json!({ "id": "u1", "email": "a@example.com", "plan": "free" })).unwrap();
}

fn engine_at(data_dir: &str, host: &Arc<FakeHost>, heard: &'static str) -> Arc<HamsEngine> {
    let vault = Arc::new(FakeVault::default());
    let engine = Arc::new(HamsEngine::build(data_dir, host.clone(), vault, Arc::new(FakeWhisper(heard)), device()).unwrap());
    *host.engine.lock() = Some(Arc::downgrade(&engine));
    engine
}

fn engine(host: &Arc<FakeHost>, heard: &'static str) -> Arc<HamsEngine> {
    let dir = temp_dir();
    sign_in(&dir);
    engine_at(&dir, host, heard)
}

#[test]
fn a_test_engine_never_works_in_the_real_data_folder() {
    let host = FakeHost::new(FieldKind::Text);
    let _engine = engine(&host, "hello");
    assert!(hams_core::paths::models_dir().starts_with(std::env::temp_dir()), "erasing would delete real models");
}

#[test]
fn signed_out_the_keyboard_records_nothing() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine_at(&temp_dir(), &host, "hello");
    assert_eq!(engine.account_json(), "null");
    engine.press(Pad::Dictate);
    let error = host.wait_for(Phase::Error);
    assert_eq!(error.message.as_deref(), Some(controller::SIGN_IN_FIRST));
    assert!(!host.mic_open.load(Ordering::SeqCst));
    assert!(host.text.lock().is_empty());
}

#[test]
fn only_a_development_computer_can_replace_the_account_server() {
    assert_eq!(account_server(Some("http://10.0.2.2:8788")), "http://10.0.2.2:8788");
    for other in [None, Some("http://evil.example"), Some("https://evil.example"), Some("http://10.0.2.2.evil.example")] {
        assert_eq!(account_server(other), "https://api.wusla.co", "{other:?}");
    }
}

/// Hold the pad long enough to be a hold (not a tap), then let go.
fn hold_and_speak(engine: &HamsEngine, host: &FakeHost) {
    engine.press(Pad::Dictate);
    host.wait_for(Phase::Recording);
    std::thread::sleep(Duration::from_millis(400));
    engine.release(Pad::Dictate);
}

#[test]
fn hold_to_talk_inserts_cleaned_text_into_the_field() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine(&host, "um so send it to alex tomorrow");
    hold_and_speak(&engine, &host);
    let done = host.wait_for(Phase::Done);
    let written = done.text.unwrap();
    assert_eq!(*host.text.lock(), written);
    assert!(written.starts_with("So send it to alex tomorrow") || written.starts_with("Send it"), "{written}");
    assert!(!host.mic_open.load(Ordering::SeqCst), "the mic stays open only while recording");
    assert!(host.clipboard.lock().is_none());

    // History is written right after delivery.
    let deadline = Instant::now() + Duration::from_secs(2);
    let last = loop {
        if let Some(last) = engine.last_dictation() {
            break last;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(last.raw, "um so send it to alex tomorrow");
    assert_eq!(last.text, written);
    assert_eq!(last.app, "WhatsApp");
}

#[test]
fn a_second_dictation_gets_a_space_and_undo_removes_only_it() {
    let host = FakeHost::new(FieldKind::Text);
    *host.text.lock() = "Hello.".into();
    let engine = engine(&host, "see you soon");
    hold_and_speak(&engine, &host);
    host.wait_for(Phase::Done);
    // WhatsApp gets the Messaging style: no closing period.
    assert_eq!(*host.text.lock(), "Hello. See you soon");
    assert!(engine.can_undo());
    assert!(engine.undo_last());
    assert_eq!(*host.text.lock(), "Hello.");
    assert!(!engine.undo_last(), "undo applies once");
}

/// A browser's private tab asks keyboards not to learn from what is typed.
#[test]
fn nothing_said_into_a_private_field_is_remembered() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine(&host, "see you soon");
    hold_and_speak(&engine, &host);
    host.wait_for(Phase::Done);
    let deadline = Instant::now() + Duration::from_secs(2);
    while engine.last_dictation().is_none() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    let older = engine.last_dictation().unwrap().id;

    {
        let mut field = host.field.lock();
        field.token = 2;
        field.private = true;
    }
    host.text.lock().clear();
    // "Done" and the saved history come a moment before the engine takes the next press, so on a
    // slow computer an immediate one was ignored.
    std::thread::sleep(Duration::from_millis(300));
    host.statuses.lock().clear();
    hold_and_speak(&engine, &host);
    host.wait_for(Phase::Done);
    assert_eq!(*host.text.lock(), "See you soon", "it is still typed");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(engine.last_dictation().unwrap().id, older, "and not saved");

    // Rewrite works on saved history: here it would paste an older dictation.
    let refused = engine.restyle_last("email".into()).unwrap_err().to_string();
    assert!(refused.contains("private"), "{refused}");
    assert_eq!(*host.text.lock(), "See you soon");
    assert!(engine.undo_last());
    assert!(host.text.lock().is_empty());
}

#[test]
fn undo_does_nothing_once_the_user_typed_after_it() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine(&host, "see you soon");
    hold_and_speak(&engine, &host);
    host.wait_for(Phase::Done);
    host.text.lock().push_str(" Bye");
    assert!(!engine.undo_last());
    assert!(host.text.lock().ends_with("Bye"));
}

#[test]
fn switching_fields_mid_dictation_copies_instead_of_typing() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine(&host, "this was for the other chat");
    engine.press(Pad::Dictate);
    host.wait_for(Phase::Recording);
    std::thread::sleep(Duration::from_millis(400));
    host.field.lock().token = 2; // the user tapped into another field
    engine.release(Pad::Dictate);
    host.wait_for(Phase::Done);
    assert!(host.text.lock().is_empty(), "nothing typed into the new field");
    assert!(host.clipboard.lock().as_deref().unwrap().contains("other chat"));
}

#[test]
fn password_fields_are_refused_before_recording() {
    let host = FakeHost::new(FieldKind::Password);
    let engine = engine(&host, "secret");
    engine.press(Pad::Dictate);
    std::thread::sleep(Duration::from_millis(100));
    let status = host.statuses.lock().last().cloned().unwrap();
    assert_eq!(status.phase, Phase::Error);
    assert!(status.message.unwrap().contains("password"));
    assert!(!host.mic_open.load(Ordering::SeqCst));
    engine.release(Pad::Dictate);
}

#[test]
fn email_fields_get_a_literal_address() {
    let host = FakeHost::new(FieldKind::Email);
    let engine = engine(&host, "alex at gmail dot com");
    hold_and_speak(&engine, &host);
    host.wait_for(Phase::Done);
    assert_eq!(*host.text.lock(), "alex@gmail.com");
}

#[test]
fn no_microphone_permission_is_reported() {
    let host = FakeHost::new(FieldKind::Text);
    host.mic_allowed.store(false, Ordering::SeqCst);
    let engine = engine(&host, "hello");
    engine.press(Pad::Dictate);
    let error = host.wait_for(Phase::Error);
    assert!(error.message.unwrap().contains("microphone"));
    engine.release(Pad::Dictate);
}

#[test]
fn double_tap_records_hands_free_until_toggled() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine(&host, "hands free works");
    // Off on a new phone (sliding up locks); still there for whoever turns it on.
    let mut view: serde_json::Value = serde_json::from_str(&engine.settings_json().unwrap()).unwrap();
    assert_eq!(view["settings"]["double_tap_lock"], false, "new phones lock by sliding up");
    view["settings"]["double_tap_lock"] = true.into();
    engine.save_settings_json(view["settings"].to_string()).unwrap();
    engine.press(Pad::Dictate);
    engine.release(Pad::Dictate);
    std::thread::sleep(Duration::from_millis(60));
    engine.press(Pad::Dictate);
    engine.release(Pad::Dictate);
    let recording = host.wait_for(Phase::Recording);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(host.last_phase(), Some(Phase::Recording), "still recording after release");
    assert!(host.statuses.lock().iter().any(|s| s.phase == Phase::Recording && s.locked) || recording.locked);
    engine.toggle();
    host.wait_for(Phase::Done);
    assert!(host.text.lock().contains("Hands free works"));
}

#[test]
fn sliding_up_locks_a_held_recording_and_the_lift_does_not_end_it() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine(&host, "locked by sliding");
    engine.press(Pad::Dictate);
    host.wait_for(Phase::Recording);
    std::thread::sleep(Duration::from_millis(400));
    engine.lock();
    std::thread::sleep(Duration::from_millis(100));
    engine.release(Pad::Dictate); // the finger lifting after the slide
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(host.last_phase(), Some(Phase::Recording), "the lift after the lock must not stop it");
    assert!(host.statuses.lock().iter().any(|s| s.phase == Phase::Recording && s.locked));
    engine.stop();
    host.wait_for(Phase::Done);
    assert!(host.text.lock().contains("Locked by sliding"));
}

#[test]
fn phones_start_on_a_phone_model_and_keep_unknown_settings() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine(&host, "");
    let view: serde_json::Value = serde_json::from_str(&engine.settings_json().unwrap()).unwrap();
    assert_eq!(view["settings"]["model"], models::MOBILE_DEFAULT);
    assert_eq!(view["has_api_key"], false);

    let mut settings = view["settings"].clone();
    settings["remove_fillers"] = serde_json::Value::Bool(false);
    settings["model"] = "small".into(); // a desktop model is moved back to a phone one
    engine.save_settings_json(settings.to_string()).unwrap();
    let saved: serde_json::Value = serde_json::from_str(&engine.settings_json().unwrap()).unwrap();
    assert_eq!(saved["settings"]["remove_fillers"], false);
    assert_eq!(saved["settings"]["model"], models::MOBILE_DEFAULT);
}

#[test]
fn api_keys_go_to_the_vault() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine(&host, "");
    let mut view: serde_json::Value = serde_json::from_str(&engine.settings_json().unwrap()).unwrap();
    view["settings"]["ai"]["provider"] = "gemini".into();
    engine.save_settings_json(view["settings"].to_string()).unwrap();
    engine.set_api_key("gemini".into(), "key-123".into()).unwrap();
    let view: serde_json::Value = serde_json::from_str(&engine.settings_json().unwrap()).unwrap();
    assert_eq!(view["has_api_key"], true);
    assert!(engine.set_api_key("not-a-provider".into(), "x".into()).is_err());
}

/// A tiny HTTP server that answers every request with `{"text": …}`.
fn speech_server(text: &'static str) -> String {
    json_server(format!(r#"{{"text":"{text}"}}"#))
}

/// Answers every request with `body`.
fn json_server(body: String) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            // Read the whole upload first; answering early cuts the client off mid-send.
            let (mut seen, mut buf, mut expected) = (Vec::new(), [0u8; 65536], None);
            loop {
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    break;
                }
                seen.extend_from_slice(&buf[..n]);
                let head = String::from_utf8_lossy(&seen).to_string();
                if let Some(split) = head.find("\r\n\r\n") {
                    let length = head[..split]
                        .lines()
                        .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap()))
                        .unwrap_or(0);
                    if seen.len() >= *expected.get_or_insert(split + 4 + length) {
                        break;
                    }
                }
            }
            let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes());
        }
    });
    url
}

/// An engine whose AI is a local server that always replies `reply`.
fn engine_with_ai(host: &Arc<FakeHost>, reply: &str) -> Arc<HamsEngine> {
    let engine = engine(host, "unused");
    let url = json_server(serde_json::json!({ "choices": [{ "message": { "content": reply } }] }).to_string());
    let mut view: serde_json::Value = serde_json::from_str(&engine.settings_json().unwrap()).unwrap();
    view["settings"]["ai"]["provider"] = "ollama".into();
    view["settings"]["ai"]["model"] = "test".into();
    view["settings"]["ai"]["base_url"] = url.into();
    engine.save_settings_json(view["settings"].to_string()).unwrap();
    engine
}

#[test]
fn fix_changes_the_words_in_the_box_and_undo_puts_them_back() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine_with_ai(&host, "Can you send me the address?");
    *host.text.lock() = "can u send me the adress ".into();
    assert!(engine.ai_ready());

    assert!(engine.rewrite_box(BoxAction::Fix).unwrap());
    assert_eq!(*host.text.lock(), "Can you send me the address? ");
    assert!(engine.undo_rewrite());
    assert_eq!(*host.text.lock(), "can u send me the adress ");
    assert!(!engine.undo_rewrite(), "only once");
}

#[test]
fn a_preview_changes_nothing_until_it_is_tapped() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine_with_ai(&host, "Can you send me the address?");
    *host.text.lock() = "Hi Sam. can u send me the adress ".into();
    let sentence = "can u send me the adress ".to_string();

    let new = engine.preview_rewrite(BoxAction::Fix, sentence.clone()).unwrap().unwrap();
    assert_eq!(new, "Can you send me the address? ");
    assert_eq!(*host.text.lock(), "Hi Sam. can u send me the adress ", "only shown");

    engine.apply_rewrite(BoxAction::Fix, sentence, new).unwrap();
    assert_eq!(*host.text.lock(), "Hi Sam. Can you send me the address? ", "only that sentence");
    assert!(engine.undo_rewrite());
    assert_eq!(*host.text.lock(), "Hi Sam. can u send me the adress ");
}

#[test]
fn a_preview_is_not_put_in_once_the_text_has_moved_on() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine_with_ai(&host, "Hello there.");
    *host.text.lock() = "helo ther".into();
    let new = engine.preview_rewrite(BoxAction::Fix, "helo ther".into()).unwrap().unwrap();
    host.text.lock().push_str(" friend");

    assert!(engine.apply_rewrite(BoxAction::Fix, "helo ther".into(), new).is_err());
    assert_eq!(*host.text.lock(), "helo ther friend");
    let refused = engine.preview_rewrite(BoxAction::Fix, "helo ther".into()).unwrap_err().to_string();
    assert!(refused.contains("text changed"), "{refused}");
}

#[test]
fn an_ending_is_only_offered_and_never_in_a_password_box() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine_with_ai(&host, "by tomorrow morning.");
    *host.text.lock() = "I will send the report".into();
    let ending = engine.suggest_ending("I will send the report".into()).unwrap();
    assert_eq!(ending.as_deref(), Some(" by tomorrow morning."));
    assert_eq!(*host.text.lock(), "I will send the report", "only shown");
    // Words that aren't in the box are never sent.
    assert_eq!(engine.suggest_ending("something else entirely".into()).unwrap(), None);

    let host = FakeHost::new(FieldKind::Password);
    let engine = engine_with_ai(&host, "anything");
    *host.text.lock() = "my secret words here".into();
    assert!(engine.suggest_ending("my secret words here".into()).is_err());
}

#[test]
fn a_password_box_gets_no_preview() {
    let host = FakeHost::new(FieldKind::Password);
    let engine = engine_with_ai(&host, "Secret.");
    *host.text.lock() = "my secret words here".into();
    let refused = engine.preview_rewrite(BoxAction::Fix, "my secret words here".into()).unwrap_err().to_string();
    assert!(refused.contains("private"), "{refused}");
    assert!(engine.apply_rewrite(BoxAction::Fix, "my secret words here".into(), "Secret.".into()).is_err());
    assert_eq!(*host.text.lock(), "my secret words here");
}

#[test]
fn undo_after_fix_leaves_text_typed_since_alone() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine_with_ai(&host, "Hello there.");
    *host.text.lock() = "helo ther".into();
    engine.rewrite_box(BoxAction::Fix).unwrap();
    host.text.lock().push_str(" and more");
    assert!(!engine.undo_rewrite());
    assert_eq!(*host.text.lock(), "Hello there. and more");
}

#[test]
fn a_reply_that_changes_a_number_changes_nothing() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine_with_ai(&host, "Please pay 600 rupees by Friday.");
    *host.text.lock() = "pls pay 500 rupees by friday".into();
    let refused = engine.rewrite_box(BoxAction::Polite).unwrap_err().to_string();
    assert!(refused.contains("nothing was changed"), "{refused}");
    assert_eq!(*host.text.lock(), "pls pay 500 rupees by friday");
}

#[test]
fn private_and_password_fields_are_never_sent_to_the_ai() {
    for (kind, private) in [(FieldKind::Password, false), (FieldKind::Text, true)] {
        let host = FakeHost::new(kind);
        host.field.lock().private = private;
        let engine = engine_with_ai(&host, "changed");
        *host.text.lock() = "secret words".into();
        let refused = engine.rewrite_box(BoxAction::Fix).unwrap_err().to_string();
        assert!(refused.contains("private"), "{refused}");
        assert_eq!(*host.text.lock(), "secret words");
    }
}

#[test]
fn fix_says_when_no_ai_is_set_up_or_there_is_nothing_to_fix() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine(&host, "unused");
    assert!(!engine.ai_ready());
    assert!(engine.rewrite_box(BoxAction::Fix).unwrap_err().to_string().contains("Set up AI"));

    let engine = engine_with_ai(&host, "changed");
    assert!(engine.rewrite_box(BoxAction::Fix).unwrap_err().to_string().contains("first"));
    assert!(host.text.lock().is_empty());
}

#[test]
fn mine_needs_a_learned_style_and_forgetting_removes_it() {
    let host = FakeHost::new(FieldKind::Text);
    let (url, _) = cloud_that_keeps_requests("can you send me the address");
    let engine = engine_with_cloud(&host, &url);
    say_yes(&engine);
    *host.text.lock() = "can u send me the adress".into();
    let styles = |engine: &HamsEngine| engine.styles_json().unwrap();

    assert!(!engine.has_style());
    assert!(!styles(&engine).contains("\"mine\""), "not offered until there is a guide");
    let refused = engine.rewrite_box(BoxAction::Mine).unwrap_err().to_string();
    assert!(refused.contains("learned your style"), "{refused}");
    assert_eq!(*host.text.lock(), "can u send me the adress");

    engine.edit_style_guide("Writes short, relaxed messages with no capitals.".into()).unwrap();
    assert!(engine.has_style() && styles(&engine).contains("\"mine\""));
    assert!(engine.rewrite_box(BoxAction::Mine).unwrap());
    assert_eq!(*host.text.lock(), "can you send me the address");
    assert!(engine.undo_rewrite());
    assert_eq!(*host.text.lock(), "can u send me the adress");

    assert!(engine.edit_style_guide("x".repeat(2_000)).is_err(), "a guide has a length limit");
    engine.forget_style().unwrap();
    assert!(!engine.has_style() && !styles(&engine).contains("\"mine\""));
}

#[test]
fn typed_messages_are_kept_only_while_learning_is_on_and_shown_as_progress() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine(&host, "unused");
    let view = |engine: &HamsEngine| -> serde_json::Value { serde_json::from_str(&engine.my_style_json().unwrap()).unwrap() };

    assert!(!engine.add_typed_sample("ok".into(), "chat".into(), 0, vec![]), "too short to say anything");
    assert!(engine.add_typed_sample("see you at the usual place".into(), "chat".into(), 0, vec![]));
    let now = view(&engine);
    assert_eq!(now["learning"], true);
    assert_eq!(now["agreed"], false, "nothing is shown to an AI until they say yes");
    assert_eq!(now["offer"], false);
    assert_eq!(now["readiness"]["samples"], 1);
    assert_eq!(now["readiness"]["ready"], false);
    assert!(now["guide"].is_null());

    let mut settings: serde_json::Value = serde_json::from_str(&engine.settings_json().unwrap()).unwrap();
    settings["settings"]["learn_style"] = false.into();
    engine.save_settings_json(settings["settings"].to_string()).unwrap();
    assert!(!engine.add_typed_sample("another message that is long enough".into(), "chat".into(), 0, vec![]));
    assert_eq!(view(&engine)["readiness"]["samples"], 1);

    // Erasing everything also removes what was learned.
    engine.erase_everything().unwrap();
    assert_eq!(view(&engine)["readiness"]["samples"], 0);
}

#[test]
fn the_word_meters_show_only_for_hams_cloud_and_only_for_this_account() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine(&host, "hi");
    assert!(!engine.uses_cloud(), "speech on the phone has no limit to show");
    // Nothing asked yet: no numbers, and no error either.
    assert_eq!(engine.cloud_usage_json(false).unwrap(), "null");
    engine.set_cloud_speech(true).unwrap();
    assert!(engine.uses_cloud());
    engine.set_cloud_speech(false).unwrap();
    assert!(!engine.uses_cloud());
    // Signed out: nothing to show.
    let signed_out = engine_at(&temp_dir(), &host, "hi");
    assert_eq!(signed_out.cloud_usage_json(true).unwrap(), "null");
}

#[test]
fn the_speech_engine_can_be_a_hosted_server_and_back() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine(&host, "from the phone");
    let state = |engine: &HamsEngine| -> serde_json::Value { serde_json::from_str(&engine.speech_server_json().unwrap()).unwrap() };
    assert_eq!(state(&engine)["enabled"], false);

    // An address on the open internet must be https.
    assert!(engine.set_speech_server("http://stt.example.com".into(), "tok".into()).is_err());
    assert_eq!(state(&engine)["enabled"], false);

    let url = speech_server("from the server");
    engine.set_speech_server(url.clone(), " tok ".into()).unwrap();
    let view = state(&engine);
    assert_eq!((view["enabled"].clone(), view["has_token"].clone()), (true.into(), true.into()));
    assert!(engine.test_speech_server(url, String::new()).unwrap().starts_with("Connected"));
    hold_and_speak(&engine, &host);
    host.wait_for(Phase::Done);
    assert!(host.text.lock().contains("From the server"), "{}", host.text.lock());

    engine.set_speech_server(String::new(), String::new()).unwrap();
    assert_eq!(state(&engine)["enabled"], false);
}

#[test]
fn dictionary_fixes_apply_to_dictation() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine(&host, "we built it with tory");
    engine.dictionary_upsert("tory".into(), Some("Tauri".into())).unwrap();
    hold_and_speak(&engine, &host);
    host.wait_for(Phase::Done);
    assert!(host.text.lock().contains("Tauri"), "{}", host.text.lock());
}

#[test]
fn only_phone_models_are_listed() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine(&host, "");
    let list: Vec<serde_json::Value> = serde_json::from_str(&engine.models_json().unwrap()).unwrap();
    assert!(!list.is_empty());
    assert!(list.iter().all(|m| m["mobile"] == true));
}

#[test]
fn one_language_is_fixed_and_several_are_detected() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine(&host, "");
    let settings = |engine: &HamsEngine| -> serde_json::Value {
        serde_json::from_str::<serde_json::Value>(&engine.settings_json().unwrap()).unwrap()["settings"].clone()
    };

    engine.set_languages(vec!["ml".into()]).unwrap();
    assert_eq!(settings(&engine)["language"], "ml");

    engine.set_languages(vec!["en".into(), "ml".into(), "en".into()]).unwrap();
    let s = settings(&engine);
    assert_eq!(s["language"], "auto");
    assert_eq!(s["languages"], serde_json::json!(["en", "ml"]));
    if !models::statuses(true).iter().any(|m| m.installed) {
        assert_eq!(s["model"], "small-q5_1");
    }

    // A language pinned from the keyboard survives reordering.
    engine.set_language("ml".into()).unwrap();
    engine.set_languages(vec!["ml".into(), "en".into()]).unwrap();
    assert_eq!(settings(&engine)["language"], "ml");

    assert!(engine.set_language("xx".into()).is_err());
    assert!(engine.set_languages(vec!["klingon".into()]).is_err());
    engine.set_language("auto".into()).unwrap();
    assert_eq!(settings(&engine)["language"], "auto");
}

#[test]
fn languages_and_the_recommended_model_are_listed() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine(&host, "");
    let langs: Vec<serde_json::Value> = serde_json::from_str(&engine.languages_json().unwrap()).unwrap();
    assert!(langs.iter().any(|l| l["code"] == "ml" && l["native"] == "മലയാളം"));

    engine.set_languages(vec!["en".into(), "hi".into()]).unwrap();
    let list: Vec<serde_json::Value> = serde_json::from_str(&engine.models_json().unwrap()).unwrap();
    let recommended: Vec<&serde_json::Value> = list.iter().filter(|m| m["recommended"] == true).collect();
    assert_eq!(recommended.len(), 1);
    assert_eq!(recommended[0]["id"], "small-q5_1");
}

#[test]
fn word_diff_is_exported_as_json() {
    let diff: serde_json::Value = serde_json::from_str(&word_diff_json("um see you".into(), "See you.".into())).unwrap();
    assert_eq!(diff["dropped"], 1);
    assert_eq!(diff["heard"][0]["kind"], "drop");
    assert_eq!(change_summary("um see you".into(), "See you.".into()), "1 word removed");
}

/// Real speech through the real engine, as on a phone. Needs a WAV:
///   say -o /tmp/hams.wav --data-format=LEI16@22050 "Hello from Hams. This is a dictation test."
///   HAMS_TEST_WAV=/tmp/hams.wav cargo test -p hams-mobile --release real_speech_mobile -- --ignored --nocapture
/// Downloads the phone model (57 MB) into the system temp folder the first time.
#[test]
#[ignore]
#[cfg(feature = "local-stt")]
fn real_speech_mobile() {
    let wav = std::env::var("HAMS_TEST_WAV").expect("set HAMS_TEST_WAV");
    let (samples, rate) = read_wav(&wav);
    let data_dir = std::env::temp_dir().join("hams-mobile-real-speech");
    hams_core::paths::init(&data_dir);
    sign_in(&data_dir.to_string_lossy());
    let host = FakeHost::new(FieldKind::Text);
    host.mic_allowed.store(true, Ordering::SeqCst);
    let engine = Arc::new(
        HamsEngine::build(
            &data_dir.to_string_lossy(),
            host.clone(),
            Arc::new(FakeVault::default()),
            transcriber(),
            device(),
        )
        .unwrap(),
    );
    struct Progress;
    impl DownloadListener for Progress {
        fn on_progress(&self, _: f32) {}
    }
    engine.download_model(models::MOBILE_DEFAULT.into(), Arc::new(Progress)).unwrap();
    engine.press(Pad::Dictate);
    host.wait_for(Phase::Recording);
    for chunk in samples.chunks(rate as usize / 10) {
        engine.push_audio_i16(chunk.to_vec(), rate);
    }
    std::thread::sleep(Duration::from_millis(300));
    engine.release(Pad::Dictate);
    let deadline = Instant::now() + Duration::from_secs(60);
    while !matches!(host.last_phase(), Some(Phase::Done | Phase::Error)) {
        assert!(Instant::now() < deadline, "timed out");
        std::thread::sleep(Duration::from_millis(50));
    }
    let text = host.text.lock().clone();
    println!("Inserted: {text:?}  statuses: {:?}", host.statuses.lock().last());
    assert!(text.to_lowercase().contains("dictation test"), "{text}");
}

#[cfg(feature = "local-stt")]
fn read_wav(path: &str) -> (Vec<i16>, u32) {
    let bytes = std::fs::read(path).unwrap();
    let rate = u32::from_le_bytes(bytes[24..28].try_into().unwrap());
    let mut pos = 12;
    while pos + 8 < bytes.len() {
        let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        if &bytes[pos..pos + 4] == b"data" {
            let data = &bytes[pos + 8..(pos + 8 + size).min(bytes.len())];
            return (data.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect(), rate);
        }
        pos += 8 + size;
    }
    panic!("no data chunk in {path}");
}

#[test]
fn hams_cloud_and_a_typed_server_need_no_download() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine(&host, "");
    let server = |engine: &HamsEngine| -> serde_json::Value { serde_json::from_str(&engine.speech_server_json().unwrap()).unwrap() };
    // On the phone, it is the download that counts.
    assert_eq!(engine.speech_ready(), engine.model_ready());

    engine.set_cloud_speech(true).unwrap();
    assert!(engine.speech_ready());
    assert_eq!(server(&engine)["cloud"], true);
    assert_eq!(server(&engine)["enabled"], false);

    engine.set_speech_server("https://stt.example.com".into(), "a-token".into()).unwrap();
    assert!(engine.speech_ready());
    assert_eq!(server(&engine)["cloud"], false);

    // Saving other settings must not lose the choice.
    engine.set_cloud_speech(true).unwrap();
    engine.set_languages(vec!["en".into()]).unwrap();
    assert_eq!(server(&engine)["cloud"], true);

    engine.set_cloud_speech(false).unwrap();
    assert_eq!(engine.speech_ready(), engine.model_ready());
}


// ---- "Type while I speak": sentences typed into the field, then corrected in place ---------

fn streaming_field(kind: FieldKind, before: &str) -> (Arc<FakeHost>, PhoneField, AppTarget) {
    let host = FakeHost::new(kind);
    *host.text.lock() = before.to_string();
    let field = PhoneField {
        host: host.clone(),
        last: Arc::new(Mutex::new(None)),
        written: Arc::new(Written::default()),
        streamed: Mutex::new(None),
        retracted: std::sync::atomic::AtomicU64::new(0),
    };
    let target = PhoneField::target(&host.field()).unwrap();
    (host, field, target)
}

#[test]
fn sentences_are_typed_as_they_are_heard_and_corrected_in_place_at_the_end() {
    let (host, field, target) = streaming_field(FieldKind::Text, "Hi Anna.");
    assert!(field.stream_piece(1, Some(&target), "Send the report."));
    assert_eq!(*host.text.lock(), "Hi Anna. Send the report.");
    assert!(field.stream_piece(1, Some(&target), "call Ben at noon"));
    // A new sentence starts with a capital, as it would in a text written all at once.
    assert_eq!(*host.text.lock(), "Hi Anna. Send the report. Call Ben at noon");
    // The finished text only gains a full stop: just that is typed.
    let how = field.deliver("Send the report. Call Ben at noon.", Some(&target), DeliveryMode::Paste).unwrap();
    assert_eq!(how, Delivered::Pasted);
    assert_eq!(*host.text.lock(), "Hi Anna. Send the report. Call Ben at noon.");
    assert!(host.clipboard.lock().is_none());
    // Undo still removes the whole dictation.
    assert_eq!(field.last.lock().as_ref().map(|l| l.text.clone()), Some(" Send the report. Call Ben at noon.".to_string()));
}

#[test]
fn the_first_sentence_is_joined_to_the_field_like_a_text_written_all_at_once() {
    let (host, field, target) = streaming_field(FieldKind::Text, "");
    assert!(field.stream_piece(1, Some(&target), "hello there."));
    assert_eq!(*host.text.lock(), "Hello there.");
    field.deliver("Hello there. Thanks.", Some(&target), DeliveryMode::Paste).unwrap();
    assert_eq!(*host.text.lock(), "Hello there. Thanks.");
}

#[test]
fn a_polished_rewrite_replaces_what_was_typed() {
    let (host, field, target) = streaming_field(FieldKind::ShortText, "");
    assert!(field.stream_piece(1, Some(&target), "uh send me the thing tomorrow"));
    field.deliver("Please send it tomorrow.", Some(&target), DeliveryMode::Paste).unwrap();
    assert_eq!(*host.text.lock(), "Please send it tomorrow.");
}

#[test]
fn if_the_user_moved_on_the_typed_text_is_left_and_the_finished_text_is_copied() {
    let (host, field, target) = streaming_field(FieldKind::Text, "");
    assert!(field.stream_piece(1, Some(&target), "Meet me at six."));
    // They typed something themselves: the cursor is no longer right after what was streamed.
    host.text.lock().push_str(" ok");
    assert!(!field.stream_piece(1, Some(&target), "Bring the keys."), "no more typing once the cursor moved");
    let how = field.deliver("Meet me at six. Bring the keys.", Some(&target), DeliveryMode::Paste).unwrap();
    assert_eq!(how, Delivered::Copied);
    assert_eq!(*host.text.lock(), "Meet me at six. ok", "their text is untouched");
    assert_eq!(host.clipboard.lock().as_deref(), Some("Meet me at six. Bring the keys."));
}

#[test]
fn retracting_removes_what_was_typed_and_only_that() {
    let (host, field, target) = streaming_field(FieldKind::Text, "Note: ");
    assert!(field.stream_piece(3, Some(&target), "Buy milk."));
    field.stream_retract(3, Some(&target));
    assert_eq!(*host.text.lock(), "Note: ");
    // Nothing typed: nothing removed.
    field.stream_retract(3, Some(&target));
    assert_eq!(*host.text.lock(), "Note: ");
}

#[test]
fn retracting_leaves_the_text_alone_when_the_user_has_edited_it() {
    let (host, field, target) = streaming_field(FieldKind::Text, "");
    assert!(field.stream_piece(1, Some(&target), "Buy milk."));
    host.text.lock().push('!');
    field.stream_retract(1, Some(&target));
    assert_eq!(*host.text.lock(), "Buy milk.!");
}

#[test]
fn a_cancelled_dictation_types_no_more() {
    let (host, field, target) = streaming_field(FieldKind::Text, "");
    field.stream_retract(5, Some(&target));
    assert!(!field.stream_piece(5, Some(&target), "late sentence"), "the piece that was still being heard");
    assert!(field.stream_piece(6, Some(&target), "the next dictation"));
    assert_eq!(*host.text.lock(), "The next dictation");
}

#[test]
fn nothing_is_streamed_into_fields_that_are_not_plain_text() {
    for kind in [FieldKind::Password, FieldKind::Email, FieldKind::Url, FieldKind::Number, FieldKind::Phone] {
        let (host, field, target) = streaming_field(kind, "");
        assert!(!field.stream_piece(1, Some(&target), "hello"), "{kind:?}");
        assert!(host.text.lock().is_empty());
    }
    // A private field (a private browser tab) is typed into once, at the end.
    let (host, field, mut target) = streaming_field(FieldKind::Text, "");
    target.private = true;
    assert!(!field.stream_piece(1, Some(&target), "hello"));
    assert!(host.text.lock().is_empty());
}

#[test]
fn a_field_that_changed_is_not_streamed_into() {
    let (host, field, target) = streaming_field(FieldKind::Text, "");
    host.field.lock().token = 2;
    assert!(!field.stream_piece(1, Some(&target), "hello"));
    assert!(host.text.lock().is_empty());
}

/// A stand-in for Hams cloud that keeps every request it gets.
fn cloud_that_keeps_requests(reply: &str) -> (String, Arc<Mutex<Vec<String>>>) {
    let body = serde_json::json!({ "choices": [{ "message": { "content": reply } }] }).to_string();
    server_that_says("200 OK", body)
}

/// Hams cloud refusing, in its own words.
fn cloud_that_refuses(status: &'static str, why: &str) -> (String, Arc<Mutex<Vec<String>>>) {
    server_that_says(status, serde_json::json!({ "error": { "message": why } }).to_string())
}

fn server_that_says(status: &'static str, body: String) -> (String, Arc<Mutex<Vec<String>>>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&seen);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut request = Vec::new();
            let mut buf = [0u8; 4096];
            while let Ok(n) = stream.read(&mut buf) {
                request.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&request).to_string();
                let whole = text.find("\r\n\r\n").is_some_and(|head| {
                    let length = text[..head].lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok()));
                    request.len() >= head + 4 + length.unwrap_or(0)
                });
                if n == 0 || whole {
                    break;
                }
            }
            kept.lock().push(String::from_utf8_lossy(&request).to_string());
            let _ = stream.write_all(format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes());
        }
    });
    (url, seen)
}

/// A signed-in engine whose Hams cloud is the stand-in, with no AI of the person's own.
fn engine_with_cloud(host: &Arc<FakeHost>, url: &str) -> Arc<HamsEngine> {
    let dir = temp_dir();
    sign_in(&dir);
    let vault = Arc::new(FakeVault::default());
    vault.set("hams-session".into(), "session-token".into());
    let details = DeviceDetails { test_cloud: Some(url.into()), ..device() };
    let engine = Arc::new(HamsEngine::build(&dir, host.clone(), vault, Arc::new(FakeWhisper("hello there")), details).unwrap());
    *host.engine.lock() = Some(Arc::downgrade(&engine));
    engine
}

fn change_settings(engine: &HamsEngine, change: impl FnOnce(&mut serde_json::Value)) {
    let mut view: serde_json::Value = serde_json::from_str(&engine.settings_json().unwrap()).unwrap();
    change(&mut view["settings"]);
    engine.save_settings_json(view["settings"].to_string()).unwrap();
}

#[test]
fn with_no_ai_of_their_own_nothing_goes_to_hams_cloud_before_a_yes() {
    let host = FakeHost::new(FieldKind::Text);
    let (url, seen) = cloud_that_keeps_requests("Can you send me the address?");
    let engine = engine_with_cloud(&host, &url);
    *host.text.lock() = "can u send me the adress".into();

    assert!(!engine.ai_ready());
    let style: serde_json::Value = serde_json::from_str(&engine.my_style_json().unwrap()).unwrap();
    assert_eq!(style["own_backup"], false, "they set up no AI of their own");
    assert_eq!(style["needs_yes"], true);
    assert!(engine.rewrite_box(BoxAction::Fix).unwrap_err().to_string().contains("Set up AI"));
    assert!(seen.lock().is_empty());
}

#[test]
fn after_a_yes_the_buttons_use_hams_cloud_and_dictations_still_stay() {
    let host = FakeHost::new(FieldKind::Text);
    let (url, seen) = cloud_that_keeps_requests("Can you send me the address?");
    let engine = engine_with_cloud(&host, &url);
    engine.use_hams_for_style().unwrap();
    change_settings(&engine, |s| s["style_study"] = true.into());

    hold_and_speak(&engine, &host);
    host.wait_for(Phase::Done);
    assert!(seen.lock().is_empty(), "with AI off a dictation is never sent");

    *host.text.lock() = "can u send me the adress".into();
    assert!(engine.ai_ready());
    assert!(engine.rewrite_box(BoxAction::Fix).unwrap());
    let request = seen.lock().join("").to_ascii_lowercase();
    assert!(request.starts_with("post /v1/chat/completions "), "{request}");
    assert!(request.contains("authorization: bearer session-token"));

    engine.forget_style().unwrap();
    assert!(!engine.ai_ready(), "forgetting the style takes the yes back");
}

#[test]
fn hams_cloud_picked_as_the_ai_is_sent_the_sign_in() {
    let host = FakeHost::new(FieldKind::Text);
    let (url, seen) = cloud_that_keeps_requests("Hello there.");
    let engine = engine_with_cloud(&host, &url);
    change_settings(&engine, |s| s["ai"]["provider"] = "hams".into());
    *host.text.lock() = "helo ther".into();

    assert!(engine.rewrite_box(BoxAction::Fix).unwrap());
    assert!(seen.lock()[0].to_ascii_lowercase().contains("authorization: bearer session-token"));
}

#[test]
fn a_chosen_ai_with_no_key_does_not_stop_my_style() {
    let host = FakeHost::new(FieldKind::Text);
    let (url, seen) = cloud_that_keeps_requests("Can you send me the address?");
    let engine = engine_with_cloud(&host, &url);
    change_settings(&engine, |s| s["ai"]["provider"] = "gemini".into());
    let style: serde_json::Value = serde_json::from_str(&engine.my_style_json().unwrap()).unwrap();
    assert_eq!(style["own_backup"], false, "Gemini was picked but no key was given");

    engine.use_hams_for_style().unwrap();
    change_settings(&engine, |s| s["style_study"] = true.into());
    *host.text.lock() = "can u send me the adress".into();
    assert!(engine.rewrite_box(BoxAction::Fix).unwrap());
    assert!(!seen.lock().is_empty(), "written by Hams cloud instead");
}

#[test]
fn a_yes_that_no_longer_counts_is_asked_for_again() {
    let host = FakeHost::new(FieldKind::Text);
    let (url, _) = cloud_that_keeps_requests("Can you send me the address?");
    let engine = engine_with_cloud(&host, &url);
    engine.use_hams_for_style().unwrap();
    let style: serde_json::Value = serde_json::from_str(&engine.my_style_json().unwrap()).unwrap();
    assert!(!engine.ai_ready(), "they haven't agreed to being studied");
    assert_eq!(style["needs_yes"], true, "so the yes button shows, not a dead end");
}

#[test]
fn mine_takes_a_few_of_their_messages_along_only_after_a_yes() {
    let host = FakeHost::new(FieldKind::Text);
    let (url, seen) = cloud_that_keeps_requests("can u send me the address");
    let engine = engine_with_cloud(&host, &url);
    engine.store.add_style_sample("typed", "chat", "bro i reach by 6, call me at 9876543210").unwrap();
    engine.use_hams_for_style().unwrap();
    change_settings(&engine, |s| {
        s["style_study"] = true.into();
        s["style_overrides"]["mine"] = serde_json::json!({ "prompt": "Short and casual.", "polish": null });
    });
    let mine = |engine: &HamsEngine| {
        seen.lock().clear();
        *host.text.lock() = "can you send me the adress".into();
        assert!(engine.rewrite_box(BoxAction::Mine).unwrap());
        seen.lock().join("")
    };

    let request = mine(&engine);
    assert!(request.contains("Short and casual."));
    assert!(!request.contains("bro i reach"), "no examples without their yes");

    change_settings(&engine, |s| s["style_examples"] = true.into());
    let request = mine(&engine);
    assert!(request.contains("<example>bro i reach by 6, call me at [number]</example>"), "{request}");
    assert!(!request.contains("9876543210"));

    // Fix is not their style, and what is saved as the guide stays as it was.
    seen.lock().clear();
    *host.text.lock() = "can you send me the adress".into();
    assert!(engine.rewrite_box(BoxAction::Fix).unwrap());
    assert!(!seen.lock().join("").contains("bro i reach"));
    let view: serde_json::Value = serde_json::from_str(&engine.my_style_json().unwrap()).unwrap();
    assert_eq!(view["guide"], "Short and casual.");

    engine.forget_style().unwrap();
    let settings: serde_json::Value = serde_json::from_str(&engine.settings_json().unwrap()).unwrap();
    assert_eq!(settings["settings"]["style_examples"], false, "forgetting takes the yes back");
}

/// An engine with a style, and an AI of the person's own (Ollama needs no key) that is a
/// second stand-in.
fn engine_with_both(host: &Arc<FakeHost>, cloud: &str, own: &str) -> Arc<HamsEngine> {
    let engine = engine_with_cloud(host, cloud);
    change_settings(&engine, |s| {
        s["ai"]["provider"] = "ollama".into();
        s["ai"]["model"] = "mine-own".into();
        s["ai"]["base_url"] = own.into();
    });
    engine.edit_style_guide("Short and casual.".into()).unwrap();
    engine
}

fn say_yes(engine: &HamsEngine) {
    engine.use_hams_for_style().unwrap();
    change_settings(engine, |s| s["style_study"] = true.into());
}

#[test]
fn mine_is_written_by_hams_cloud_even_with_an_ai_of_their_own() {
    let host = FakeHost::new(FieldKind::Text);
    let (cloud, to_cloud) = cloud_that_keeps_requests("can you send me the address");
    let (own, to_own) = cloud_that_keeps_requests("can you send me the address");
    let engine = engine_with_both(&host, &cloud, &own);
    *host.text.lock() = "can you send me the adress".into();

    let style: serde_json::Value = serde_json::from_str(&engine.my_style_json().unwrap()).unwrap();
    assert_eq!(style["own_backup"], true);
    assert_eq!(style["needs_yes"], true);
    assert!(!engine.can_write_mine());
    let error = engine.rewrite_box(BoxAction::Mine).unwrap_err().to_string();
    assert!(error.contains("Say yes"), "{error}");
    assert!(to_cloud.lock().is_empty() && to_own.lock().is_empty(), "nothing is sent before the yes");

    say_yes(&engine);
    assert!(engine.can_write_mine());
    assert!(engine.rewrite_box(BoxAction::Mine).unwrap());
    assert_eq!(to_cloud.lock().len(), 1);
    assert!(to_own.lock().is_empty());

    // Fix is not My style: it stays with the AI they chose.
    *host.text.lock() = "can you send me the adress".into();
    assert!(engine.rewrite_box(BoxAction::Fix).unwrap());
    assert_eq!(to_cloud.lock().len(), 1);
    assert_eq!(to_own.lock().len(), 1);
}

#[test]
fn their_own_ai_writes_mine_only_once_hams_cloud_is_used_up() {
    for (status, why) in [
        ("429 Too Many Requests", "You've used today's Hams cloud polishes. They come back at midnight UTC."),
        ("503 Service Unavailable", "Today's free Hams cloud polishes are used up."),
    ] {
        let host = FakeHost::new(FieldKind::Text);
        let (cloud, to_cloud) = cloud_that_refuses(status, why);
        let (own, to_own) = cloud_that_keeps_requests("can you send me the address");
        let engine = engine_with_both(&host, &cloud, &own);
        say_yes(&engine);
        *host.text.lock() = "can you send me the adress".into();
        assert!(engine.rewrite_box(BoxAction::Mine).unwrap(), "{why}");
        assert_eq!((to_cloud.lock().len(), to_own.lock().len()), (1, 1), "{why}");
        assert!(to_own.lock()[0].contains("Short and casual."), "their style goes with it");
    }

    // Any other trouble is not a limit: the words are not sent somewhere else for it.
    let host = FakeHost::new(FieldKind::Text);
    let (cloud, _) = cloud_that_refuses("503 Service Unavailable", "Hams cloud polish isn't available right now.");
    let (own, to_own) = cloud_that_keeps_requests("can you send me the address");
    let engine = engine_with_both(&host, &cloud, &own);
    say_yes(&engine);
    *host.text.lock() = "can you send me the adress".into();
    let error = engine.rewrite_box(BoxAction::Mine).unwrap_err().to_string();
    assert!(error.contains("isn't available"), "{error}");
    assert!(to_own.lock().is_empty());
}

#[test]
fn what_hams_wrote_is_not_learned_as_their_typing() {
    let host = FakeHost::new(FieldKind::Text);
    let (cloud, to_cloud) = cloud_that_keeps_requests("can you send me the address");
    let engine = engine_with_cloud(&host, &cloud);
    say_yes(&engine);
    engine.edit_style_guide("Short and casual.".into()).unwrap();
    let view = || -> serde_json::Value { serde_json::from_str(&engine.my_style_json().unwrap()).unwrap() };
    let box_token = host.field.lock().token;
    let send = |text: &str| engine.add_typed_sample(text.into(), "chat".into(), box_token, vec![]);

    // A rewrite sent as it is counts as kept, and isn't learned.
    *host.text.lock() = "can you send me the adress".into();
    assert!(engine.rewrite_box(BoxAction::Mine).unwrap());
    assert!(!send("can you send me the address"));
    assert_eq!((view()["rewrites"].as_u64(), view()["kept"].as_u64()), (Some(1), Some(1)));
    assert_eq!(view()["readiness"]["samples"], 0);

    // One taken back counts against it, and their own words are learned again.
    *host.text.lock() = "can you send me the adress".into();
    assert!(engine.rewrite_box(BoxAction::Mine).unwrap());
    assert!(engine.undo_rewrite());
    assert_eq!((view()["rewrites"].as_u64(), view()["kept"].as_u64()), (Some(2), Some(1)));
    assert!(send("can you send me the adress"));

    // Fix is AI writing too: not learned, and not part of the score.
    *host.text.lock() = "can u send the adress".into();
    assert!(engine.rewrite_box(BoxAction::Fix).unwrap());
    assert!(!send("can you send me the address"));
    assert_eq!(view()["rewrites"], 2);

    let asked = to_cloud.lock().len();
    assert!(!engine.study_if_due(), "they haven't turned it on");
    assert_eq!(to_cloud.lock().len(), asked);
}

#[test]
fn a_meeting_cannot_be_lost_to_the_keyboard() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine_with_ai(&host, "unused");
    engine.start_note(true, false);
    let started = host.wait_for(Phase::Recording);
    assert_eq!((started.kind, started.meeting), (DictationKind::Note, true));

    // The keyboard's ways of ending a dictation leave the meeting recording.
    engine.cancel();
    engine.stop();
    engine.toggle();
    engine.press(Pad::Dictate);
    engine.release(Pad::Dictate);
    let refused = host.wait_for(Phase::Error);
    assert_eq!(refused.kind, DictationKind::Dictate);
    assert!(refused.message.unwrap().contains("meeting"));
    std::thread::sleep(Duration::from_millis(100));
    assert!(host.mic_open.load(Ordering::SeqCst), "still recording");

    engine.finish_note();
    let done = host.wait_for(Phase::Done);
    assert_eq!(done.kind, DictationKind::Note);
    let notes: serde_json::Value = serde_json::from_str(&engine.notes_json(String::new()).unwrap()).unwrap();
    assert_eq!(notes.as_array().unwrap().len(), 1);
    assert_eq!(notes[0]["kind"], "meeting");
    assert_eq!(*host.text.lock(), "", "nothing was typed anywhere");
}

#[test]
fn a_discarded_meeting_keeps_nothing_and_dictation_works_again() {
    let host = FakeHost::new(FieldKind::Text);
    let engine = engine_with_ai(&host, "unused");
    engine.start_note(true, false);
    host.wait_for(Phase::Recording);
    engine.discard_note();
    let ended = host.wait_for(Phase::Idle);
    assert_eq!(ended.kind, DictationKind::Note);
    std::thread::sleep(Duration::from_millis(100));
    let notes: serde_json::Value = serde_json::from_str(&engine.notes_json(String::new()).unwrap()).unwrap();
    assert!(notes.as_array().unwrap().is_empty());
    host.statuses.lock().clear();
    engine.press(Pad::Dictate);
    assert_eq!(host.wait_for(Phase::Recording).kind, DictationKind::Dictate);
}
