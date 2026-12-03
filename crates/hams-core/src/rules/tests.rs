use std::collections::VecDeque;
use std::sync::Arc;

use parking_lot::{Mutex, RwLock};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::*;
use crate::text;

/// Signed with a throwaway key (`tauri signer sign`). `newer` adds an emoji with a
/// made-up name, so no real addition to the rules can break these tests.
const TEST_KEY: &str = include_str!("fixtures/test.pub");
const NEWER: &str = include_str!("fixtures/newer.json");
const NEWER_SIG: &str = include_str!("fixtures/newer.json.sig");
const OLDER: &str = include_str!("fixtures/older.json");
const OLDER_SIG: &str = include_str!("fixtures/older.json.sig");

fn signed(body: &str, signature: &str) -> Signed {
    Signed { body: body.into(), signature: signature.into() }
}

fn own_slot() -> RwLock<Arc<Compiled>> {
    RwLock::new(Arc::new(builtin()))
}

fn target(slot: &RwLock<Arc<Compiled>>) -> Target<'_> {
    Target { slot, public_key: TEST_KEY }
}

fn write(slot: &RwLock<Arc<Compiled>>, said: &str) -> String {
    let options = text::Options { voice_commands: true, remove_fillers: true };
    text::clean_with(said, &options, &slot.read())
}

fn edited(change: impl FnOnce(&mut serde_json::Value)) -> Result<Compiled, String> {
    let mut json: serde_json::Value = serde_json::from_str(BUILTIN).unwrap();
    change(&mut json);
    Rules::parse(&json.to_string())?.compile()
}

#[test]
fn the_file_in_the_repository_is_valid() {
    let compiled = Rules::parse(BUILTIN).and_then(Rules::compile).unwrap();
    assert!(compiled.version >= 2026120100);
    assert!(!compiled.emoji_names.is_empty());
    assert!(!compiled.emoji_names.contains_key("hamsfixture"), "the test fixtures use that name");
}

#[test]
fn the_public_key_is_the_updaters() {
    let conf = include_str!("../../../../src-tauri/tauri.conf.json");
    assert!(conf.contains(PUBLIC_KEY), "rules.rs and tauri.conf.json must hold the same key");
}

#[test]
fn a_bad_file_is_refused() {
    assert!(Rules::parse("{").is_err());
    assert!(Rules::parse(&" ".repeat(MAX_BYTES + 1)).unwrap_err().contains("large"));
    assert!(edited(|j| j["schema"] = 2.into()).is_err());
    assert!(edited(|j| j["ai"]["polish"] = "".into()).is_err());
    assert!(edited(|j| j["styles"]["prompts"]["email"] = "x".repeat(MAX_PROMPT_CHARS + 1).into()).is_err());
    assert!(edited(|j| j["text"]["fillers"] = serde_json::json!([""])).is_err());
    assert!(edited(|j| j["text"]["new_line"] = serde_json::json!(["x".repeat(MAX_PHRASE_CHARS + 1)])).is_err());
    assert!(edited(|j| j["styles"]["apps"]["code"] = serde_json::json!(vec!["a"; MAX_ENTRIES + 1])).is_err());
    let twice = edited(|j| j["text"]["emoji"] = serde_json::json!([{ "emoji": "🔥", "names": ["fire", "Fire"] }]));
    assert!(twice.err().unwrap().contains("twice"));
}

#[test]
fn an_empty_list_turns_a_command_off_without_matching_everything() {
    let slot = RwLock::new(Arc::new(
        edited(|j| {
            for key in ["fillers", "new_line", "new_paragraph", "scratch_that", "emoji"] {
                j["text"][key] = serde_json::json!([]);
            }
        })
        .unwrap(),
    ));
    assert_eq!(write(&slot, "um new line scratch that fire emoji"), "Um new line scratch that fire emoji");
}

#[test]
fn a_phrase_is_text_never_a_pattern() {
    let slot = RwLock::new(Arc::new(edited(|j| j["text"]["new_line"] = serde_json::json!(["a.c"])).unwrap()));
    assert_eq!(write(&slot, "One abc two"), "One abc two");
    assert_eq!(write(&slot, "One a.c two"), "One\nTwo");
}

