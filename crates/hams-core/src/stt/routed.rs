//! Picks the engine for each dictation from the current settings: the in-process
//! model, the user's own server, or Hams cloud. Reading the settings per call means
//! switching in the UI takes effect on the next dictation, with no restart.
//!
//! Hams cloud is Hams' own server with the account's session token as the key, so there
//! is nothing to type or download. That token goes to `CLOUD_URL` and nowhere else: not
//! to an address the user typed, and the typed server's token never goes to the cloud.

use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;

use super::remote::{RemoteConfig, RemoteEngine, RemoteError, TOKEN_ACCOUNT};
use super::{models, CancelFn, SttRequest, Transcriber};
use crate::account::SESSION_ACCOUNT;
use crate::error::{AppError, AppResult};
use crate::settings::{SecretCache, SettingsStore, SpeechEngine};

pub const CLOUD_URL: &str = "https://stt.wusla.co";

/// Hams cloud's address. Only debug builds can be pointed elsewhere (`HAMS_CLOUD_URL`),
/// and only at this computer or the Android emulator's host.
pub fn cloud_url() -> String {
    std::env::var("HAMS_CLOUD_URL")
        .ok()
        .filter(|url| cfg!(debug_assertions) && is_test_address(url))
        .unwrap_or_else(|| CLOUD_URL.into())
}

pub fn is_test_address(url: &str) -> bool {
    ["http://127.0.0.1:", "http://localhost:", "http://10.0.2.2:"].iter().any(|p| url.starts_with(p))
}

type Key = (String, String, String, u64);

pub struct Routed {
    local: Arc<dyn Transcriber>,
    settings: Arc<SettingsStore>,
    secrets: Arc<SecretCache>,
    cloud_url: String,
    /// The server engine, rebuilt when the address, token, model or timeout change.
    remote: Mutex<Option<(Key, Arc<RemoteEngine>)>>,
    /// Why the last dictation ran here instead of on the server. Cleared by a success.
    note: Mutex<Option<String>>,
}

/// What to tell someone using Hams cloud when it didn't transcribe.
fn cloud_message(error: &RemoteError) -> String {
    match (error.status, &error.detail) {
        (Some(401 | 403), _) => "Hams cloud didn't accept your sign-in. Sign out and sign in again.".into(),
        (_, Some(detail)) => detail.clone(),
        (Some(code), None) => format!("Hams cloud answered {code}."),
        (None, None) if error.unreachable => "Can't reach Hams cloud. Check your internet.".into(),
        (None, None) => error.message.clone(),
    }
}

impl Routed {
    pub fn new(local: Arc<dyn Transcriber>, settings: Arc<SettingsStore>, secrets: Arc<SecretCache>) -> Self {
        Self { local, settings, secrets, cloud_url: cloud_url(), remote: Mutex::new(None), note: Mutex::new(None) }
    }

    /// For tests: another address for Hams cloud.
    pub fn with_cloud_url(mut self, url: String) -> Self {
        self.cloud_url = url;
        self
    }

    /// Set when the last dictation fell back to this computer because the server couldn't do it.
    pub fn note(&self) -> Option<String> {
        self.note.lock().clone()
    }

    fn remote_engine(&self) -> AppResult<Arc<RemoteEngine>> {
        let speech = self.settings.get().speech;
        let (url, token, model) = if speech.engine == SpeechEngine::Cloud {
            let token = self
                .secrets
                .get_account(SESSION_ACCOUNT)
                .filter(|t| !t.is_empty())
                .ok_or_else(|| AppError::Transcription("Sign in to use Hams cloud.".into()))?;
            (self.cloud_url.clone(), token, "whisper-1".to_string())
        } else {
            let token = self.secrets.get_account(TOKEN_ACCOUNT).unwrap_or_default();
            let model = if speech.remote_model.trim().is_empty() { "whisper-1".to_string() } else { speech.remote_model.trim().to_string() };
            (speech.remote_url, token, model)
        };
        let key: Key = (url.clone(), token.clone(), model.clone(), speech.remote_timeout_ms);
        let mut slot = self.remote.lock();
        if let Some((cached, engine)) = slot.as_ref() {
            if *cached == key {
                return Ok(Arc::clone(engine));
            }
        }
        let engine = Arc::new(RemoteEngine::new(RemoteConfig {
            url,
            token: Some(token),
            model,
            timeout: Duration::from_millis(speech.remote_timeout_ms),
        })?);
        *slot = Some((key, Arc::clone(&engine)));
        Ok(engine)
    }

