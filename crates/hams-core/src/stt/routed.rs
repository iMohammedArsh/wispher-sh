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
use super::{models, script, CancelFn, SttRequest, Transcriber, Transcript};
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

type Installed = Box<dyn Fn(&str) -> bool + Send + Sync>;

pub struct Routed {
    local: Arc<dyn Transcriber>,
    settings: Arc<SettingsStore>,
    secrets: Arc<SecretCache>,
    cloud_url: String,
    /// The server engine, rebuilt when the address, token, model or timeout change.
    remote: Mutex<Option<(Key, Arc<RemoteEngine>)>>,
    /// Why the last dictation ran here instead of on the server. Cleared by a success.
    note: Mutex<Option<String>>,
    /// Which engine wrote the last text.
    last: Mutex<Option<&'static str>>,
    /// Whether a model is downloaded. A field so tests don't depend on this computer.
    installed: Installed,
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
        Self { local, settings, secrets, cloud_url: cloud_url(), remote: Mutex::new(None), note: Mutex::new(None), last: Mutex::new(None), installed: Box::new(models::is_installed) }
    }

    /// For tests: another address for Hams cloud.
    pub fn with_cloud_url(mut self, url: String) -> Self {
        self.cloud_url = url;
        self
    }

    /// For tests: which models count as downloaded.
    #[cfg(test)]
    fn with_installed(mut self, installed: impl Fn(&str) -> bool + Send + Sync + 'static) -> Self {
        self.installed = Box::new(installed);
        self
    }

    /// Set when the last dictation fell back to this computer because the server couldn't do it.
    pub fn note(&self) -> Option<String> {
        self.note.lock().clone()
    }

    fn remote_engine(&self) -> AppResult<Arc<RemoteEngine>> {
        let speech = self.settings.get().speech;
        let cloud = self.route() == SpeechEngine::Cloud;
        let (url, token, model) = if cloud {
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
        })?.taking_languages(cloud));
        *slot = Some((key, Arc::clone(&engine)));
        Ok(engine)
    }

    /// Where the settings send a dictation. `Auto` stays on this computer while a downloaded
    /// model can write everything the person speaks, and uses Hams cloud otherwise. It reads
    /// only the settings and the models folder, so a whole dictation goes the same way.
    fn route(&self) -> SpeechEngine {
        let settings = self.settings.get();
        if settings.speech.engine != SpeechEngine::Auto {
            return settings.speech.engine;
        }
        let spoken = SttRequest { language: settings.language, languages: settings.languages, model: settings.model, ..SttRequest::default() };
        if self.local_can_write(&spoken) && self.stand_in(&spoken).is_some() {
            SpeechEngine::Local
        } else {
            SpeechEngine::Cloud
        }
    }

    fn uses_remote(&self) -> bool {
        self.route() != SpeechEngine::Local
    }

    /// The downloaded model that does this request's work, if there is one.
    fn stand_in(&self, request: &SttRequest) -> Option<&'static str> {
        models::stand_in(&request.model, request.english_is_enough(), &self.installed)
    }

    /// The request as this device can run it: with another downloaded model when the chosen
    /// one isn't here. With none at all it is left alone, and the engine says what to download.
    fn on_device(&self, request: &SttRequest) -> SttRequest {
        let mut request = request.clone();
        if let Some(model) = self.stand_in(&request) {
            if model != request.model {
                tracing::debug!("{} isn't downloaded; using {model}", request.model);
                request.model = model.to_string();
            }
        }
        request
    }

    /// What the configured server says about itself, or `None` when the engine is this device.
    /// Slow (a network call): the Speech check runs it off the main thread.
    pub fn server_info(&self) -> Option<Result<super::remote::ServerInfo, RemoteError>> {
        if !self.uses_remote() {
            return None;
        }
        Some(match self.remote_engine() {
            Ok(engine) => engine.server_info(),
            Err(error) => Err(RemoteError { message: error.to_string(), unreachable: false, status: None, detail: None }),
        })
    }

    /// A model on this device can run this request.
    fn local_model_installed(&self, request: &SttRequest) -> bool {
        self.stand_in(request).is_some()
    }
}

