//! Picks the engine for each dictation from the current settings: the in-process
//! model, or the hosted server. Reading the settings per call means switching in the
//! UI takes effect on the next dictation, with no restart.

use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;

use super::remote::{RemoteConfig, RemoteEngine, TOKEN_ACCOUNT};
use super::{models, CancelFn, SttRequest, Transcriber};
use crate::error::AppResult;
use crate::settings::{SecretCache, SettingsStore, SpeechEngine};

type Key = (String, String, String, u64);

pub struct Routed {
    local: Arc<dyn Transcriber>,
    settings: Arc<SettingsStore>,
    secrets: Arc<SecretCache>,
    /// The remote engine, rebuilt when the address, token, model or timeout change.
    remote: Mutex<Option<(Key, Arc<RemoteEngine>)>>,
    /// Why the last dictation ran here instead of on the server. Cleared by a success.
    note: Mutex<Option<String>>,
}

impl Routed {
    pub fn new(local: Arc<dyn Transcriber>, settings: Arc<SettingsStore>, secrets: Arc<SecretCache>) -> Self {
        Self { local, settings, secrets, remote: Mutex::new(None), note: Mutex::new(None) }
    }

    /// Set when the last dictation fell back to this computer because the server was down.
    pub fn note(&self) -> Option<String> {
        self.note.lock().clone()
    }

    fn remote_engine(&self) -> AppResult<Arc<RemoteEngine>> {
        let speech = self.settings.get().speech;
        let token = self.secrets.get_account(TOKEN_ACCOUNT).unwrap_or_default();
        let model = if speech.remote_model.trim().is_empty() { "whisper-1".to_string() } else { speech.remote_model.trim().to_string() };
        let key: Key = (speech.remote_url.clone(), token.clone(), model.clone(), speech.remote_timeout_ms);
        let mut slot = self.remote.lock();
        if let Some((cached, engine)) = slot.as_ref() {
            if *cached == key {
                return Ok(Arc::clone(engine));
            }
        }
        let engine = Arc::new(RemoteEngine::new(RemoteConfig {
            url: speech.remote_url,
            token: Some(token),
            model,
            timeout: Duration::from_millis(speech.remote_timeout_ms),
        })?);
        *slot = Some((key, Arc::clone(&engine)));
        Ok(engine)
    }

    fn uses_remote(&self) -> bool {
        self.settings.get().speech.engine == SpeechEngine::Remote
    }
}

impl Transcriber for Routed {
    fn transcribe(&self, samples: &[f32], request: &SttRequest) -> AppResult<String> {
        if !self.uses_remote() {
            return self.local.transcribe(samples, request);
        }
        match self.remote_engine()?.request(samples, request) {
            Ok(text) => {
                *self.note.lock() = None;
                Ok(text)
            }
            Err(error) => {
                let can_fall_back = error.unreachable
                    && self.settings.get().speech.fallback_local
                    && models::path_for(&request.model).is_some_and(|p| p.is_file());
                if !can_fall_back {
                    return Err(error.into());
                }
                tracing::warn!("Speech server failed ({}); transcribing on this computer instead", error.message);
                *self.note.lock() = Some(error.message);
                self.local.transcribe(samples, request)
            }
        }
    }

    fn transcribe_cancellable(&self, samples: &[f32], request: &SttRequest, cancel: &CancelFn) -> AppResult<String> {
        if !self.uses_remote() {
            return self.local.transcribe_cancellable(samples, request, cancel);
        }
        self.remote_engine()?.transcribe_cancellable(samples, request, cancel)
    }

    fn resolve_language(&self, samples: &[f32], request: &SttRequest) -> String {
        if self.uses_remote() {
            if let Ok(engine) = self.remote_engine() {
                return engine.resolve_language(samples, request);
            }
        }
        self.local.resolve_language(samples, request)
    }

    fn judges_speech(&self) -> bool {
        self.uses_remote() && self.remote_engine().is_ok_and(|engine| engine.is_hams_server())
    }

    fn warm_up(&self, model: &str) {
        // The local model is what a fallback would need, so keep it ready either way
        // unless the server is the only engine in use and nothing is downloaded.
        if !self.uses_remote() || models::path_for(model).is_some_and(|p| p.is_file()) {
            self.local.warm_up(model);
        }
    }

