//! Optional AI polish: one HTTP call to the user's chosen provider, with a hard
//! timeout. Any failure falls back to the locally cleaned text.

pub mod ending;
pub mod facts;
pub mod ollama;
pub mod prompts;
pub mod styles;

use std::time::Duration;

use futures_util::future::BoxFuture;
use serde_json::{json, Value};

use crate::error::{AppError, AppResult};
use crate::settings::{AiProvider, AiSettings};

#[derive(Debug, Clone)]
pub enum Task {
    /// A polish into a report with set headings (see `Style::is_report`).
    Report { transcript: String },
    /// Clean up a dictation.
    Polish { transcript: String },
    /// Pasted text written again the way the person writes (see `rewrite`).
    Rewrite {
        text: String,
        /// An email or work message, not a chat.
        work: bool,
        /// The style is something they typed themselves, to be copied, not a description.
        own_writing: bool,
        /// The text has bullets or numbered lines that must stay.
        listed: bool,
        /// Asked a second time, after the first answer changed a number, a "not" or the layout.
        careful: bool,
    },
    /// Command mode: apply a spoken instruction to the selection (or write new text).
    Edit { instruction: String, selection: Option<String> },
    /// Notes mode: title and key points for a long transcript.
    Summarize {
        transcript: String,
        of: SummaryOf,
        /// Decisions, action items and open questions, not just key points.
        meeting: bool,
        /// Ask which project this belongs to, naming the ones that exist.
        projects: Option<Vec<String>>,
    },
    /// My style: describe how one person writes, from a handful of their own messages.
    Study {
        /// Masked messages (see `mystyle::pick_for_study`).
        messages: Vec<String>,
        /// The guide written last time, to be kept and improved.
        previous: Option<String>,
        /// The plain numbers from `StyleStats::describe`.
        stats: String,
        /// Rewrites they changed before sending, masked: (what was written for them, what they sent).
        changes: Vec<(String, String)>,
    },
}

/// What the transcript handed to a summary is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SummaryOf {
    /// A whole recording.
    Recording,
    /// One part of a long recording; only its points are wanted.
    Section,
    /// The points of each part, to be merged into one summary.
    Sections,
}