/// A result in a script the speaker doesn't use is an error, whichever engine made it:
/// pasting Hindi letters or "?" boxes for Malayalam is worse than pasting nothing.
fn checked(result: AppResult<String>, request: &SttRequest) -> AppResult<String> {
    let text = result?;
    if script::wrong_script(&text, request) {
        // Lengths only, never the text.
        tracing::warn!("Dropped a result in the wrong script ({} chars)", text.chars().count());
        return Err(AppError::Transcription("wrong script".into()));
    }
    Ok(text)
}

impl Routed {
    /// This device can write every language the user speaks that stock Whisper can't
    /// (Malayalam needs its language pack here), so a server outage may fall back to it.
    fn local_can_write(&self, request: &SttRequest) -> bool {
        script::guarded_wanted(request).iter().all(|language| {
            models::language_pack(language).is_some() || (cfg!(feature = "conformer") && models::conformer_pack(language).is_some())
        })
    }

    fn transcribe_unchecked(&self, samples: &[f32], request: &SttRequest) -> AppResult<Transcript> {
        let route = self.route();
        if route == SpeechEngine::Local {
            *self.last.lock() = Some("this computer");
            return self.local.transcribe_detailed(samples, &self.on_device(request));
        }
        match self.remote_engine()?.request(samples, request) {
            Ok(text) => {
                *self.note.lock() = None;
                *self.last.lock() = Some(if route == SpeechEngine::Cloud { "Hams cloud" } else { "your server" });
                Ok(Transcript::unknown(text))
            }
            Err(error) => {
                let speech = self.settings.get().speech;
                let cloud = route == SpeechEngine::Cloud;
                let installed = self.local_model_installed(request);
                // Hams cloud also steps aside for the device model at the daily limit.
                let outage = if cloud {
                    error.unreachable || error.status == Some(429)
                } else {
                    error.unreachable && speech.fallback_local
                };
                let can_write = self.local_can_write(request);
                if outage && !can_write {
                    // Falling back here would write Hindi letters or "?" for Malayalam.
                    tracing::warn!("Speech server failed and this device can't write the language; not falling back");
                    return Err(AppError::Transcription("language server unavailable".into()));
                }
                if !(outage && installed) {
                    if !cloud {
                        return Err(error.into());
                    }
                    let mut message = cloud_message(&error);
                    if outage {
                        message.push_str(" Download the offline model to dictate without it.");
                    }
                    // A limit or a refused sign-in: asking again now gets the same answer.
                    return Err(if error.is_refusal() { AppError::Refused(message) } else { AppError::Transcription(message) });
                }
                let message = if cloud { cloud_message(&error) } else { error.message };
                tracing::warn!("Speech server failed ({message}); transcribing on this computer instead");
                *self.note.lock() = Some(message);
                *self.last.lock() = Some("this computer, the server didn't answer");
                self.local.transcribe_detailed(samples, &self.on_device(request))
            }
        }
    }
}

impl Transcriber for Routed {
    fn transcribe(&self, samples: &[f32], request: &SttRequest) -> AppResult<String> {
        self.transcribe_detailed(samples, request).map(|heard| heard.text)
    }

    fn transcribe_detailed(&self, samples: &[f32], request: &SttRequest) -> AppResult<Transcript> {
        let heard = self.transcribe_unchecked(samples, request)?;
        checked(Ok(heard.text.clone()), request)?;
        Ok(heard)
    }

    fn transcribe_cancellable(&self, samples: &[f32], request: &SttRequest, cancel: &CancelFn) -> AppResult<String> {
        // A preview with a server writing the final text runs on this device's model:
        // the audio never leaves it, and nothing here reaches the pasted text.
        if !self.uses_remote() || (request.preview && self.local_model_installed(request)) {
            return checked(self.local.transcribe_cancellable(samples, &self.on_device(request), cancel), request);
        }
        self.remote_engine()?.transcribe_cancellable(samples, request, cancel)
    }

    fn can_preview(&self, request: &SttRequest) -> bool {
        // The preview runs on this device's model. For a language it can't write
        // (Malayalam) it would only show Hindi letters or "?": show the server's
        // finished sentences instead.
        if !self.local_can_write(request) {
            return false;
        }
        !self.uses_remote() || self.local_model_installed(request)
    }

    fn resolve_language(&self, samples: &[f32], request: &SttRequest) -> String {
        if self.uses_remote() {
            if let Ok(engine) = self.remote_engine() {
                return engine.resolve_language(samples, request);
            }
        }
        self.local.resolve_language(samples, &self.on_device(request))
    }