    fn uses_remote(&self) -> bool {
        self.settings.get().speech.engine != SpeechEngine::Local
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
                let speech = self.settings.get().speech;
                let cloud = speech.engine == SpeechEngine::Cloud;
                let installed = models::path_for(&request.model).is_some_and(|p| p.is_file());
                // Hams cloud also steps aside for the device model at the daily limit.
                let outage = if cloud {
                    error.unreachable || error.status == Some(429)
                } else {
                    error.unreachable && speech.fallback_local
                };
                if !(outage && installed) {
                    if !cloud {
                        return Err(error.into());
                    }
                    let mut message = cloud_message(&error);
                    if outage {
                        message.push_str(" Download the offline model to dictate without it.");
                    }
                    return Err(AppError::Transcription(message));
                }
                let message = if cloud { cloud_message(&error) } else { error.message };
                tracing::warn!("Speech server failed ({message}); transcribing on this computer instead");
                *self.note.lock() = Some(message);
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

    /// A server's token and the account's session, each under its own name.
    struct Both;
    impl crate::settings::SecretStore for Both {
        fn get(&self, account: &str) -> Option<String> {
            match account {
                TOKEN_ACCOUNT => Some("server-token".into()),
                SESSION_ACCOUNT => Some("session-token".into()),
                _ => None,
            }
        }
        fn set(&self, _: &str, _: &str) -> AppResult<()> {
            Ok(())
        }
    }

    /// Answers every request the same way and keeps what it was sent.
    fn recording_server(status: &'static str, body: &'static str) -> (String, Arc<Mutex<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let heard = Arc::new(Mutex::new(String::new()));
        let keep = Arc::clone(&heard);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut buf = [0u8; 65536];
                let n = stream.read(&mut buf).unwrap_or(0);
                keep.lock().push_str(&String::from_utf8_lossy(&buf[..n]));
                let reply = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                let _ = stream.write_all(reply.as_bytes());
            }
        });
        (url, heard)
    }

    fn cloud(url: String) -> Routed {
        let settings = Arc::new(SettingsStore::load(Arc::new(Store::open_in_memory().unwrap())));
        let mut current = settings.get();
        current.speech.engine = SpeechEngine::Cloud;
        // A typed server must be ignored in cloud mode.
        current.speech.remote_url = "http://127.0.0.1:9".into();
        current.speech.fallback_local = false;
        current.speech.remote_timeout_ms = 3_000;
        settings.save(current).unwrap();
        Routed::new(Arc::new(Local), settings, Arc::new(SecretCache::new(Arc::new(Both)))).with_cloud_url(url)
    }

    fn missing_model() -> SttRequest {
        SttRequest { model: "definitely-not-a-model".into(), ..Default::default() }
    }

    #[test]
    fn hams_cloud_sends_the_sign_in_and_never_the_server_token() {
        let (url, heard) = recording_server("200 OK", r#"{"text":"from the cloud"}"#);
        assert_eq!(cloud(url).transcribe(&[0.0; 160], &missing_model()).unwrap(), "from the cloud");
        let heard = heard.lock().to_lowercase();
        assert!(heard.contains("authorization: bearer session-token"), "{heard}");
        assert!(!heard.contains("server-token"));
    }

    #[test]
    fn a_typed_server_never_gets_the_sign_in() {
        let (url, heard) = recording_server("200 OK", r#"{"text":"ok"}"#);
        let settings = Arc::new(SettingsStore::load(Arc::new(Store::open_in_memory().unwrap())));
        let mut current = settings.get();
        current.speech.engine = SpeechEngine::Remote;
        current.speech.remote_url = url;
        settings.save(current).unwrap();
        let routed = Routed::new(Arc::new(Local), settings, Arc::new(SecretCache::new(Arc::new(Both))));
        routed.transcribe(&[0.0; 160], &missing_model()).unwrap();
        assert!(!heard.lock().contains("session-token"));
    }

    #[test]
    fn at_the_daily_limit_the_message_says_why_and_what_to_do() {
        let (url, _) = recording_server("429 Too Many Requests", r#"{"error":{"message":"You've used today's Hams cloud minutes."}}"#);
        let error = cloud(url).transcribe(&[0.0; 160], &missing_model()).unwrap_err().to_string();
        assert!(error.contains("today's Hams cloud minutes."), "{error}");
        assert!(error.contains("Download the offline model"), "{error}");
    }

    #[test]
    fn a_refused_sign_in_is_not_blamed_on_a_token_setting() {
        let (url, _) = recording_server("401 Unauthorized", r#"{"error":{"message":"The server refused the token."}}"#);
        let error = cloud(url).transcribe(&[0.0; 160], &missing_model()).unwrap_err().to_string();
        assert!(error.contains("sign in again"), "{error}");
        assert!(!error.contains("offline model"), "{error}");
    }

    #[test]
    fn signed_out_nothing_is_sent_to_hams_cloud() {
        let (url, heard) = recording_server("200 OK", r#"{"text":"x"}"#);
        let settings = Arc::new(SettingsStore::load(Arc::new(Store::open_in_memory().unwrap())));
        let mut current = settings.get();
        current.speech.engine = SpeechEngine::Cloud;
        settings.save(current).unwrap();
        let routed = Routed::new(Arc::new(Local), settings, Arc::new(SecretCache::new(Arc::new(Tokens("tok"))))).with_cloud_url(url);
        assert!(routed.transcribe(&[0.0; 160], &missing_model()).unwrap_err().to_string().contains("Sign in"));
        assert!(heard.lock().is_empty());
    }
}
