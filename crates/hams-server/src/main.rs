//! The Hams speech engine as a server.
//!
//! `POST /v1/audio/transcriptions` takes any WAV (the OpenAI shape), runs Hams' own
//! clean-up for quiet voices, decodes it with Whisper, drops text Whisper made up
//! from noise and answers `{"text": …}`. Hams apps (Mac, Android) send the recording
//! untouched, so every improvement made here reaches them without an app update.
//!
//!   HAMS_SERVER_TOKEN=… HAMS_SERVER_MODEL=large-v3-turbo hams-server [--listen 127.0.0.1:8787]
//!
//! It refuses to listen beyond this computer without a token. Only a few requests
//! are taken in at once, and what was said is never logged.

mod wav;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::{Body, HttpBody};
use axum::extract::{DefaultBodyLimit, FromRequest, Multipart, Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use hams_core::audio::dsp;
use hams_core::{account, rules};
use hams_core::stt::{self, models, SttRequest, Transcriber};
use serde_json::json;
use tokio::sync::Semaphore;

const PAGE: &str = include_str!("page.html");
const MAX_UPLOAD: usize = 25 * 1024 * 1024;
/// Requests taken in at once: one being transcribed and four waiting. Each holds
/// its upload in memory.
const MAX_PENDING: usize = 5;
/// An upload slower than this gives up its place.
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Clone)]
struct App {
    stt: Arc<dyn Transcriber>,
    token: Option<Arc<String>>,
    model: Arc<String>,
    /// One transcription at a time: the model is one context, and a second request
    /// would only slow both down.
    gate: Arc<Semaphore>,
    /// Places for [`MAX_PENDING`] requests; with none free the answer is 503.
    queue: Arc<Semaphore>,
}

impl App {
    fn new(stt: Arc<dyn Transcriber>, token: Option<String>, model: String) -> Self {
        Self {
            stt,
            token: token.map(Arc::new),
            model: Arc::new(model),
            gate: Arc::new(Semaphore::new(1)),
            queue: Arc::new(Semaphore::new(MAX_PENDING)),
        }
    }
}

fn router(app: App) -> Router {
    Router::new()
        .route("/", get(|| async { Html(PAGE) }))
        .route("/health", get(|| async { "ok" }))
        .route("/v1/hams", get(info))
        .route("/v1/audio/transcriptions", post(transcribe))
        .layer(DefaultBodyLimit::max(MAX_UPLOAD))
        .with_state(app)
}

fn failure(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({ "error": { "message": message.into() } }))).into_response()
}

/// Constant-time comparison, so response time doesn't reveal how much of a guess matched.
fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = (a.len() != b.len()) as u8;
    for i in 0..a.len().max(b.len()) {
        diff |= a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0);
    }
    diff == 0
}

fn authorised(app: &App, headers: &HeaderMap) -> bool {
    let Some(expected) = &app.token else { return true };
    headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .is_some_and(|given| same(given.trim(), expected))
}

/// What a client needs to know: this is a Hams server, and it wants raw audio.
async fn info(State(app): State<App>, headers: HeaderMap) -> Response {
    if !authorised(&app, &headers) {
        return failure(StatusCode::UNAUTHORIZED, "wrong or missing token");
    }
    Json(json!({
        "hams_server": true,
        "accepts_raw": true,
        "model": *app.model,
        "version": env!("CARGO_PKG_VERSION"),
        // The languages this server has a dedicated model for (Malayalam), so an app can say
        // "ready" or "this server has no Malayalam model" instead of guessing.
        "packs": installed_packs(),
    }))
    .into_response()
}

/// Language codes with a pack installed on this computer (Whisper pack or Conformer).
fn installed_packs() -> Vec<&'static str> {
    let mut codes: Vec<&'static str> = models::LANGUAGE_PACKS
        .iter()
        .chain(models::CONFORMER_PACKS)
        .map(|(code, _)| *code)
        .filter(|code| models::language_pack(code).is_some() || models::conformer_pack(code).is_some())
        .collect();
    codes.sort_unstable();
    codes.dedup();
    codes
}

#[derive(Default)]
struct Form {
    file: Vec<u8>,
    language: String,
    /// With "auto": the languages the speaker has, main one first.
    languages: Vec<String>,
    model: String,
    prompt: String,
}

