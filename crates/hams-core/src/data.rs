//! "Delete everything on this device": what Hams keeps, and getting rid of it.
//! Shared by the Mac app and the phone apps so both mean the same thing by it.

use std::path::Path;

use crate::error::AppResult;
use crate::settings::{AiProvider, SecretCache};
use crate::store::Store;
use crate::stt::remote;

const PROVIDERS: [AiProvider; 7] = [
    AiProvider::Gemini,
    AiProvider::OpenAi,
    AiProvider::Groq,
    AiProvider::OpenRouter,
    AiProvider::Anthropic,
    AiProvider::Ollama,
    AiProvider::Custom,
];

/// Removes every dictation, note, word and snippet, the saved AI and speech-server keys, and the
/// downloaded speech models. Settings and the signed-in account stay (signing out is separate).
/// It carries on past a failure and reports the first one, so one stuck file can't leave the
/// rest behind.
pub fn erase_everything(store: &Store, secrets: &SecretCache, models_dir: &Path) -> AppResult<()> {
    let mut first_error = store.erase_all().err();
    for provider in PROVIDERS {
        if let Err(error) = secrets.set(provider, "") {
            first_error.get_or_insert(error);
        }
    }
    if let Err(error) = secrets.set_account(remote::TOKEN_ACCOUNT, "") {
        first_error.get_or_insert(error);
    }
    // Only plain files directly inside the models folder: it never follows a link out of it.
    if let Ok(entries) = std::fs::read_dir(models_dir) {
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_file()) {
                if let Err(error) = std::fs::remove_file(entry.path()) {
                    first_error.get_or_insert(error.into());
                }
            }
        }
    }
    first_error.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SecretStore;
    use crate::store::NewHistory;
    use parking_lot::Mutex;
    use std::collections::HashMap;
    use std::sync::Arc;

    #[derive(Default)]
    struct Vault(Mutex<HashMap<String, String>>);
    impl SecretStore for Vault {
        fn get(&self, account: &str) -> Option<String> {
            self.0.lock().get(account).cloned()
        }
        fn set(&self, account: &str, value: &str) -> AppResult<()> {
            if value.is_empty() {
                self.0.lock().remove(account);
            } else {
                self.0.lock().insert(account.into(), value.into());
            }
            Ok(())
        }
    }

    #[test]
    fn erasing_removes_data_keys_and_models_but_not_the_account() {
        let dir = std::env::temp_dir().join(format!("hams-erase-all-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ggml-small.bin"), b"model").unwrap();
        std::fs::write(dir.join("ggml-small.bin.part"), b"half").unwrap();
        let store = Store::open_in_memory().unwrap();
        store.add_history(&NewHistory { text: "private words", ..Default::default() }).unwrap();
        let vault = Arc::new(Vault::default());
        vault.set("hams-session", "session-token").unwrap();
        let secrets = SecretCache::new(vault.clone());
        secrets.set(AiProvider::Gemini, "ai-key").unwrap();
        secrets.set_account(remote::TOKEN_ACCOUNT, "server-token").unwrap();

        erase_everything(&store, &secrets, &dir).unwrap();

        assert!(store.history("", 10).unwrap().is_empty());
        assert_eq!(secrets.get(AiProvider::Gemini), None);
        assert_eq!(secrets.get_account(remote::TOKEN_ACCOUNT), None);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "models and partial downloads are gone");
        assert_eq!(vault.get("hams-session").as_deref(), Some("session-token"), "signing out is a separate choice");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