#[test]
fn a_signed_newer_file_takes_over() {
    let slot = own_slot();
    assert_eq!(write(&slot, "hamsfixture emoji"), "Hamsfixture emoji");
    let compiled = open(&signed(NEWER, NEWER_SIG), TEST_KEY).unwrap();
    assert!(target(&slot).install(compiled));
    assert_eq!(write(&slot, "hamsfixture emoji"), "🛸");
    assert_eq!(write(&slot, "fire emoji"), "🔥");
}

#[test]
fn an_older_file_is_ignored() {
    let slot = own_slot();
    assert!(!target(&slot).install(open(&signed(OLDER, OLDER_SIG), TEST_KEY).unwrap()));
    assert_eq!(write(&slot, "hamsfixture emoji"), "Hamsfixture emoji");
}

#[test]
fn a_file_that_is_not_signed_by_us_is_ignored() {
    let tampered = NEWER.replace('🛸', "💩");
    assert!(open(&signed(&tampered, NEWER_SIG), TEST_KEY).err().unwrap().contains("signature"));
    assert!(open(&signed(NEWER, "not a signature"), TEST_KEY).is_err());
    assert!(open(&signed(NEWER, OLDER_SIG), TEST_KEY).is_err());
    // Signed, but not by the key the apps trust.
    assert!(open(&signed(NEWER, NEWER_SIG), PUBLIC_KEY).is_err());
}

#[test]
fn saved_rules_come_back_after_a_restart_and_are_checked_again() {
    let store = Store::open_in_memory().unwrap();
    store.set_json(CACHE_KEY, &signed(NEWER, NEWER_SIG)).unwrap();
    let slot = own_slot();
    target(&slot).load_cached(&store);
    assert_eq!(write(&slot, "hamsfixture emoji"), "🛸");

    store.set_json(CACHE_KEY, &signed(&NEWER.replace('🛸', "💩"), NEWER_SIG)).unwrap();
    let slot = own_slot();
    target(&slot).load_cached(&store);
    assert_eq!(write(&slot, "hamsfixture emoji"), "Hamsfixture emoji");
}

struct Answer {
    status: u16,
    signature: Option<&'static str>,
    body: String,
}

/// A server that gives the queued answers and records what it was asked.
async fn server(answers: Vec<Answer>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let requests = seen.clone();
    tokio::spawn(async move {
        let mut answers = VecDeque::from(answers);
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut data = Vec::new();
            let mut buffer = [0u8; 4096];
            while !data.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buffer).await {
                    Ok(n) if n > 0 => data.extend_from_slice(&buffer[..n]),
                    _ => break,
                }
            }
            requests.lock().push(String::from_utf8_lossy(&data).into_owned());
            let Some(answer) = answers.pop_front() else { return };
            let signature = answer.signature.map(|s| format!("{SIGNATURE_HEADER}: {}\r\n", s.trim())).unwrap_or_default();
            let reply = format!(
                "HTTP/1.1 {} X\r\n{signature}content-length: {}\r\nconnection: close\r\n\r\n{}",
                answer.status,
                answer.body.len(),
                answer.body
            );
            let _ = stream.write_all(reply.as_bytes()).await;
        }
    });
    (url, seen)
}

fn ok(body: &str, signature: Option<&'static str>) -> Answer {
    Answer { status: 200, signature, body: body.into() }
}

#[tokio::test]
async fn newer_rules_are_downloaded_kept_and_not_asked_for_twice() {
    let (url, seen) = server(vec![ok(NEWER, Some(NEWER_SIG)), Answer { status: 304, signature: None, body: String::new() }]).await;
    let store = Store::open_in_memory().unwrap();
    let slot = own_slot();

    assert_eq!(target(&slot).refresh(&url, Some(&store)).await, Ok(true));
    assert_eq!(write(&slot, "hamsfixture emoji"), "🛸");
    assert_eq!(store.get_json::<Signed>(CACHE_KEY).unwrap().unwrap().body, NEWER);

    assert_eq!(target(&slot).refresh(&url, Some(&store)).await, Ok(false));
    let requests = seen.lock();
    assert!(requests[0].starts_with("GET /v1/rules?schema=1 "));
    assert!(requests[1].to_lowercase().contains("if-none-match: \"1-2099010101\""));
    let asked = requests[0].to_lowercase();
    assert!(!asked.contains("authorization") && !asked.contains("cookie"), "nothing about the user is sent");
}