async fn read_form(mut multipart: Multipart) -> Result<Form, String> {
    let mut form = Form::default();
    while let Some(field) = multipart.next_field().await.map_err(|e| format!("bad upload: {e}"))? {
        let name = field.name().unwrap_or_default().to_string();
        match name.as_str() {
            "file" => form.file = field.bytes().await.map_err(|e| format!("bad upload: {e}"))?.to_vec(),
            "language" => form.language = field.text().await.unwrap_or_default(),
            "languages" => form.languages = known_languages(&field.text().await.unwrap_or_default()),
            "model" => form.model = field.text().await.unwrap_or_default(),
            "prompt" => form.prompt = field.text().await.unwrap_or_default(),
            _ => {}
        }
    }
    if form.file.is_empty() {
        return Err("no audio: send the recording as the \"file\" field".into());
    }
    Ok(form)
}

/// "en,ml" → the codes Whisper knows, in the order given.
fn known_languages(list: &str) -> Vec<String> {
    list.split(',').map(str::trim).filter(|c| stt::languages::find(c).is_some()).map(String::from).collect()
}

/// The Whisper words a client's prompt is made of ("Hams, Tauri.").
fn vocabulary(prompt: &str) -> Vec<String> {
    prompt.trim().trim_end_matches('.').split(',').map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect()
}

/// Reads an upload we won't use and throws it away piece by piece. A server that
/// answers and hangs up mid-upload shows the client a connection error, not our answer.
async fn drain(body: Body) {
    let mut body = std::pin::pin!(body);
    let read = async {
        let mut seen = 0;
        while let Some(Ok(frame)) = std::future::poll_fn(|cx| body.as_mut().poll_frame(cx)).await {
            seen += frame.data_ref().map_or(0, |data| data.len());
            if seen > MAX_UPLOAD {
                break;
            }
        }
    };
    let _ = tokio::time::timeout(UPLOAD_TIMEOUT, read).await;
}

async fn transcribe(State(app): State<App>, request: Request) -> Response {
    if !authorised(&app, request.headers()) {
        drain(request.into_body()).await;
        return failure(StatusCode::UNAUTHORIZED, "wrong or missing token");
    }
    // A place is taken before the upload is kept, so a crowd can't fill the memory.
    let Ok(place) = app.queue.clone().try_acquire_owned() else {
        drain(request.into_body()).await;
        // 503, not 429: on a server error Hams apps use the model on the device.
        return failure(StatusCode::SERVICE_UNAVAILABLE, "the speech server is busy");
    };
    let upload = async {
        let multipart = Multipart::from_request(request, &()).await.map_err(|e| format!("expected a multipart upload: {e}"))?;
        read_form(multipart).await
    };
    let form = match tokio::time::timeout(UPLOAD_TIMEOUT, upload).await {
        Ok(Ok(form)) => form,
        Ok(Err(message)) => return failure(StatusCode::BAD_REQUEST, message),
        Err(_) => return failure(StatusCode::REQUEST_TIMEOUT, "the upload took too long"),
    };
    let Ok(turn) = app.gate.clone().acquire_owned().await else { return failure(StatusCode::SERVICE_UNAVAILABLE, "shutting down") };
    let default_model = Arc::clone(&app.model);
    let stt = Arc::clone(&app.stt);
    let work = tokio::task::spawn_blocking(move || {
        // Held by the work itself: a client that hangs up doesn't stop the engine,
        // so it mustn't free its place either.
        let _held = (place, turn);
        run(stt.as_ref(), &default_model, form)
    });
    match work.await {
        Ok(Ok(answer)) => Json(answer).into_response(),
        Ok(Err((status, message))) => failure(status, message),
        Err(_) => failure(StatusCode::INTERNAL_SERVER_ERROR, "the engine stopped unexpectedly"),
    }
}