impl Task {
    /// Summaries read a long transcript, so they get more time than a paste-path polish.
    fn min_timeout(&self) -> Duration {
        match self {
            // A report is minutes of speech, often written by a model on this computer.
            Task::Summarize { .. } | Task::Report { .. } | Task::Study { .. } | Task::Rewrite { .. } => Duration::from_secs(60),
            _ => Duration::ZERO,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Request {
    pub task: Task,
    pub style_prompt: String,
    pub vocabulary: Vec<String>,
}

pub trait Polisher: Send + Sync {
    fn enabled(&self) -> bool;
    /// Whether this can write note and meeting summaries.
    fn writes_summaries(&self) -> bool {
        self.enabled()
    }
    /// Whether a summary waits to be asked for. A transcript holds what other people said, so
    /// it goes to Hams cloud only when the person taps Write summary, never by itself.
    fn summarizes_only_when_asked(&self) -> bool {
        false
    }
    /// About how many characters of transcript fit in one request, where that is limited too.
    fn context_chars(&self) -> usize {
        usize::MAX
    }
    fn run(&self, request: Request) -> BoxFuture<'static, AppResult<String>>;
    /// About how many words of transcript fit in one request.
    fn context_words(&self) -> usize {
        6_000
    }
}

const UNPROTECTED: &str = "the AI server's address must start with https://, unless it is on this computer or your own network";

/// Said when a task Hams cloud doesn't do is asked of it.
const CLOUD_NO_REPORTS: &str = "Hams cloud doesn't write reports. They need your own AI provider in Settings → AI.";

/// A summary on Hams cloud goes to a big model on Cloudflare, so it takes far more at a time
/// than the small local ones: half an hour of talk in one or two parts. The worker refuses
/// more than 24,000 characters (`MAX_SUMMARY_USER`); scripts with long words reach the
/// character limit first.
const CLOUD_SECTION_WORDS: usize = 4_000;
const CLOUD_SECTION_CHARS: usize = 20_000;

/// Talks to Gemini, Anthropic, or anything OpenAI-compatible.
pub struct LlmClient {
    settings: AiSettings,
    /// The provider's API key. For [`AiProvider::Hams`], the account's sign-in token.
    api_key: Option<String>,
    http: reqwest::Client,
    /// Hams cloud's address. Fixed unless a test (or the Android emulator) says otherwise.
    cloud_url: String,
}

impl LlmClient {
    pub fn new(settings: AiSettings, api_key: Option<String>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_millis(settings.timeout_ms))
            .connect_timeout(Duration::from_secs(4))
            // A redirect could send the words, and the key, somewhere unprotected.
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap_or_default();
        Self { settings, api_key, http, cloud_url: crate::stt::cloud_url() }
    }

    /// For tests and the emulator: another address for Hams cloud.
    pub fn with_cloud_url(mut self, url: String) -> Self {
        self.cloud_url = url;
        self
    }

    /// One request with a system and a user message, to the configured provider. Used by the
    /// Hams server to pass cloud polish on to its own model.
    pub async fn chat(self: std::sync::Arc<Self>, system: String, user: String) -> AppResult<String> {
        self.call(system, user, Duration::ZERO, false).await
    }

    pub fn default_model(provider: AiProvider) -> &'static str {
        match provider {
            AiProvider::Gemini => "gemini-3.1-flash-lite",
            AiProvider::OpenAi => "gpt-4.1-mini",
            AiProvider::Groq => "llama-3.3-70b-versatile",
            AiProvider::OpenRouter => "openai/gpt-4.1-mini",
            AiProvider::Anthropic => "claude-haiku-5-5",
            AiProvider::Ollama => "llama3.2",
            // Hams chooses the model on its side; this only fills the field.
            AiProvider::Hams => "hams",
            AiProvider::Custom | AiProvider::Off => "",
        }
    }

    fn model(&self) -> String {
        if self.settings.model.trim().is_empty() {
            Self::default_model(self.settings.provider).to_string()
        } else {
            self.settings.model.trim().to_string()
        }
    }

    fn openai_base(&self) -> String {
        let custom = self.settings.base_url.trim().trim_end_matches('/');
        match self.settings.provider {
            AiProvider::OpenAi => "https://api.openai.com/v1".into(),
            AiProvider::Groq => "https://api.groq.com/openai/v1".into(),
            AiProvider::OpenRouter => "https://openrouter.ai/api/v1".into(),
            AiProvider::Ollama if custom.is_empty() => "http://127.0.0.1:11434/v1".into(),
            // Never the typed address: the sign-in goes to Hams cloud and nowhere else.
            AiProvider::Hams => format!("{}/v1", self.cloud_url.trim_end_matches('/')),
            _ => custom.to_string(),
        }
    }

    async fn call(self: std::sync::Arc<Self>, system: String, user: String, min_timeout: Duration, summary: bool) -> AppResult<String> {
        let provider = self.settings.provider;
        let key = self.api_key.clone().unwrap_or_default();
        if provider == AiProvider::Hams && key.is_empty() {
            return Err(AppError::Polish("Hams cloud: sign in first".into()));
        }
        if provider.needs_key() && key.is_empty() {
            return Err(AppError::Polish("no API key saved for this provider".into()));
        }
        let model = self.model();
        if model.is_empty() {
            return Err(AppError::Polish("no model configured".into()));
        }
        let request = match provider {
            AiProvider::Off => return Err(AppError::Polish("AI polish is off".into())),
            AiProvider::Gemini => self
                .http
                .post(format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"))
                .header("x-goog-api-key", key)
                .json(&json!({
                    "systemInstruction": { "parts": [{ "text": system }] },
                    "contents": [{ "role": "user", "parts": [{ "text": user }] }],
                    "generationConfig": { "temperature": 0.1 },
                })),
            AiProvider::Anthropic => self
                .http
                .post("https://api.anthropic.com/v1/messages")
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01")
                .json(&json!({
                    "model": model,
                    "max_tokens": 2048,
                    "temperature": 0.1,
                    "system": system,
                    "messages": [{ "role": "user", "content": user }],
                })),
            _ => {
                let base = self.openai_base();
                if base.is_empty() {
                    return Err(AppError::Polish("no endpoint URL configured".into()));
                }
                // Checked here and not when settings are saved: a failing saved setting
                // would reset every setting to its default.
                if !reqwest::Url::parse(&base).is_ok_and(|url| crate::stt::remote::protected(&url)) {
                    return Err(AppError::Polish(UNPROTECTED.into()));
                }
                let mut builder = self.http.post(format!("{base}/chat/completions")).json(&json!({
                    "model": model,
                    "temperature": 0.1,
                    "messages": [
                        { "role": "system", "content": system },
                        { "role": "user", "content": user },
                    ],
                }));
                if !key.is_empty() {
                    builder = builder.bearer_auth(key);
                }
                // Hams cloud writes a summary with a bigger model, and counts it apart.
                if summary && provider == AiProvider::Hams {
                    builder = builder.header("x-hams-task", "summary");
                }
                builder
            }
        };

        let timeout = Duration::from_millis(self.settings.timeout_ms).max(min_timeout);
        let response = request.timeout(timeout).send().await.map_err(|e| {
            // Never echo the URL: some providers put credentials there.
            AppError::Polish(match (e.is_timeout(), provider == AiProvider::Hams) {
                (true, _) => "timed out".into(),
                (false, true) => "Hams cloud: could not reach it".into(),
                (false, false) => "could not reach the AI provider".into(),
            })
        })?;
        let status = response.status();
        let body: Value = response.json().await.unwrap_or(Value::Null);
        if !status.is_success() {
            let message = body
                .pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or("request failed");
            if provider == AiProvider::Hams {
                // What Hams cloud says is written by us and never holds what was dictated.
                return Err(AppError::Polish(match status.as_u16() {
                    401 | 403 => "Hams cloud: sign-in refused".into(),
                    _ => format!("Hams cloud: {}", truncate(message, 160)),
                }));
            }
            return Err(AppError::Polish(format!("{status}: {}", truncate(message, 160))));
        }
        let text = match provider {
            AiProvider::Gemini => body
                .pointer("/candidates/0/content/parts")
                .and_then(Value::as_array)
                .map(|parts| parts.iter().filter_map(|p| p.get("text").and_then(Value::as_str)).collect::<String>()),
            AiProvider::Anthropic => body
                .get("content")
                .and_then(Value::as_array)
                .map(|blocks| blocks.iter().filter_map(|b| b.get("text").and_then(Value::as_str)).collect::<String>()),
            _ => body.pointer("/choices/0/message/content").and_then(Value::as_str).map(str::to_string),
        };
        let text = text.map(|t| prompts::strip_wrapping(&t)).unwrap_or_default();
        if text.is_empty() {
            return Err(AppError::Polish("the AI returned no text".into()));
        }
        Ok(text)
    }
}

impl Polisher for std::sync::Arc<LlmClient> {
    /// Ollama silently cuts off what doesn't fit its small default context, so
    /// give it a long recording in much smaller parts.
    fn context_words(&self) -> usize {
        match self.settings.provider {
            AiProvider::Ollama => 1_500,
            AiProvider::Hams => CLOUD_SECTION_WORDS,
            _ => 6_000,
        }
    }

    fn enabled(&self) -> bool {
        self.settings.provider != AiProvider::Off
    }

    fn summarizes_only_when_asked(&self) -> bool {
        self.settings.provider == AiProvider::Hams
    }

    fn context_chars(&self) -> usize {
        if self.settings.provider == AiProvider::Hams { CLOUD_SECTION_CHARS } else { usize::MAX }
    }

    fn run(&self, request: Request) -> BoxFuture<'static, AppResult<String>> {
        if self.settings.provider == AiProvider::Hams && matches!(request.task, Task::Report { .. }) {
            return Box::pin(async { Err(AppError::Polish(CLOUD_NO_REPORTS.into())) });
        }
        let summary = matches!(request.task, Task::Summarize { .. });
        let (system, user) = prompts::build(&request);
        let client = std::sync::Arc::clone(self);
        Box::pin(client.call(system, user, request.task.min_timeout(), summary))
    }
}

/// Whether Hams cloud refused because a daily limit is used up: theirs, or the one everyone
/// shares while the Hams server is off. The words are ours (`workers/speech-fallback`).
pub fn is_hams_limit(error: &AppError) -> bool {
    let AppError::Polish(why) = error else { return false };
    why.starts_with("Hams cloud: ")
        && ["used today's", "used up", "fewer Hams cloud polishes"].iter().any(|sign| why.contains(sign))
}

/// One AI, with another to ask only when the first is Hams cloud and its daily limit is used
/// up. Any other failure is the first one's: the words are not sent elsewhere for it.
pub struct Backed {
    pub first: std::sync::Arc<dyn Polisher>,
    pub backup: std::sync::Arc<dyn Polisher>,
}

impl Polisher for Backed {
    fn enabled(&self) -> bool {
        self.first.enabled()
    }

