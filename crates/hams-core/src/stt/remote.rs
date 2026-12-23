//! A speech engine that runs on another machine: your own server, or any service that
//! speaks the OpenAI transcription API (`POST …/audio/transcriptions`, multipart).
//! whisper.cpp's `whisper-server`, faster-whisper-server/speaches, Groq and OpenAI all do.
//!
//! This is opt-in: the audio leaves the computer only when the user picks this engine.
//! The connection is held to a few rules so a typo can't send a voice over plain HTTP
//! to the internet: HTTPS, except for this computer, the home or office network, and
//! Tailscale-style addresses; no password inside the URL; the token goes in a header
//! and is kept in the OS keychain, never in settings.

use std::net::IpAddr;
use std::time::{Duration, Instant};

use reqwest::blocking::{multipart, Client};
use reqwest::Url;

use super::{sanitize, vocabulary_prompt, CancelFn, SttRequest, Transcriber};
use crate::error::{AppError, AppResult};

/// Keychain account for the server token (next to the AI providers' accounts).
pub const TOKEN_ACCOUNT: &str = "stt-remote";

pub struct RemoteConfig {
    pub url: String,
    pub token: Option<String>,
    /// What to put in the `model` field: servers that host one model ignore it,
    /// Groq and OpenAI need a real name.
    pub model: String,
    pub timeout: Duration,
}

/// What `GET /v1/hams` said.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ServerInfo {
    /// It is a Hams server (other servers answer 404).
    pub hams: bool,
    /// Languages it has a dedicated model for.
    pub packs: Vec<String>,
}

/// A server that's been reached.
#[derive(Debug, Clone)]
pub struct Probe {
    pub millis: u64,
    pub endpoint: String,
}

/// Why a request failed, so the caller can tell "the server is down" (fall back to
/// the local model) from "the token is wrong" (tell the user, don't hide it).
#[derive(Debug)]
pub struct RemoteError {
    pub message: String,
    pub unreachable: bool,
    /// The HTTP status, when the server answered at all.
    pub status: Option<u16>,
    /// The server's own words (`error.message` in its answer).
    pub detail: Option<String>,
}

impl RemoteError {
    /// The server said no (a limit, a token, a sign-in, an address), so the same request
    /// would be answered the same way. A dropped connection or a server fault is not this.
    pub fn is_refusal(&self) -> bool {
        self.status.is_some_and(|code| (400..500).contains(&code) && code != 408)
    }
}

impl From<RemoteError> for AppError {
    fn from(e: RemoteError) -> Self {
        if e.is_refusal() { AppError::Refused(e.message) } else { AppError::Transcription(e.message) }
    }
}

fn refused(message: impl Into<String>) -> RemoteError {
    RemoteError { message: message.into(), unreachable: false, status: None, detail: None }
}

/// The full transcription URL for what the user typed, or why it isn't acceptable.
/// `https://host/v1` and `https://host` get `/audio/transcriptions` (and `/v1`) added;
/// a URL that already ends in `/transcriptions` or `/inference` is used as it is.
pub fn endpoint(input: &str) -> Result<String, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("Enter the server's address.".into());
    }
    let url = Url::parse(input).map_err(|_| "That isn't a web address. Start it with https://".to_string())?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Don't put a password in the address. Use the token field.".into());
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err("The address shouldn't have a ? or # part.".into());
    }
    let host = url.host_str().ok_or_else(|| "The address has no host name.".to_string())?;
    match url.scheme() {
        "https" => {}
        "http" if is_private_host(host) => {}
        "http" => {
            return Err("Use https:// unless the server is on this computer or your own network. Plain http would send your voice across the internet unprotected.".into());
        }
        _ => return Err("The address must start with https://".into()),
    }
    let path = url.path().trim_end_matches('/');
    let full = if path.ends_with("/transcriptions") || path.ends_with("/inference") {
        path.to_string()
    } else if path.ends_with("/v1") || path.ends_with("/openai/v1") {
        format!("{path}/audio/transcriptions")
    } else {
        format!("{path}/v1/audio/transcriptions")
    };
    let mut out = url.clone();
    out.set_path(&full);
    Ok(out.to_string())
}

