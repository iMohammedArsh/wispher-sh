//! The Hams speech engine as a server.
//!
//! `POST /v1/audio/transcriptions` takes any WAV (the OpenAI shape), runs Hams' own
//! clean-up for quiet voices, decodes it with Whisper, drops text Whisper made up
//! from noise and answers `{"text": …}`. Hams apps (Mac, Android) send the recording
//! untouched, so every improvement made here reaches them without an app update.
//!
//!   HAMS_SERVER_TOKEN=… HAMS_SERVER_MODEL=large-v3-turbo hams-server [--listen 127.0.0.1:8787]
//!
//! `POST /v1/chat/completions` is Hams cloud polish: one system and one user message, passed to a
//! model on this computer through Ollama (`HAMS_SERVER_LLM_MODEL`; without it the answer is 503
//! and the cloud Worker uses its own backup). Same token, its own small queue, no text logged.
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
use hams_core::llm::LlmClient;
use hams_core::settings::{AiProvider, AiSettings};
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

/// A polish request: one system and one user message, the same limits as the cloud Worker's.
const MAX_POLISH_BODY: usize = 64 * 1024;
const MAX_POLISH_SYSTEM: usize = 8_000;
const MAX_POLISH_USER: usize = 12_000;
/// One being polished and three waiting.
const MAX_POLISH_PENDING: usize = 4;
/// A small model on a Mac can take a while on a long dictation.
const POLISH_TIMEOUT_MS: u64 = 40_000;

/// The model that polishes for Hams cloud. Polishing has its own queue so it never waits
/// behind a long transcription (or the other way round).
struct Polish {
    llm: Arc<LlmClient>,
    gate: Arc<Semaphore>,
    queue: Arc<Semaphore>,
}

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
    /// Cloud polish, when `HAMS_SERVER_LLM_MODEL` is set.
    polish: Option<Arc<Polish>>,
}

impl App {
    fn new(stt: Arc<dyn Transcriber>, token: Option<String>, model: String) -> Self {
        Self {
            stt,
            token: token.map(Arc::new),
            model: Arc::new(model),
            gate: Arc::new(Semaphore::new(1)),
            queue: Arc::new(Semaphore::new(MAX_PENDING)),
            polish: None,
        }
    }

    /// Answers `/v1/chat/completions` with this model (an Ollama-compatible address).
    fn with_polish(mut self, model: String, base_url: String) -> Self {
        let settings = AiSettings { provider: AiProvider::Ollama, model, base_url, timeout_ms: POLISH_TIMEOUT_MS, ..AiSettings::default() };
        self.polish = Some(Arc::new(Polish {
            llm: Arc::new(LlmClient::new(settings, None)),
            gate: Arc::new(Semaphore::new(1)),
            queue: Arc::new(Semaphore::new(MAX_POLISH_PENDING)),
        }));
        self
    }
}