#[tokio::test]
async fn a_bad_answer_changes_nothing() {
    let big = "x".repeat(MAX_BYTES + 1);
    let (url, _) = server(vec![
        Answer { status: 500, signature: None, body: String::new() },
        ok(NEWER, None),
        ok(NEWER, Some(OLDER_SIG)),
        ok(&big, Some(NEWER_SIG)),
        Answer { status: 404, signature: None, body: String::new() },
    ])
    .await;
    let store = Store::open_in_memory().unwrap();
    let slot = own_slot();
    for _ in 0..4 {
        assert!(target(&slot).refresh(&url, Some(&store)).await.is_err());
    }
    assert_eq!(target(&slot).refresh(&url, Some(&store)).await, Ok(false));
    assert_eq!(write(&slot, "hamsfixture emoji"), "Hamsfixture emoji");
    assert!(store.get_json::<Signed>(CACHE_KEY).unwrap().is_none());
}

/// End to end with a running account server and a file published by
/// `scripts/publish-rules.sh --local`: the real key, the real route.
/// `HAMS_RULES_URL=http://127.0.0.1:8788 HAMS_RULES_SAY="fire emoji" cargo test -p hams-core published_rules -- --ignored --nocapture`
#[tokio::test]
#[ignore = "needs a running account server"]
async fn published_rules_are_accepted() {
    let url = std::env::var("HAMS_RULES_URL").expect("HAMS_RULES_URL");
    let slot = own_slot();
    let before = slot.read().version;
    let changed = Target { slot: &slot, public_key: PUBLIC_KEY }.refresh(&url, None).await.unwrap();
    println!("built-in {before}, now {}", slot.read().version);
    assert!(changed, "the server has nothing newer than the built-in rules");
    if let Ok(said) = std::env::var("HAMS_RULES_SAY") {
        println!("{said:?} -> {:?}", write(&slot, &said));
    }
}

/// Whether `signature` (a `.sig` file from `tauri signer sign`) is over `bytes`,
/// made with the key whose public half is `public_key`.
fn made_by(bytes: &[u8], signature: &str, public_key: &str) -> bool {
    let text = |b64: &str| STANDARD.decode(b64.trim()).ok().and_then(|bytes| String::from_utf8(bytes).ok());
    let (Some(signature), Some(public_key)) = (text(signature), text(public_key)) else { return false };
    let (Ok(signature), Ok(public_key)) = (Signature::decode(&signature), PublicKey::decode(&public_key)) else { return false };
    public_key.verify(bytes, &signature, true).is_ok()
}

#[test]
fn a_signature_counts_only_for_its_file_and_its_key() {
    assert!(made_by(NEWER.as_bytes(), NEWER_SIG, TEST_KEY));
    assert!(!made_by(OLDER.as_bytes(), NEWER_SIG, TEST_KEY));
    assert!(!made_by(NEWER.as_bytes(), NEWER_SIG, PUBLIC_KEY));
}

/// `scripts/sign-update.sh`: what was just signed must be good for the key the apps trust.
#[test]
#[ignore = "run by scripts/sign-update.sh"]
fn a_signed_file_checks_out() {
    let file = std::env::var("HAMS_VERIFY_FILE").expect("HAMS_VERIFY_FILE");
    let signature = std::fs::read_to_string(format!("{file}.sig")).expect("the .sig file");
    assert!(made_by(&std::fs::read(&file).expect("the file"), &signature, PUBLIC_KEY), "wrong key, or the file changed");
}

/// What a rule writes is typed into whatever has focus. A line break there would
/// press Enter, which in a terminal runs what came before it.
#[test]
fn a_rule_cannot_type_control_characters() {
    for sneaky in ["ls\n", "a\rb", "\u{1b}[201~", "x\ty", "x\u{2028}y"] {
        let word = edited(|j| j["text"]["corrections"] = serde_json::json!([{ "heard": "hamsfixture", "written": sneaky }]));
        assert!(word.is_err(), "correction {sneaky:?}");
        let emoji = edited(|j| j["text"]["emoji"] = serde_json::json!([{ "emoji": sneaky, "names": ["hamsfixture"] }]));
        assert!(emoji.is_err(), "emoji {sneaky:?}");
    }
    // Joined emoji use invisible characters that are not control characters.
    assert!(edited(|j| j["text"]["emoji"] = serde_json::json!([{ "emoji": "👩‍👩‍👧", "names": ["hamsfixture"] }])).is_ok());
}