    fn writes_summaries(&self) -> bool {
        self.first.writes_summaries()
    }

    fn summarizes_only_when_asked(&self) -> bool {
        self.first.summarizes_only_when_asked()
    }

    fn context_chars(&self) -> usize {
        self.first.context_chars()
    }

    fn context_words(&self) -> usize {
        self.first.context_words()
    }

    fn run(&self, request: Request) -> BoxFuture<'static, AppResult<String>> {
        let (first, backup) = (std::sync::Arc::clone(&self.first), std::sync::Arc::clone(&self.backup));
        Box::pin(async move {
            match first.run(request.clone()).await {
                Err(error) if is_hams_limit(&error) => backup.run(request).await.map_err(|_| match error {
                    AppError::Polish(why) => AppError::Polish(format!("{why} Your own AI couldn't do it either.")),
                    other => other,
                }),
                result => result,
            }
        })
    }
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        format!("{}…", text.chars().take(max).collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    fn custom(base_url: &str) -> Arc<LlmClient> {
        let settings = AiSettings { provider: AiProvider::Custom, model: "m".into(), base_url: base_url.into(), ..AiSettings::default() };
        Arc::new(LlmClient::new(settings, Some("secret-key".into())))
    }

    async fn ask(client: Arc<LlmClient>) -> String {
        client.call("system".into(), "what was said".into(), Duration::ZERO, false).await.unwrap_err().to_string()
    }

    #[tokio::test]
    async fn words_and_keys_are_not_sent_unencrypted_across_the_internet() {
        for base in ["http://hams-test.invalid/v1", "http://203.0.113.7/v1", "ftp://127.0.0.1/v1"] {
            let said = ask(custom(base)).await;
            assert!(said.contains("https://"), "{base}: {said}");
        }
    }

    /// Answers every request with `head`, counting them.
    async fn serve(head: String) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&hits);
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                counted.fetch_add(1, Ordering::SeqCst);
                let head = head.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let _ = socket.read(&mut buf).await;
                    let _ = socket.write_all(format!("{head}content-length: 0\r\nconnection: close\r\n\r\n").as_bytes()).await;
                });
            }
        });
        (format!("http://{address}/v1"), hits)
    }

    /// Answers once with `status` and `body`, keeping what it was sent.