/// Whether what is sent to `url` can't be read on the way: https, or plain http
/// that never leaves this computer or your own network. Also used for the AI server.
pub(crate) fn protected(url: &Url) -> bool {
    match url.scheme() {
        "https" => true,
        "http" => url.host_str().is_some_and(is_private_host),
        _ => false,
    }
}

/// This computer, a home/office network, or a Tailscale address.
fn is_private_host(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if host.eq_ignore_ascii_case("localhost") || host.to_ascii_lowercase().ends_with(".local") {
        return true;
    }
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => {
            let o = ip.octets();
            ip.is_loopback() || ip.is_private() || ip.is_link_local() || (o[0] == 100 && (64..128).contains(&o[1]))
        }
        Ok(IpAddr::V6(ip)) => ip.is_loopback() || (ip.segments()[0] & 0xfe00) == 0xfc00,
        Err(_) => false,
    }
}

/// 16 kHz mono 16-bit WAV, the format every Whisper server accepts.
pub fn wav_bytes(samples: &[f32]) -> Vec<u8> {
    wav_bytes_at(samples, 16_000)
}

/// Mono 16-bit WAV at any sample rate.
pub fn wav_bytes_at(samples: &[f32], rate: u32) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes());
    }
    out
}

pub struct RemoteEngine {
    config: RemoteConfig,
    client: Client,
    /// Does the server do its own audio clean-up (a Hams server)? Learned once.
    raw_ok: parking_lot::Mutex<Option<bool>>,
    /// Hams cloud: it reads the list of languages even when it can't say what it is right
    /// now (the Hams server is away and the backup will answer).
    takes_languages: bool,
}