    fn release(&self) {
        self.local.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SettingsStore;
    use crate::store::Store;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    struct Local;
    impl Transcriber for Local {
        fn transcribe(&self, _: &[f32], _: &SttRequest) -> AppResult<String> {
            Ok("from this computer".into())
        }
    }

    struct Tokens(&'static str);
    impl crate::settings::SecretStore for Tokens {
        fn get(&self, account: &str) -> Option<String> {
            (account == TOKEN_ACCOUNT).then(|| self.0.to_string())
        }
        fn set(&self, _: &str, _: &str) -> AppResult<()> {
            Ok(())
        }
    }

    fn router(engine: SpeechEngine, url: &str, fallback: bool) -> Routed {
        let settings = Arc::new(SettingsStore::load(Arc::new(Store::open_in_memory().unwrap())));
        let mut current = settings.get();
        current.speech.engine = engine;
        current.speech.remote_url = url.into();
        current.speech.fallback_local = fallback;
        current.speech.remote_timeout_ms = 3_000;
        settings.save(current).unwrap();
        Routed::new(Arc::new(Local), settings, Arc::new(SecretCache::new(Arc::new(Tokens("tok")))))
    }

    fn answer(status: &'static str, body: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut buf = [0u8; 65536];
                let _ = stream.read(&mut buf);
                let reply = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                let _ = stream.write_all(reply.as_bytes());
            }
        });
        url
    }

    #[test]
    fn local_is_the_default_and_never_touches_the_network() {
        let routed = router(SpeechEngine::Local, "", true);
        assert_eq!(routed.transcribe(&[0.0; 10], &SttRequest::default()).unwrap(), "from this computer");
    }

    #[test]
    fn remote_text_comes_back_and_clears_the_note() {
        let routed = router(SpeechEngine::Remote, &answer("200 OK", r#"{"text":"from the server"}"#), true);
        *routed.note.lock() = Some("old".into());
        assert_eq!(routed.transcribe(&[0.0; 160], &SttRequest::default()).unwrap(), "from the server");
        assert_eq!(routed.note(), None);
    }

    #[test]
    fn a_wrong_token_is_an_error_even_with_fallback_on() {
        let routed = router(SpeechEngine::Remote, &answer("401 Unauthorized", "{}"), true);
        let request = SttRequest { model: "tiny".into(), ..Default::default() };
        let error = routed.transcribe(&[0.0; 160], &request).unwrap_err().to_string();
        assert!(error.contains("refused the token"), "{error}");
    }

    #[test]
    fn an_unreachable_server_is_reported_when_there_is_nothing_to_fall_back_to() {
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let url = format!("http://127.0.0.1:{port}");
        // No such model file, so there's nothing to fall back to: the outage is reported.
        let routed = router(SpeechEngine::Remote, &url, true);
        let request = SttRequest { model: "definitely-not-a-model".into(), ..Default::default() };
        assert!(routed.transcribe(&[0.0; 160], &request).unwrap_err().to_string().contains("Can't reach"));
        // Fallback switched off: same.
        let routed = router(SpeechEngine::Remote, &url, false);
        assert!(routed.transcribe(&[0.0; 160], &SttRequest::default()).is_err());
    }

    #[test]
    fn the_preview_does_not_upload_audio() {
        let routed = router(SpeechEngine::Remote, "http://127.0.0.1:9", true);
        let never: CancelFn = Arc::new(|| false);
        assert!(routed.transcribe_cancellable(&[0.0; 10], &SttRequest::default(), &never).is_err());
    }

    #[test]
    fn saving_a_remote_engine_without_a_valid_address_is_refused() {
        let settings = SettingsStore::load(Arc::new(Store::open_in_memory().unwrap()));
        let mut bad = settings.get();
        bad.speech.engine = SpeechEngine::Remote;
        bad.speech.remote_url = "http://stt.example.com".into();
        assert!(settings.save(bad.clone()).is_err());
        bad.speech.remote_url = "https://stt.example.com".into();
        assert!(settings.save(bad.clone()).is_ok());
    }

    #[test]
    fn choosing_the_hosted_engine_saves_before_an_address_is_typed() {
        let settings = SettingsStore::load(Arc::new(Store::open_in_memory().unwrap()));
        let mut chosen = settings.get();
        chosen.speech.engine = SpeechEngine::Remote;
        assert!(settings.save(chosen).is_ok(), "the radio button must be able to save");
        let routed = Routed::new(Arc::new(Local), Arc::new(settings), Arc::new(SecretCache::new(Arc::new(Tokens("")))));
        let error = routed.transcribe(&[0.0; 10], &SttRequest::default()).unwrap_err().to_string();
        assert!(error.contains("Enter the server's address"), "{error}");
    }
}