    fn runs_on(&self, _configured: SpeechEngine) -> SpeechEngine {
        self.route()
    }

    fn last_engine(&self) -> Option<&'static str> {
        *self.last.lock()
    }

    fn judges_speech(&self) -> bool {
        self.uses_remote() && self.remote_engine().is_ok_and(|engine| engine.is_hams_server())
    }

    fn warm_up(&self, model: &str) {
        // The local model is what a fallback would need, so keep it ready either way
        // unless the server is the only engine in use and nothing is downloaded.
        let settings = self.settings.get();
        let wanted = SttRequest { language: settings.language, languages: settings.languages, model: model.to_string(), ..SttRequest::default() };
        let here = self.stand_in(&wanted);
        if !self.uses_remote() || here.is_some() {
            self.local.warm_up(here.unwrap_or(model));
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
            .with_installed(|_| false)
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

    /// A local engine that answers in the wrong letters, like stock Whisper does for Malayalam.
    struct Devanagari;
    impl Transcriber for Devanagari {
        fn transcribe(&self, _: &[f32], _: &SttRequest) -> AppResult<String> {
            Ok("आज मैं ऑफिस जा रहा हूँ".into())
        }
    }

    fn router_with(local: Arc<dyn Transcriber>, engine: SpeechEngine, url: &str) -> Routed {
        let settings = Arc::new(SettingsStore::load(Arc::new(Store::open_in_memory().unwrap())));
        let mut current = settings.get();
        current.speech.engine = engine;
        current.speech.remote_url = url.into();
        current.speech.fallback_local = true;
        current.speech.remote_timeout_ms = 3_000;
        settings.save(current).unwrap();
        Routed::new(local, settings, Arc::new(SecretCache::new(Arc::new(Tokens("tok"))))).with_installed(|_| false)
    }

    #[test]
    fn text_in_the_wrong_script_is_an_error_not_a_result() {
        let routed = router_with(Arc::new(Devanagari), SpeechEngine::Local, "");
        let malayalam = SttRequest { language: "ml".into(), ..Default::default() };
        let error = routed.transcribe(&[0.0; 160], &malayalam).unwrap_err();
        assert!(error.to_string().contains("wrong script"), "{error}");
        assert!(error.user_message().contains("wrong script"), "{}", error.user_message());
        // A Hindi speaker gets their Hindi.
        let hindi = SttRequest { language: "hi".into(), ..Default::default() };
        assert!(routed.transcribe(&[0.0; 160], &hindi).is_ok());
    }

    #[test]
    fn a_server_outage_does_not_fall_back_to_a_model_that_cannot_write_the_language() {
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let routed = router_with(Arc::new(Local), SpeechEngine::Remote, &format!("http://127.0.0.1:{port}"));
        // Kannada has no language pack anywhere, so the device's own model can't write it.
        let kannada = SttRequest { language: "kn".into(), model: "tiny".into(), ..Default::default() };
        let error = routed.transcribe(&[0.0; 160], &kannada).unwrap_err();
        assert!(error.to_string().contains("language server unavailable"), "{error}");
        assert!(error.user_message().contains("couldn't write this language"), "{}", error.user_message());
        // English still falls back as before (or reports the outage when no model is installed).
        let english = SttRequest { language: "en".into(), model: "definitely-not-a-model".into(), ..Default::default() };
        let error = routed.transcribe(&[0.0; 160], &english).unwrap_err().to_string();
        assert!(!error.contains("language server unavailable"), "{error}");
    }

    #[test]
    fn there_are_no_live_words_for_a_language_the_device_cannot_write() {
        let routed = router(SpeechEngine::Local, "", true);
        let kannada = SttRequest { language: "kn".into(), preview: true, ..Default::default() };
        assert!(!routed.can_preview(&kannada));
        let mixed = SttRequest { language: "auto".into(), languages: vec!["en".into(), "kn".into()], preview: true, ..Default::default() };
        assert!(!routed.can_preview(&mixed), "a list that includes it counts too");
        let english = SttRequest { language: "en".into(), preview: true, ..Default::default() };
        assert!(routed.can_preview(&english));
    }

    #[test]
    fn the_phones_own_engine_can_preview() {
        let routed = router(SpeechEngine::Local, "", true);
        let request = SttRequest { preview: true, ..Default::default() };
        assert!(routed.can_preview(&request));
        let cancel: CancelFn = Arc::new(|| false);
        assert_eq!(routed.transcribe_cancellable(&[0.0; 160], &request, &cancel).unwrap(), "from this computer");
    }

    #[test]
    fn a_server_cannot_preview_without_the_devices_own_model_and_nothing_is_uploaded() {
        let (url, heard) = recording_server("200 OK", r#"{"text":"from the server"}"#);
        let routed = router(SpeechEngine::Remote, &url, true);
        let request = SttRequest { preview: true, ..missing_model() };
        assert!(!routed.can_preview(&request));
        let cancel: CancelFn = Arc::new(|| false);
        assert!(routed.transcribe_cancellable(&[0.0; 160], &request, &cancel).is_err());
        assert!(heard.lock().is_empty(), "a preview pass must never upload audio");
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
        // Whatever this computer has downloaded must not decide what a test sees.
        Routed::new(Arc::new(Local), settings, Arc::new(SecretCache::new(Arc::new(Both)))).with_cloud_url(url).with_installed(|_| false)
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

    /// A local engine that says which model it was asked for.
    struct Asked;
    impl Transcriber for Asked {
        fn transcribe(&self, _: &[f32], request: &SttRequest) -> AppResult<String> {
            Ok(request.model.clone())
        }
    }

    fn automatic(languages: &[&str], url: String, installed: &'static [&'static str]) -> Routed {
        let settings = Arc::new(SettingsStore::load(Arc::new(Store::open_in_memory().unwrap())));
        let mut current = settings.get();
        current.speech.engine = SpeechEngine::Auto;
        current.model = "large-v3-turbo".into();
        current.languages = languages.iter().map(|l| l.to_string()).collect();
        settings.save(current).unwrap();
        Routed::new(Arc::new(Asked), settings, Arc::new(SecretCache::new(Arc::new(Both))))
            .with_cloud_url(url)
            .with_installed(move |id| installed.contains(&id))
    }

    fn chosen() -> SttRequest {
        SttRequest { model: "large-v3-turbo".into(), language: "en".into(), ..Default::default() }
    }

    #[test]
    fn automatic_stays_on_this_computer_and_uses_the_model_that_is_there() {
        let (url, heard) = recording_server("200 OK", r#"{"text":"from the cloud"}"#);
        let routed = automatic(&["en", "ar"], url, &["base"]);
        assert_eq!(routed.runs_on(SpeechEngine::Auto), SpeechEngine::Local);
        assert_eq!(routed.transcribe(&[0.0; 160], &chosen()).unwrap(), "base", "the chosen model isn't downloaded");
        assert_eq!(routed.last_engine(), Some("this computer"));
        assert!(heard.lock().is_empty(), "nothing is sent");
    }

    #[test]
    fn automatic_uses_hams_cloud_when_this_computer_cannot_do_it() {
        for (languages, installed) in [(&["en"][..], &[][..]), (&["en", "kn"][..], &["base"][..]), (&["en", "fr"][..], &["base.en-q5_1"][..])] {
            let (url, _) = recording_server("200 OK", r#"{"text":"from the cloud"}"#);
            let routed = automatic(languages, url, installed);
            assert_eq!(routed.runs_on(SpeechEngine::Auto), SpeechEngine::Cloud, "{languages:?} {installed:?}");
            assert_eq!(routed.transcribe(&[0.0; 160], &chosen()).unwrap(), "from the cloud");
            assert_eq!(routed.last_engine(), Some("Hams cloud"));
        }
    }

    #[test]
    fn a_limit_is_a_refusal_and_a_dropped_connection_is_not() {
        let (url, _) = recording_server("429 Too Many Requests", r#"{"error":{"message":"Enough for today."}}"#);
        let error = cloud(url).transcribe(&[0.0; 160], &missing_model()).unwrap_err();
        assert!(matches!(error, AppError::Refused(_)), "{error:?}");
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let error = cloud(format!("http://127.0.0.1:{port}")).transcribe(&[0.0; 160], &missing_model()).unwrap_err();
        assert!(matches!(error, AppError::Transcription(_)), "{error:?}");
    }
}