fn router(app: App) -> Router {
    Router::new()
        .route("/", get(|| async { Html(PAGE) }))
        .route("/health", get(|| async { "ok" }))
        .route("/v1/hams", get(info))
        .route("/v1/audio/transcriptions", post(transcribe))
        .layer(DefaultBodyLimit::max(MAX_UPLOAD))
        // Added after the layer above, so the larger upload limit doesn't apply to it.
        .route("/v1/chat/completions", post(complete).layer(DefaultBodyLimit::max(MAX_POLISH_BODY)))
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
        "polish": app.polish.is_some(),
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

/// The system and user text of a polish request, or `None` when it is anything but exactly those.
fn polish_messages(body: &[u8]) -> Option<(String, String)> {
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    let [system, user] = value.get("messages")?.as_array()?.as_slice() else { return None };
    let text = |message: &serde_json::Value, role: &str, max: usize| {
        let content = message.get("content")?.as_str()?;
        (message.get("role")?.as_str()? == role && !content.trim().is_empty() && content.chars().count() <= max).then(|| content.to_string())
    };
    Some((text(system, "system", MAX_POLISH_SYSTEM)?, text(user, "user", MAX_POLISH_USER)?))
}

/// Hams cloud polish. The words are never logged, only how many there were.
async fn complete(State(app): State<App>, request: Request) -> Response {
    if !authorised(&app, request.headers()) {
        drain(request.into_body()).await;
        return failure(StatusCode::UNAUTHORIZED, "wrong or missing token");
    }
    let Some(polish) = app.polish.clone() else {
        drain(request.into_body()).await;
        // 503 so the cloud Worker uses its backup.
        return failure(StatusCode::SERVICE_UNAVAILABLE, "this server has no polish model set up");
    };
    let Ok(place) = polish.queue.clone().try_acquire_owned() else {
        drain(request.into_body()).await;
        return failure(StatusCode::SERVICE_UNAVAILABLE, "the polish model is busy");
    };
    let body = match tokio::time::timeout(UPLOAD_TIMEOUT, axum::body::to_bytes(request.into_body(), MAX_POLISH_BODY)).await {
        Ok(Ok(body)) => body,
        Ok(Err(_)) => return failure(StatusCode::PAYLOAD_TOO_LARGE, "the request was too large or couldn't be read"),
        Err(_) => return failure(StatusCode::REQUEST_TIMEOUT, "the upload took too long"),
    };
    let Some((system, user)) = polish_messages(&body) else {
        return failure(StatusCode::BAD_REQUEST, "expected one system and one user message");
    };
    let Ok(turn) = polish.gate.clone().acquire_owned().await else { return failure(StatusCode::SERVICE_UNAVAILABLE, "shutting down") };
    let (llm, started, chars_in) = (Arc::clone(&polish.llm), Instant::now(), user.chars().count());
    // The model keeps working for a client that hangs up, so the work holds the places, not this request.
    let work = tokio::spawn(async move {
        let _held = (place, turn);
        llm.chat(system, user).await
    });
    match work.await {
        Ok(Ok(text)) => {
            tracing::info!("polish: {chars_in} chars in, {} out, {} ms", text.chars().count(), started.elapsed().as_millis());
            Json(json!({ "choices": [{ "message": { "role": "assistant", "content": text } }] })).into_response()
        }
        Ok(Err(_)) => {
            // The error can quote what the model was sent, so it isn't printed.
            tracing::warn!("polish model failed after {} ms", started.elapsed().as_millis());
            failure(StatusCode::SERVICE_UNAVAILABLE, "the polish model didn't answer")
        }
        Err(_) => failure(StatusCode::INTERNAL_SERVER_ERROR, "the polish engine stopped unexpectedly"),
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
                println!("  Hams cloud polish (off without a model): HAMS_SERVER_LLM_MODEL (an Ollama model, e.g. qwen2.5:3b),");
                println!("  HAMS_SERVER_LLM_URL (default http://127.0.0.1:11434/v1). Ollama needs OLLAMA_CONTEXT_LENGTH=8192 or more.");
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
    let mut app = App::new(engine, token, model);
    if let Some(llm) = std::env::var("HAMS_SERVER_LLM_MODEL").ok().filter(|m| !m.trim().is_empty()) {
        let url = std::env::var("HAMS_SERVER_LLM_URL").unwrap_or_default();
        tracing::info!("Hams cloud polish: model {llm}");
        app = app.with_polish(llm.trim().to_string(), url);
    }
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

    // ---- Hams cloud polish ----

    /// A model server like Ollama's: keeps every request body, and answers with `status` and `body`
    /// once `hold` can be locked (a test holds it to keep the model busy).
    struct FakeLlm {
        bodies: Mutex<Vec<String>>,
        hold: Mutex<()>,
    }

    fn fake_llm(status: u16, body: &str) -> (String, Arc<FakeLlm>) {
        use std::io::{Read, Write};
        let fake = Arc::new(FakeLlm { bodies: Mutex::new(vec![]), hold: Mutex::new(()) });
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let (kept, body) = (Arc::clone(&fake), body.to_string());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let (kept, body, mut stream) = (Arc::clone(&kept), body.clone(), stream.unwrap());
                std::thread::spawn(move || {
                    let mut data = Vec::new();
                    let mut buf = [0u8; 4096];
                    let sent = loop {
                        let n = stream.read(&mut buf).unwrap_or(0);
                        data.extend_from_slice(&buf[..n]);
                        let text = String::from_utf8_lossy(&data).into_owned();
                        if let Some(end) = text.find("\r\n\r\n") {
                            let length = text[..end].to_lowercase().split("content-length:").nth(1).and_then(|v| v.lines().next()).and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(0);
                            if data.len() >= end + 4 + length || n == 0 {
                                break text[end + 4..].to_string();
                            }
                        } else if n == 0 {
                            break String::new();
                        }
                    };
                    kept.bodies.lock().unwrap().push(sent);
                    let _held = kept.hold.lock().unwrap();
                    let _ = write!(stream, "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
                });
            }
        });
        (url, fake)
    }

    fn serve_polish(token: Option<&str>, llm_url: Option<&str>) -> (String, App) {
        let mut app = App::new(Arc::new(Fake::default()), token.map(String::from), "tiny".into());
        if let Some(url) = llm_url {
            app = app.with_polish("test-model".into(), url.into());
        }
        let (handle, listener) = (app.clone(), std::net::TcpListener::bind("127.0.0.1:0").unwrap());
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap().block_on(async move {
                axum::serve(tokio::net::TcpListener::from_std(listener).unwrap(), router(app)).await.unwrap();
            })
        });
        (format!("http://{address}"), handle)
    }

    fn polish_body(user: &str) -> serde_json::Value {
        json!({ "model": "hams", "messages": [{ "role": "system", "content": "Clean up the dictation." }, { "role": "user", "content": user }] })
    }

    fn ask(url: &str, token: Option<&str>, body: &serde_json::Value) -> reqwest::blocking::Response {
        let mut call = reqwest::blocking::Client::new().post(format!("{url}/v1/chat/completions")).json(body);
        if let Some(t) = token {
            call = call.bearer_auth(t);
        }
        call.send().unwrap()
    }

    const ANSWER: &str = r#"{"choices":[{"message":{"content":"Hello there."}}]}"#;

    #[test]
    fn polish_is_answered_in_the_openai_shape_by_the_model() {
        let (llm, fake) = fake_llm(200, ANSWER);
        let (url, _) = serve_polish(Some("secret-secret-secret"), Some(&llm));
        let answer: serde_json::Value = ask(&url, Some("secret-secret-secret"), &polish_body("um hello there")).json().unwrap();
        assert_eq!(answer["choices"][0]["message"]["content"], "Hello there.");
        let sent: serde_json::Value = serde_json::from_str(&fake.bodies.lock().unwrap()[0]).unwrap();
        assert_eq!(sent["model"], "test-model", "the server's model, not the caller's");
        assert_eq!(sent["messages"][1]["content"], "um hello there");
    }

    #[test]
    fn polish_needs_the_token_and_the_model_never_hears_a_stranger() {
        let (llm, fake) = fake_llm(200, ANSWER);
        let (url, _) = serve_polish(Some("secret-secret-secret"), Some(&llm));
        assert_eq!(ask(&url, None, &polish_body("x")).status(), 401);
        assert_eq!(ask(&url, Some("wrong-wrong-wrong-wrong"), &polish_body("x")).status(), 401);
        assert!(fake.bodies.lock().unwrap().is_empty());
    }

    #[test]
    fn without_a_model_polish_is_a_503_so_the_cloud_uses_its_backup() {
        let (url, _) = serve_polish(None, None);
        assert_eq!(ask(&url, None, &polish_body("x")).status(), 503);
        let client = reqwest::blocking::Client::new();
        let info: serde_json::Value = client.get(format!("{url}/v1/hams")).send().unwrap().json().unwrap();
        assert_eq!(info["polish"], false);
        let (llm, _) = fake_llm(200, ANSWER);
        let (url, _) = serve_polish(None, Some(&llm));
        let info: serde_json::Value = client.get(format!("{url}/v1/hams")).send().unwrap().json().unwrap();
        assert_eq!(info["polish"], true);
    }

    #[test]
    fn only_one_system_and_one_user_message_are_taken() {
        let (llm, fake) = fake_llm(200, ANSWER);
        let (url, _) = serve_polish(None, Some(&llm));
        let system = json!({ "role": "system", "content": "s" });
        let user = json!({ "role": "user", "content": "u" });
        for body in [
            json!({ "messages": [user] }),
            json!({ "messages": [system, user, user] }),
            json!({ "messages": [user, system] }),
            json!({ "messages": [system, { "role": "user", "content": ["u"] }] }),
            json!({ "messages": [system, { "role": "user", "content": " " }] }),
            json!({ "messages": [system, { "role": "user", "content": "u".repeat(12_001) }] }),
            json!({ "messages": "hello" }),
            json!({}),
        ] {
            assert_eq!(ask(&url, None, &body).status(), 400, "{body}");
        }
        let garbage = reqwest::blocking::Client::new().post(format!("{url}/v1/chat/completions")).body(vec![0xff, 0xfe, 0x00]).send().unwrap();
        assert_eq!(garbage.status(), 400);
        let huge = reqwest::blocking::Client::new().post(format!("{url}/v1/chat/completions")).body(vec![b'a'; MAX_POLISH_BODY + 1]).send().unwrap();
        assert_eq!(huge.status(), 413);
        assert!(fake.bodies.lock().unwrap().is_empty());
    }

    #[test]
    fn a_failing_model_is_a_503_that_does_not_repeat_what_was_said() {
        let (llm, _) = fake_llm(500, r#"{"error":{"message":"bad input: my password is hunter2"}}"#);
        let (url, _) = serve_polish(None, Some(&llm));
        let response = ask(&url, None, &polish_body("my password is hunter2"));
        assert_eq!(response.status(), 503);
        assert!(!response.text().unwrap().contains("hunter2"));
    }

    #[test]
    fn a_crowd_of_polishes_gets_503_and_keeps_its_places() {
        let (llm, fake) = fake_llm(200, ANSWER);
        let (url, app) = serve_polish(None, Some(&llm));
        let busy = fake.hold.lock().unwrap();
        let waiting: Vec<_> = (0..MAX_POLISH_PENDING)
            .map(|_| {
                let url = url.clone();
                std::thread::spawn(move || ask(&url, None, &polish_body("x")).status().as_u16())
            })
            .collect();
        let queue = Arc::clone(&app.polish.as_ref().unwrap().queue);
        until(|| queue.available_permits() == 0);
        assert_eq!(ask(&url, None, &polish_body("x")).status(), 503);
        drop(busy);
        for request in waiting {
            assert_eq!(request.join().unwrap(), 200);
        }
        until(|| queue.available_permits() == MAX_POLISH_PENDING);
    }

    #[test]
    fn the_compare_is_exact() {
        assert!(same("abc", "abc") && !same("abc", "abd") && !same("abc", "abcd") && !same("", "a"));
        assert_eq!(vocabulary("Hams, Tauri."), vec!["Hams", "Tauri"]);
        assert_eq!(known_languages("ml, en,xx,,ar"), vec!["ml", "en", "ar"]);
    }
}