impl RemoteEngine {
    pub fn new(config: RemoteConfig) -> AppResult<Self> {
        endpoint(&config.url).map_err(AppError::Settings)?;
        let client = Client::builder()
            .timeout(config.timeout)
            .connect_timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none()) // a redirect could move the token to another host
            .user_agent(concat!("Hams/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| AppError::Transcription(format!("could not start the network client: {e}")))?;
        Ok(Self { config, client, raw_ok: parking_lot::Mutex::new(None), takes_languages: false })
    }

    pub fn taking_languages(mut self, yes: bool) -> Self {
        self.takes_languages = yes;
        self
    }

    /// A Hams server (`/v1/hams`) cleans up the audio itself, so it wants the
    /// recording untouched: then its improvements reach every client without an app
    /// update. Any other server gets the already cleaned-up audio. The answer is
    /// remembered once the server has given a definite one.
    fn accepts_raw(&self, url: &str) -> bool {
        if let Some(known) = *self.raw_ok.lock() {
            return known;
        }
        let Ok(info) = Url::parse(url).and_then(|u| u.join("/v1/hams")) else { return false };
        let mut call = self.client.get(info).timeout(Duration::from_secs(4));
        if let Some(token) = self.config.token.as_deref().filter(|t| !t.is_empty()) {
            call = call.bearer_auth(token);
        }
        let Ok(response) = call.send() else { return false };
        let status = response.status();
        let accepts = status.is_success()
            && response
                .json::<serde_json::Value>()
                .ok()
                .is_some_and(|j| j.get("hams_server").and_then(|v| v.as_bool()) == Some(true) && j.get("accepts_raw").and_then(|v| v.as_bool()) == Some(true));
        // A refused token or a hiccup says nothing about what the server is.
        if status.is_success() || status.as_u16() == 404 {
            *self.raw_ok.lock() = Some(accepts);
        }
        accepts
    }

    /// Ask the server what it is and which language packs it has (`GET /v1/hams`). Always asks,
    /// never uses the remembered answer: this is what the Speech check shows.
    pub fn server_info(&self) -> Result<ServerInfo, RemoteError> {
        let url = endpoint(&self.config.url).map_err(refused)?;
        let info = Url::parse(&url).and_then(|u| u.join("/v1/hams")).map_err(|e| refused(e.to_string()))?;
        let mut call = self.client.get(info).timeout(Duration::from_secs(5));
        if let Some(token) = self.config.token.as_deref().filter(|t| !t.is_empty()) {
            call = call.bearer_auth(token);
        }
        let response = call.send().map_err(|e| RemoteError {
            message: format!("Can't reach the speech server: {}", e.without_url()),
            unreachable: true,
            status: None,
            detail: None,
        })?;
        let status = response.status();
        if status.as_u16() == 401 || status.as_u16() == 403 {
            return Err(RemoteError { message: "The speech server refused the token.".into(), unreachable: false, status: Some(status.as_u16()), detail: None });
        }
        if status.is_server_error() {
            return Err(RemoteError { message: "The speech server isn't answering.".into(), unreachable: true, status: Some(status.as_u16()), detail: None });
        }
        let json: serde_json::Value = if status.is_success() { response.json().unwrap_or_default() } else { serde_json::Value::Null };
        let packs = json
            .get("packs")
            .and_then(|p| p.as_array())
            .map(|a| a.iter().filter_map(|c| c.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        Ok(ServerInfo { hams: json.get("hams_server").and_then(|v| v.as_bool()) == Some(true), packs })
    }

    /// Is this a Hams server, which wants the untouched recording and decides for itself
    /// whether anyone spoke? (May ask the server once; remembered after that.)
    pub fn is_hams_server(&self) -> bool {
        endpoint(&self.config.url).is_ok_and(|url| self.accepts_raw(&url))
    }

    pub fn request(&self, samples: &[f32], request: &SttRequest) -> Result<String, RemoteError> {
        let url = endpoint(&self.config.url).map_err(refused)?;
        let raw = request.raw.as_ref().filter(|_| self.accepts_raw(&url));
        let audio = match raw {
            Some(raw) => wav_bytes_at(&crate::audio::dsp::resample(&raw.samples, raw.rate, 16_000), 16_000),
            None => wav_bytes(samples),
        };
        let language = match (request.language.as_str(), request.languages.as_slice()) {
            ("auto" | "", [only]) => Some(only.clone()),
            ("auto" | "", _) => None,
            (code, _) => Some(code.to_string()),
        };
        let prompt = vocabulary_prompt(&request.vocabulary);
        let file = multipart::Part::bytes(audio)
            .file_name("audio.wav")
            .mime_str("audio/wav")
            .map_err(|e| refused(e.to_string()))?;
        let mut form = multipart::Form::new()
            .part("file", file)
            .text("model", self.config.model.clone())
            .text("response_format", "json")
            .text("temperature", "0");
        if raw.is_some() {
            form = form.text("hams_raw", "1");
        }
        // A Hams server picks among the languages the user speaks. Other servers don't
        // know the field.
        if language.is_none() && !request.languages.is_empty() && (self.takes_languages || self.accepts_raw(&url)) {
            form = form.text("languages", request.languages.join(","));
        }
        if let Some(language) = language {
            form = form.text("language", language);
        }
        if !prompt.is_empty() {
            form = form.text("prompt", prompt);
        }
        let mut call = self.client.post(&url).multipart(form);
        if let Some(token) = self.config.token.as_deref().filter(|t| !t.is_empty()) {
            call = call.bearer_auth(token);
        }
        let response = call.send().map_err(|e| {
            let unreachable = e.is_connect() || e.is_timeout();
            let message = if e.is_timeout() {
                "The speech server took too long to answer.".to_string()
            } else if e.is_connect() {
                format!("Can't reach the speech server at {}.", host_of(&url))
            } else {
                format!("The speech server connection failed: {e}")
            };
            RemoteError { message, unreachable, status: None, detail: None }
        })?;
        let status = response.status();
        let body = response.text().unwrap_or_default();
        if !status.is_success() {
            let unreachable = status.is_server_error();
            let message = match status.as_u16() {
                401 | 403 => "The speech server refused the token. Check it in Settings → Speech.".to_string(),
                404 => format!("The speech server has no transcription endpoint at {url}. Check the address."),
                code => format!("The speech server answered {code}: {}", snippet(&body)),
            };
            let detail = serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|j| j.pointer("/error/message").and_then(|m| m.as_str()).map(str::to_string));
            return Err(RemoteError { message, unreachable, status: Some(status.as_u16()), detail });
        }
        let json: serde_json::Value = serde_json::from_str(&body)
            .map_err(|_| refused(format!("The speech server didn't answer with JSON: {}", snippet(&body))))?;
        let text = json
            .get("text")
            .and_then(|t| t.as_str())
            .ok_or_else(|| refused("The speech server's answer has no \"text\"."))?;
        Ok(sanitize(text))
    }
}

fn host_of(url: &str) -> String {
    Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_else(|| url.to_string())
}

fn snippet(body: &str) -> String {
    let flat = body.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > 160 { format!("{}…", flat.chars().take(160).collect::<String>()) } else { flat }
}

impl Transcriber for RemoteEngine {
    fn transcribe(&self, samples: &[f32], request: &SttRequest) -> AppResult<String> {
        Ok(self.request(samples, request)?)
    }

    /// Only the live preview asks for a cancellable pass, and it re-sends the last 20
    /// seconds every second. That's too much audio to upload, so it's off here.
    fn transcribe_cancellable(&self, _: &[f32], _: &SttRequest, _: &CancelFn) -> AppResult<String> {
        Err(AppError::Transcription("live preview isn't available with a hosted speech engine".into()))
    }

    fn can_preview(&self, _: &SttRequest) -> bool {
        false
    }

    fn resolve_language(&self, _: &[f32], request: &SttRequest) -> String {
        match request.languages.as_slice() {
            [only] if request.language == "auto" => only.clone(),
            _ => request.language.clone(),
        }
    }
}

/// Send one second of silence and report how long the server took. It proves the
/// address, the token and the API shape without sending anything of yours.
pub fn probe(config: RemoteConfig) -> Result<Probe, RemoteError> {
    let endpoint_url = endpoint(&config.url).map_err(refused)?;
    let engine = RemoteEngine::new(config).map_err(|e| refused(e.to_string()))?;
    let request = SttRequest { language: "en".into(), ..Default::default() };
    let started = Instant::now();
    engine.request(&vec![0.0; 16_000], &request)?;
    Ok(Probe { millis: started.elapsed().as_millis() as u64, endpoint: endpoint_url })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;

    #[test]
    fn addresses_are_completed_and_checked() {
        let ok = |s: &str| endpoint(s).unwrap();
        assert_eq!(ok("https://stt.example.com"), "https://stt.example.com/v1/audio/transcriptions");
        assert_eq!(ok("https://stt.example.com/"), "https://stt.example.com/v1/audio/transcriptions");
        assert_eq!(ok("https://api.groq.com/openai/v1"), "https://api.groq.com/openai/v1/audio/transcriptions");
        assert_eq!(ok("https://host/v1/audio/transcriptions"), "https://host/v1/audio/transcriptions");
        assert_eq!(ok("http://127.0.0.1:8080/inference"), "http://127.0.0.1:8080/inference");
        assert_eq!(ok("http://192.168.1.20:8080"), "http://192.168.1.20:8080/v1/audio/transcriptions");
        assert_eq!(ok("http://100.101.102.103:9000"), "http://100.101.102.103:9000/v1/audio/transcriptions");
        assert_eq!(ok("http://studio.local:9000"), "http://studio.local:9000/v1/audio/transcriptions");
    }

    #[test]
    fn plain_http_to_the_internet_is_refused() {
        for bad in ["http://stt.example.com", "http://8.8.8.8", "http://172.32.0.1", "ftp://host", "stt.example.com", "", "   "] {
            assert!(endpoint(bad).is_err(), "{bad:?} should be refused");
        }
        assert!(endpoint("https://user:pass@host").is_err(), "no password in the address");
        assert!(endpoint("https://host/?key=1").is_err(), "no query");
    }

    #[test]
    fn the_wav_header_is_right() {
        let wav = wav_bytes(&[0.0, 1.0, -1.0, 2.0]);
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(wav.len(), 44 + 8);
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 8);
        assert_eq!(i16::from_le_bytes(wav[46..48].try_into().unwrap()), 32767);
        assert_eq!(i16::from_le_bytes(wav[48..50].try_into().unwrap()), -32767);
        assert_eq!(i16::from_le_bytes(wav[50..52].try_into().unwrap()), 32767, "clipped, not wrapped");
    }

    /// A one-request HTTP server: sends back `status` and `body`, hands the request to the test.
    fn serve(status: &str, body: &str) -> (String, mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (tx, rx) = mpsc::channel();
        let (status, body) = (status.to_string(), body.to_string());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut seen = Vec::new();
            let mut buf = [0u8; 8192];
            let mut expected = None;
            loop {
                let n = stream.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                seen.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&seen).to_string();
                if let Some(split) = text.find("\r\n\r\n") {
                    let length = text[..split]
                        .lines()
                        .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap()))
                        .unwrap_or(0);
                    let total = *expected.get_or_insert(split + 4 + length);
                    if seen.len() >= total {
                        break;
                    }
                }
            }
            let reply = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            stream.write_all(reply.as_bytes()).unwrap();
            let _ = tx.send(String::from_utf8_lossy(&seen).to_string());
        });
        (format!("http://{address}"), rx)
    }

    /// A server that answers a few requests in turn, picking the reply by the path asked for.
    fn serve_paths(replies: Vec<(&'static str, &'static str, &'static str)>) -> (String, mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut seen = Vec::new();
                let mut buf = [0u8; 65536];
                let mut expected = None;
                loop {
                    let n = stream.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    seen.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&seen).to_string();
                    if let Some(split) = text.find("\r\n\r\n") {
                        let length = text[..split]
                            .lines()
                            .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap()))
                            .unwrap_or(0);
                        if seen.len() >= *expected.get_or_insert(split + 4 + length) {
                            break;
                        }
                    }
                }
                let request = String::from_utf8_lossy(&seen).to_string();
                let line = request.lines().next().unwrap_or_default().to_string();
                let (status, body) = replies.iter().find(|(path, _, _)| line.contains(path)).map(|(_, s, b)| (*s, *b)).unwrap_or(("404 Not Found", "{}"));
                let reply = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                let _ = stream.write_all(reply.as_bytes());
                let _ = tx.send(request);
            }
        });
        (format!("http://{address}"), rx)
    }

    fn with_raw() -> SttRequest {
        let raw = crate::audio::RawAudio { samples: vec![0.01; 48_000], rate: 48_000 };
        SttRequest { raw: Some(std::sync::Arc::new(raw)), ..english() }
    }

    #[test]
    fn the_server_says_which_language_packs_it_has() {
        let (url, _seen) = serve_paths(vec![("/v1/hams", "200 OK", r#"{"hams_server":true,"accepts_raw":true,"packs":["ml"]}"#)]);
        let info = RemoteEngine::new(config(url)).unwrap().server_info().unwrap();
        assert_eq!(info, ServerInfo { hams: true, packs: vec!["ml".into()] });
    }

    #[test]
    fn another_kind_of_server_is_not_a_hams_server_and_has_no_packs() {
        let (url, _seen) = serve_paths(vec![("/v1/hams", "404 Not Found", "{}")]);
        let info = RemoteEngine::new(config(url)).unwrap().server_info().unwrap();
        assert_eq!(info, ServerInfo { hams: false, packs: vec![] });
    }

    #[test]
    fn a_server_that_is_down_or_refuses_the_token_is_told_apart() {
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let down = RemoteEngine::new(config(format!("http://127.0.0.1:{port}"))).unwrap().server_info().unwrap_err();
        assert!(down.unreachable, "{down:?}");
        let (url, _seen) = serve_paths(vec![("/v1/hams", "401 Unauthorized", "{}")]);
        let refused = RemoteEngine::new(config(url)).unwrap().server_info().unwrap_err();
        assert!(!refused.unreachable && refused.status == Some(401), "{refused:?}");
    }

    #[test]
    fn a_hams_server_gets_the_untouched_recording_and_any_other_server_the_cleaned_one() {
        let (url, seen) = serve_paths(vec![
            ("/v1/hams", "200 OK", r#"{"hams_server":true,"accepts_raw":true}"#),
            ("/v1/audio/transcriptions", "200 OK", r#"{"text":"ok"}"#),
        ]);
        let engine = RemoteEngine::new(config(url)).unwrap();
        // 48 000 samples at 48 kHz is one second; the server gets it at 16 kHz.
        assert_eq!(engine.request(&[0.5; 100], &with_raw()).unwrap(), "ok");
        assert!(seen.recv().unwrap().starts_with("GET /v1/hams"));
        let upload = seen.recv().unwrap();
        assert!(upload.contains("name=\"hams_raw\"\r\n\r\n1"), "a Hams server is told the audio is untouched");
        assert!(upload.len() > 30_000, "one second of 16 kHz audio, not the 100 cleaned samples");
        // The answer is remembered: no second probe.
        engine.request(&[0.5; 100], &with_raw()).unwrap();
        assert!(seen.recv().unwrap().starts_with("POST"));

        let (url, seen) = serve_paths(vec![("/v1/audio/transcriptions", "200 OK", r#"{"text":"plain"}"#)]);
        let engine = RemoteEngine::new(config(url)).unwrap();
        assert_eq!(engine.request(&[0.5; 100], &with_raw()).unwrap(), "plain");
        assert!(seen.recv().unwrap().starts_with("GET /v1/hams"), "a 404 means: not a Hams server");
        let upload = seen.recv().unwrap();
        assert!(!upload.contains("hams_raw"), "an ordinary server gets the cleaned-up audio");
        assert!(upload.len() < 5_000);
    }

    #[test]
    fn hams_cloud_is_told_the_languages_even_while_its_server_is_away() {
        let (url, seen) = serve_paths(vec![
            ("/v1/hams", "503 Service Unavailable", "{}"),
            ("/v1/audio/transcriptions", "200 OK", r#"{"text":"ok"}"#),
        ]);
        let engine = RemoteEngine::new(config(url)).unwrap().taking_languages(true);
        let request = SttRequest { language: "auto".into(), languages: vec!["en".into(), "ml".into()], ..Default::default() };
        engine.request(&[0.5; 100], &request).unwrap();
        let upload = std::iter::from_fn(|| seen.recv().ok()).find(|r| r.starts_with("POST")).unwrap();
        assert!(upload.contains("name=\"languages\"\r\n\r\nen,ml"));
    }

    #[test]
    fn without_a_recording_to_forward_nothing_extra_is_asked() {
        let (url, seen) = serve_paths(vec![("/v1/audio/transcriptions", "200 OK", r#"{"text":"x"}"#)]);
        RemoteEngine::new(config(url)).unwrap().request(&[0.5; 100], &english()).unwrap();
        assert!(seen.recv().unwrap().starts_with("POST"), "no probe when there is no raw audio");
    }

    fn config(url: String) -> RemoteConfig {
        RemoteConfig { url, token: Some("s3cret".into()), model: "whisper-1".into(), timeout: Duration::from_secs(5) }
    }

    fn english() -> SttRequest {
        SttRequest { language: "en".into(), vocabulary: vec!["Hams".into(), "Wusla".into()], ..Default::default() }
    }

    #[test]
    fn it_posts_the_audio_with_the_token_and_returns_the_text() {
        let (url, seen) = serve("200 OK", r#"{"text": " Hello [BLANK_AUDIO] world. "}"#);
        let engine = RemoteEngine::new(config(url)).unwrap();
        assert_eq!(engine.transcribe(&[0.1; 1600], &english()).unwrap(), "Hello world.");
        let request = seen.recv().unwrap();
        assert!(request.starts_with("POST /v1/audio/transcriptions HTTP/1.1"), "{}", &request[..60]);
        assert!(request.to_ascii_lowercase().contains("authorization: bearer s3cret"));
        assert!(request.contains("name=\"language\"\r\n\r\nen"));
        assert!(request.contains("name=\"prompt\"\r\n\r\nHams, Wusla."));
        assert!(request.contains("name=\"model\"\r\n\r\nwhisper-1"));
        assert!(request.contains("RIFF"), "the audio is a WAV file");
    }

    #[test]
    fn auto_with_one_spoken_language_sends_it_and_only_a_hams_server_gets_the_list() {
        let (url, seen) = serve("200 OK", r#"{"text": "ok"}"#);
        let engine = RemoteEngine::new(config(url)).unwrap();
        let one = SttRequest { language: "auto".into(), languages: vec!["ml".into()], ..Default::default() };
        engine.transcribe(&[0.0; 160], &one).unwrap();
        assert!(seen.recv().unwrap().contains("name=\"language\"\r\n\r\nml"));

        let several = SttRequest { language: "auto".into(), languages: vec!["en".into(), "ml".into()], ..Default::default() };
        let (url, seen) = serve_paths(vec![
            ("/v1/hams", "200 OK", r#"{"hams_server":true,"accepts_raw":true}"#),
            ("/v1/audio/transcriptions", "200 OK", r#"{"text":"ok"}"#),
        ]);
        RemoteEngine::new(config(url)).unwrap().transcribe(&[0.0; 160], &several).unwrap();
        assert!(seen.recv().unwrap().starts_with("GET /v1/hams"));
        let upload = seen.recv().unwrap();
        assert!(!upload.contains("name=\"language\""), "the server detects");
        assert!(upload.contains("name=\"languages\"\r\n\r\nen,ml"), "among the languages the user speaks");

        let (url, seen) = serve_paths(vec![("/v1/audio/transcriptions", "200 OK", r#"{"text":"ok"}"#)]);
        RemoteEngine::new(config(url)).unwrap().transcribe(&[0.0; 160], &several).unwrap();
        assert!(seen.recv().unwrap().starts_with("GET /v1/hams"));
        assert!(!seen.recv().unwrap().contains("name=\"languages\""), "other servers don't know the field");
    }

    #[test]
    fn a_wrong_token_is_reported_as_such_and_not_as_an_outage() {
        let (url, _) = serve("401 Unauthorized", r#"{"error":"bad key"}"#);
        let error = RemoteEngine::new(config(url)).unwrap().request(&[0.0; 160], &english()).unwrap_err();
        assert!(error.message.contains("refused the token"), "{}", error.message);
        assert!(!error.unreachable, "a bad token must not silently fall back to the local model");
    }

    #[test]
    fn a_server_error_counts_as_unreachable_and_shows_what_it_said() {
        let (url, _) = serve("503 Service Unavailable", r#"{"error":"model loading"}"#);
        let error = RemoteEngine::new(config(url)).unwrap().request(&[0.0; 160], &english()).unwrap_err();
        assert!(error.message.contains("503") && error.message.contains("model loading"), "{}", error.message);
        assert!(error.unreachable);
    }

    #[test]
    fn a_missing_endpoint_and_a_non_json_answer_are_explained() {
        let (url, _) = serve("404 Not Found", "nope");
        let error = RemoteEngine::new(config(url)).unwrap().request(&[0.0; 160], &english()).unwrap_err();
        assert!(error.message.contains("no transcription endpoint"), "{}", error.message);
        let (url, _) = serve("200 OK", "<html>hello</html>");
        let error = RemoteEngine::new(config(url)).unwrap().request(&[0.0; 160], &english()).unwrap_err();
        assert!(error.message.contains("didn't answer with JSON"), "{}", error.message);
    }

    #[test]
    fn nothing_listening_is_unreachable() {
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port(); // freed again
        let error = RemoteEngine::new(config(format!("http://127.0.0.1:{port}"))).unwrap().request(&[0.0; 160], &english()).unwrap_err();
        assert!(error.unreachable, "{}", error.message);
        assert!(error.message.contains("Can't reach"), "{}", error.message);
    }

    #[test]
    fn probe_reports_the_endpoint_and_the_time() {
        let (url, _) = serve("200 OK", r#"{"text": ""}"#);
        let result = probe(config(url)).unwrap();
        assert!(result.endpoint.ends_with("/v1/audio/transcriptions"));
    }

    #[test]
    fn live_preview_is_not_offered() {
        let (url, _) = serve("200 OK", r#"{"text": "x"}"#);
        let engine = RemoteEngine::new(config(url)).unwrap();
        let never: CancelFn = std::sync::Arc::new(|| false);
        assert!(engine.transcribe_cancellable(&[0.0; 10], &english(), &never).is_err());
    }
}