#[test]
    fn every_limit_hams_cloud_names_is_recognised() {
        // The words come from the cloud worker: if they change there, the backup must still work.
        let worker = include_str!("../../../../workers/speech-fallback/src/polish.js");
        for said in [
            "New accounts get fewer Hams cloud polishes on their first day.",
            "You've used today's Hams cloud polishes.",
            "Today's free Hams cloud polishes are used up.",
        ] {
            assert!(worker.contains(said), "the worker no longer says: {said}");
            assert!(super::is_hams_limit(&AppError::Polish(format!("Hams cloud: {said}"))), "{said}");
        }
        for other in ["Hams cloud: could not reach it", "Hams cloud: Hams cloud polish isn't available right now.", "429: quota used up"] {
            assert!(!super::is_hams_limit(&AppError::Polish(other.into())), "{other}");
        }
    }

        async fn capture(status: &str, body: &str) -> (String, Arc<std::sync::Mutex<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let seen = Arc::new(std::sync::Mutex::new(String::new()));
        let kept = Arc::clone(&seen);
        let reply = format!("HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
        tokio::spawn(async move {
            if let Ok((mut socket, _)) = listener.accept().await {
                let mut buf = vec![0u8; 16384];
                let n = socket.read(&mut buf).await.unwrap_or(0);
                *kept.lock().unwrap() = String::from_utf8_lossy(&buf[..n]).into_owned();
                let _ = socket.write_all(reply.as_bytes()).await;
            }
        });
        (format!("http://{address}"), seen)
    }

    fn hams(cloud: &str, key: Option<&str>) -> Arc<LlmClient> {
        // A typed address must make no difference to where the sign-in goes.
        let settings = AiSettings { provider: AiProvider::Hams, base_url: "https://elsewhere.invalid/v1".into(), ..AiSettings::default() };
        Arc::new(LlmClient::new(settings, key.map(String::from)).with_cloud_url(cloud.into()))
    }

    fn polish_request() -> Request {
        Request { task: Task::Polish { transcript: "um hello there".into() }, style_prompt: String::new(), vocabulary: vec![] }
    }

    #[tokio::test]
    async fn hams_cloud_sends_the_sign_in_to_its_own_address_only() {
        let (cloud, seen) = capture("200 OK", r#"{"choices":[{"message":{"content":"Hello there."}}]}"#).await;
        let client = hams(&cloud, Some("session-token"));
        let polished = client.run(polish_request()).await.unwrap();
        assert_eq!(polished, "Hello there.");
        let sent = seen.lock().unwrap().to_lowercase();
        assert!(sent.starts_with("post /v1/chat/completions "), "{sent}");
        assert!(sent.contains("authorization: bearer session-token"), "{sent}");
    }

    #[tokio::test]
    async fn hams_cloud_without_a_sign_in_makes_no_request() {
        let (cloud, seen) = capture("200 OK", "{}").await;
        let error = hams(&cloud, None).run(polish_request()).await.unwrap_err();
        assert_eq!(error.to_string(), "AI polish: Hams cloud: sign in first");
        assert!(seen.lock().unwrap().is_empty());
    }

    fn summary_request() -> Request {
        let task = Task::Summarize { transcript: "we ship on friday".into(), of: SummaryOf::Recording, meeting: true, projects: None };
        Request { task, style_prompt: String::new(), vocabulary: vec![] }
    }

    #[tokio::test]
    async fn hams_cloud_writes_a_summary_when_asked_and_says_it_is_one() {
        let (cloud, seen) = capture("200 OK", r#"{"choices":[{"message":{"content":"Shipping"}}]}"#).await;
        let client = hams(&cloud, Some("session-token"));
        assert!(client.writes_summaries() && client.summarizes_only_when_asked());
        assert_eq!(client.run(summary_request()).await.unwrap(), "Shipping");
        assert!(seen.lock().unwrap().to_lowercase().contains("x-hams-task: summary"));
    }

    #[test]
    fn the_worker_takes_a_summary_part_of_the_size_the_app_sends() {
        let worker = include_str!("../../../../workers/speech-fallback/src/polish.js");
        assert!(worker.contains("x-hams-task"));
        assert!(worker.contains("const MAX_SUMMARY_USER = 24000;"));
        const { assert!(super::CLOUD_SECTION_CHARS < 24_000) };
    }

    #[tokio::test]
    async fn a_dictation_is_not_sent_as_a_summary() {
        let (cloud, seen) = capture("200 OK", r#"{"choices":[{"message":{"content":"Hello there."}}]}"#).await;
        hams(&cloud, Some("session-token")).run(polish_request()).await.unwrap();
        assert!(!seen.lock().unwrap().to_lowercase().contains("x-hams-task"));
    }

    #[tokio::test]
    async fn hams_cloud_does_not_write_reports() {
        let (cloud, seen) = capture("200 OK", "{}").await;
        let client = hams(&cloud, Some("session-token"));
        let request = Request { task: Task::Report { transcript: "x".into() }, style_prompt: String::new(), vocabulary: vec![] };
        let error = client.run(request).await.unwrap_err();
        assert!(error.user_message().contains("your own AI provider"), "{error}");
        assert!(seen.lock().unwrap().is_empty(), "nothing may be sent");
    }

    #[tokio::test]
    async fn hams_cloud_failures_are_in_plain_words_and_hold_no_text() {
        let (cloud, _) = capture("401 Unauthorized", r#"{"error":{"message":"The server refused the token."}}"#).await;
        let error = hams(&cloud, Some("old")).run(polish_request()).await.unwrap_err();
        assert!(error.user_message().contains("Sign out and sign in"), "{error}");

        let (cloud, _) = capture("429 Too Many Requests", r#"{"error":{"message":"You've used today's Hams cloud polishes."}}"#).await;
        let error = hams(&cloud, Some("token")).run(polish_request()).await.unwrap_err();
        assert_eq!(error.user_message(), "You've used today's Hams cloud polishes.".replace("You've", "Hams cloud: You've"));
    }

    #[tokio::test]
    async fn a_redirect_is_not_followed() {
        let (elsewhere, reached) = serve("HTTP/1.1 200 OK\r\n".into()).await;
        let (base, _) = serve(format!("HTTP/1.1 307 Temporary Redirect\r\nlocation: {elsewhere}\r\n")).await;
        assert!(ask(custom(&base)).await.contains("307"));
        assert_eq!(reached.load(Ordering::SeqCst), 0);
    }
}