fn run(stt: &dyn Transcriber, default_model: &str, form: Form) -> Result<serde_json::Value, (StatusCode, String)> {
    let started = Instant::now();
    let audio = wav::decode(&form.file).map_err(|m| (StatusCode::BAD_REQUEST, m))?;
    let captured = dsp::prepare(&audio.samples, audio.rate);
    let seconds = audio.samples.len() as f32 / audio.rate.max(1) as f32;
    // A client may name a model it knows; only ones this server has are used.
    let model = if models::info(&form.model).is_some() && models::path_for(&form.model).is_some_and(|p| p.is_file()) {
        form.model.clone()
    } else {
        default_model.to_string()
    };
    let mut text = String::new();
    if captured.has_speech {
        let request = SttRequest {
            language: if form.language.is_empty() { "auto".into() } else { form.language.clone() },
            languages: form.languages.clone(),
            model: model.clone(),
            vocabulary: vocabulary(&form.prompt),
            quiet: captured.quiet,
            ..Default::default()
        };
        text = stt.transcribe(&captured.samples, &request).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        if stt::looks_invented(&text, captured.quiet) {
            tracing::info!("dropped invented text ({} chars)", text.chars().count());
            text.clear();
        }
    }
    let ms = started.elapsed().as_millis() as u64;
    tracing::info!("{seconds:.1}s of audio at {} Hz: speech {}, quiet {}, {} chars in {ms} ms", audio.rate, captured.has_speech, captured.quiet, text.len());
    Ok(json!({
        "text": text.trim(),
        "hams": { "speech": captured.has_speech, "quiet": captured.quiet, "seconds": seconds, "ms": ms, "model": model }
    }))
}

fn is_local(addr: &SocketAddr) -> bool {
    addr.ip().is_loopback()
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt().with_target(false).init();
    let mut listen = std::env::var("HAMS_SERVER_ADDR").unwrap_or_else(|_| "127.0.0.1:8787".into());
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--listen" => listen = args.next().unwrap_or_default(),
            "-h" | "--help" => {
                println!("hams-server [--listen ADDR]   env: HAMS_SERVER_TOKEN, HAMS_SERVER_MODEL (default small), HAMS_SERVER_ADDR");
                return;
            }
            other => {
                eprintln!("unknown option {other}");
                std::process::exit(2);
            }
        }
    }
    let addr: SocketAddr = listen.parse().unwrap_or_else(|_| {
        eprintln!("--listen needs an address like 127.0.0.1:8787");
        std::process::exit(2);
    });
    let token = std::env::var("HAMS_SERVER_TOKEN").ok().filter(|t| !t.is_empty());
    if token.is_none() && !is_local(&addr) {
        eprintln!("Refusing to listen on {addr} without HAMS_SERVER_TOKEN: anyone who found it could use your speech engine.");
        std::process::exit(2);
    }
    if token.as_deref().is_some_and(|t| t.len() < 16) {
        eprintln!("HAMS_SERVER_TOKEN is too short to be safe: use at least 16 characters (openssl rand -hex 24).");
        std::process::exit(2);
    }
    let model = std::env::var("HAMS_SERVER_MODEL").unwrap_or_else(|_| "small".into());
    match models::path_for(&model) {
        Some(path) if path.is_file() => tracing::info!("model {model}: {}", path.display()),
        _ => {
            eprintln!("Model \"{model}\" is not downloaded. Download it in the Hams app, or put its file in {}", hams_core::paths::models_dir().display());
            std::process::exit(2);
        }
    }
    let engine = Arc::new(stt::WhisperEngine::without_memory());
    engine.warm_up(&model);
    // Load the language detector and any language pack now, not on someone's first sentence.
    let mut packs: Vec<&str> = models::LANGUAGE_PACKS
        .iter()
        .chain(models::CONFORMER_PACKS)
        .map(|(code, _)| *code)
        .filter(|code| models::language_pack(code).is_some() || models::conformer_pack(code).is_some())
        .collect();
    packs.sort_unstable();
    packs.dedup();
    for language in packs.into_iter().chain(["auto"]) {
        let request = SttRequest { language: language.into(), model: model.clone(), ..Default::default() };
        if let Err(error) = engine.transcribe(&vec![0.0; 16_000], &request) {
            tracing::warn!("Warm-up for {language} failed: {error}");
        }
    }
    let app = App::new(engine, token, model);
    // Newer lists of invented phrases reach the engine without a rebuild.
    tokio::spawn(rules::keep_fresh(account::api_url(), None));
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap_or_else(|e| {
        eprintln!("can't listen on {addr}: {e}");
        std::process::exit(1);
    });
    tracing::info!("Hams speech server on http://{addr} ({})", if app.token.is_some() { "token required" } else { "no token: this computer only" });
    axum::serve(listener, router(app)).with_graceful_shutdown(async { let _ = tokio::signal::ctrl_c().await; }).await.ok();
}

