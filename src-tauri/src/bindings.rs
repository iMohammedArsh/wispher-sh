//! Generates `src/lib/bindings.ts` from the Rust types the frontend receives,
//! so the TypeScript side can't drift from serde. Runs as a test (specta is a
//! dev-dependency only, so release builds don't carry it):
//!
//!     cargo test bindings
//!
//! The test fails when the file was out of date, after rewriting it.

use specta::Types;
use specta_typescript::Typescript;

use crate::account::Account;
use crate::accounts::AccountStatus;
use crate::cloud_usage::CloudUsage;
use crate::commands::{ModelProgress, RestyleResult, SettingsView, SpeechProbe, SpeechStatus, StyleInfo, VoicesStatus};
use crate::controller::Status;
use crate::insights::Wrap;
use crate::mystyle::{StyleView, WritingSamples};
use crate::notes::NoteOptions;
use crate::platform::Permissions;
use crate::store::{DictionaryEntry, HistoryItem, Note, Project, Snippet, Stats, Suggestion};
use crate::stt::models::ModelStatus;
use crate::updater::{UpdateInfo, UpdateProgress};

const HEADER: &str = "// Generated from the Rust types by `cargo test bindings` (src-tauri/src/bindings.rs). Don't edit by hand.";

fn generate() -> String {
    let types = Types::default()
        .register::<AccountStatus>()
        .register::<Account>()
        .register::<SettingsView>()
        .register::<Status>()
        .register::<HistoryItem>()
        .register::<Stats>()
        .register::<Wrap>()
        .register::<Note>()
        .register::<NoteOptions>()
        .register::<Project>()
        .register::<DictionaryEntry>()
        .register::<Snippet>()
        .register::<Suggestion>()
        .register::<ModelStatus>()
        .register::<ModelProgress>()
        .register::<VoicesStatus>()
        .register::<StyleInfo>()
        .register::<StyleView>()
        .register::<WritingSamples>()
        .register::<CloudUsage>()
        .register::<Permissions>()
        .register::<RestyleResult>()
        .register::<UpdateInfo>()
        .register::<UpdateProgress>()
        .register::<SpeechStatus>()
        .register::<SpeechProbe>();
    // Ids, counts and Unix-ms timestamps all stay far below 2^53.
    let types = specta_util::Remapper::new().dangerous_bigints_as_number().remap_types(types);
    Typescript::default().header(HEADER).export(&types, specta_serde::PhasesFormat).expect("export TypeScript bindings")
}

#[test]
fn bindings_are_up_to_date() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/lib/bindings.ts");
    let fresh = generate();
    // A Windows checkout may turn the file's line endings into CRLF; that isn't a stale file.
    let current = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    if current != fresh {
        std::fs::write(&path, &fresh).expect("write bindings.ts");
        panic!("src/lib/bindings.ts was out of date and has been regenerated. Check the diff and re-run.");
    }
}