#[cfg(test)]
mod tests {
    use super::*;
    use hams_core::error::AppResult;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Fake {
        heard: Mutex<Vec<(bool, usize)>>,
        say: Mutex<String>,
        /// A test holds this to keep the engine busy.
        busy: Mutex<()>,
    }
    impl Transcriber for Fake {
        fn transcribe(&self, samples: &[f32], request: &SttRequest) -> AppResult<String> {
            self.heard.lock().unwrap().push((request.quiet, samples.len()));
            let _busy = self.busy.lock().unwrap();
            Ok(self.say.lock().unwrap().clone())
        }
    }

    /// One second of a 220 Hz tone at `level`, with a half second of silence round it.
    fn tone(level: f32, rate: u32) -> Vec<f32> {
        let pad = vec![0.0; rate as usize / 2];
        let voice: Vec<f32> = (0..rate).map(|i| (i as f32 / rate as f32 * 220.0 * std::f32::consts::TAU).sin() * level * (1.0 + (i as f32 / 1500.0).sin())).collect();
        [pad.clone(), voice, pad].concat()
    }

    fn serve(token: Option<&str>, say: &str) -> (String, Arc<Fake>) {
        let (url, fake, _) = serve_app(token, say);
        (url, fake)
    }

    fn serve_app(token: Option<&str>, say: &str) -> (String, Arc<Fake>, App) {
        let fake = Arc::new(Fake::default());
        *fake.say.lock().unwrap() = say.into();
        let app = App::new(fake.clone(), token.map(String::from), "tiny".into());
        let handle = app.clone();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap().block_on(async move {
                axum::serve(tokio::net::TcpListener::from_std(listener).unwrap(), router(app)).await.unwrap();
            })
        });
        (format!("http://{address}"), fake, handle)
    }

    fn until(done: impl Fn() -> bool) {
        for _ in 0..500 {
            if done() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("timed out waiting");
    }

    fn post(url: &str, token: Option<&str>, samples: &[f32], rate: u32) -> reqwest::blocking::Response {
        let part = reqwest::blocking::multipart::Part::bytes(stt::remote::wav_bytes_at(samples, rate)).file_name("a.wav");
        let form = reqwest::blocking::multipart::Form::new().part("file", part).text("model", "whatever");
        let mut call = reqwest::blocking::Client::new().post(format!("{url}/v1/audio/transcriptions")).multipart(form);
        if let Some(t) = token {
            call = call.bearer_auth(t);
        }
        call.send().unwrap()
    }

    #[test]
    fn speech_is_cleaned_up_decoded_and_answered_in_the_openai_shape() {
        let (url, fake) = serve(Some("secret-secret-secret"), "hello there");
        let answer: serde_json::Value = post(&url, Some("secret-secret-secret"), &tone(0.3, 44_100), 44_100).json().unwrap();
        assert_eq!(answer["text"], "hello there");
        assert_eq!(answer["hams"]["speech"], true);
        // The engine got Whisper's 16 kHz audio, not the 44.1 kHz the client recorded.
        let (_, length) = fake.heard.lock().unwrap()[0];
        assert!((16_000..=32_000).contains(&length), "{length}");
    }

    #[test]
    fn a_quiet_voice_is_flagged_and_boosted_before_the_decoder_sees_it() {
        let (url, fake) = serve(None, "soft words");
        let answer: serde_json::Value = post(&url, None, &tone(0.002, 16_000), 16_000).json().unwrap();
        assert_eq!(answer["text"], "soft words");
        assert_eq!(answer["hams"]["quiet"], true);
        assert!(fake.heard.lock().unwrap()[0].0, "the decoder must be told the audio was quiet");
    }

    #[test]
    fn silence_never_reaches_the_decoder_and_made_up_text_is_dropped() {
        let (url, fake) = serve(None, "Okay. Okay. Okay.");
        let answer: serde_json::Value = post(&url, None, &vec![0.0; 32_000], 16_000).json().unwrap();
        assert_eq!(answer["text"], "");
        assert!(fake.heard.lock().unwrap().is_empty());
        let answer: serde_json::Value = post(&url, None, &tone(0.3, 16_000), 16_000).json().unwrap();
        assert_eq!(answer["text"], "", "a repetition loop is not dictation");
    }

    #[test]
    fn a_token_is_required_and_checked() {
        let (url, fake) = serve(Some("secret-secret-secret"), "x");
        assert_eq!(post(&url, None, &tone(0.3, 16_000), 16_000).status(), 401);
        assert_eq!(post(&url, Some("wrong-wrong-wrong-wrong"), &tone(0.3, 16_000), 16_000).status(), 401);
        assert!(fake.heard.lock().unwrap().is_empty());
        let client = reqwest::blocking::Client::new();
        assert_eq!(client.get(format!("{url}/v1/hams")).send().unwrap().status(), 401);
        let info: serde_json::Value = client.get(format!("{url}/v1/hams")).bearer_auth("secret-secret-secret").send().unwrap().json().unwrap();
        assert_eq!(info["accepts_raw"], true);
        assert!(info["packs"].is_array(), "the server lists the language packs it has");
        // The test page and health check are public; they carry no audio or secrets.
        assert_eq!(client.get(format!("{url}/health")).send().unwrap().status(), 200);
    }

    #[test]
    fn bad_uploads_are_explained() {
        let (url, _) = serve(None, "x");
        let client = reqwest::blocking::Client::new();
        let part = reqwest::blocking::multipart::Part::bytes(b"not audio".to_vec()).file_name("a.wav");
        let response = client.post(format!("{url}/v1/audio/transcriptions")).multipart(reqwest::blocking::multipart::Form::new().part("file", part)).send().unwrap();
        assert_eq!(response.status(), 400);
        assert!(response.text().unwrap().contains("not a WAV"));
    }

    #[test]
    fn a_crowd_gets_503_so_the_apps_use_their_own_model() {
        let (url, fake, app) = serve_app(None, "words");
        let busy = fake.busy.lock().unwrap();
        let waiting: Vec<_> = (0..MAX_PENDING)
            .map(|_| {
                let url = url.clone();
                std::thread::spawn(move || post(&url, None, &tone(0.3, 16_000), 16_000).status().as_u16())
            })
            .collect();
        until(|| app.queue.available_permits() == 0);
        let turned_away = post(&url, None, &tone(0.3, 16_000), 16_000);
        assert_eq!(turned_away.status(), 503);
        drop(busy);
        for request in waiting {
            assert_eq!(request.join().unwrap(), 200);
        }
        assert_eq!(app.queue.available_permits(), MAX_PENDING);
    }

    #[test]
    fn a_client_that_hangs_up_does_not_free_the_engine_early() {
        let (url, fake, app) = serve_app(None, "words");
        let busy = fake.busy.lock().unwrap();
        let part = reqwest::blocking::multipart::Part::bytes(stt::remote::wav_bytes_at(&tone(0.3, 16_000), 16_000)).file_name("a.wav");
        let gone = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_millis(500))
            .build()
            .unwrap()
            .post(format!("{url}/v1/audio/transcriptions"))
            .multipart(reqwest::blocking::multipart::Form::new().part("file", part))
            .send();
        assert!(gone.is_err(), "the client gave up");
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert_eq!(app.gate.available_permits(), 0, "the engine is still working for it");
        drop(busy);
        until(|| app.gate.available_permits() == 1 && app.queue.available_permits() == MAX_PENDING);
    }

    #[test]
    fn the_compare_is_exact() {
        assert!(same("abc", "abc") && !same("abc", "abd") && !same("abc", "abcd") && !same("", "a"));
        assert_eq!(vocabulary("Hams, Tauri."), vec!["Hams", "Tauri"]);
        assert_eq!(known_languages("ml, en,xx,,ar"), vec!["ml", "en", "ar"]);
    }
}
