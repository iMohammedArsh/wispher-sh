//! What gets benchmarked. Every engine takes 16 kHz mono samples and returns text,
//! so a model that isn't in Rust yet (a fine-tune in Python, Parakeet, Moonshine) is
//! one shell command away: `--engine "cmd:python3 transcribe.py {wav} {lang}"`.

#[cfg_attr(not(feature = "whisper"), allow(dead_code))]
pub struct Request<'a> {
    pub id: &'a str,
    /// Whisper language code, or "auto".
    pub lang: &'a str,
    /// With "auto": the languages detection may pick from.
    pub languages: &'a [String],
    /// The audio was found to be a whisper or distant voice (`Captured::quiet`).
    pub quiet: bool,
    pub reference: &'a str,
}

pub trait Engine {
    fn label(&self) -> String;
    /// Load the model before timing starts. An error here aborts the run.
    fn warm_up(&self) -> Result<(), String> {
        Ok(())
    }
    fn transcribe(&self, samples: &[f32], request: &Request) -> Result<String, String>;
    /// The language this audio would be written in, so `--pieces` can keep one
    /// language for a whole clip. "auto" if the engine decides each time.
    fn resolve_language(&self, _samples: &[f32], request: &Request) -> String {
        request.lang.to_string()
    }
}

/// `whisper:<model id>`, a server address (`https://host`, `http://127.0.0.1:8080`: the
/// same engine the app's "Hosted server" option uses; the token is read from the
/// `HAMS_STT_TOKEN` environment variable and the model field from `HAMS_STT_MODEL`),
/// `cmd:<command>`, `oracle` (returns the reference: the harness
/// must score 0%) or `silence` (returns nothing: it must score 100%).
pub fn parse(spec: &str) -> Result<Box<dyn Engine>, String> {
    let (kind, rest) = spec.split_once(':').unwrap_or((spec, ""));
    match kind {
        "oracle" => Ok(Box::new(Oracle)),
        "silence" => Ok(Box::new(Silence)),
        "cmd" if !rest.trim().is_empty() => Ok(Box::new(Command { template: rest.trim().to_string() })),
        "cmd" => Err("cmd: needs a command, e.g. cmd:python3 transcribe.py {wav} {lang}".into()),
        "whisper" => whisper(if rest.is_empty() { "small" } else { rest }),
        "http" | "https" => server(spec),
        other => Err(format!("unknown engine \"{other}\" (whisper:<model>, https://<server>, cmd:<command>, oracle, silence)")),
    }
}

/// A hosted speech server: the same code path (and the same HTTPS rules) as the app.
fn server(address: &str) -> Result<Box<dyn Engine>, String> {
    let token = std::env::var("HAMS_STT_TOKEN").ok().filter(|t| !t.is_empty());
    let model = std::env::var("HAMS_STT_MODEL").ok().filter(|m| !m.is_empty()).unwrap_or_else(|| "whisper-1".into());
    let engine = hams_core::stt::remote::RemoteEngine::new(hams_core::stt::remote::RemoteConfig {
        url: address.to_string(),
        token,
        model,
        timeout: std::time::Duration::from_secs(120),
    })
    .map_err(|e| e.to_string())?;
    Ok(Box::new(Server { engine, address: address.to_string() }))
}

struct Server {
    engine: hams_core::stt::remote::RemoteEngine,
    address: String,
}

impl Engine for Server {
    fn label(&self) -> String {
        self.address.clone()
    }

    fn warm_up(&self) -> Result<(), String> {
        // One second of silence proves the address, the token and the API before the timed run.
        let request = hams_core::stt::SttRequest { language: "en".into(), ..Default::default() };
        self.engine.request(&vec![0.0; 16_000], &request).map(|_| ()).map_err(|e| e.message)
    }

    fn transcribe(&self, samples: &[f32], request: &Request) -> Result<String, String> {
        let stt = hams_core::stt::SttRequest {
            language: request.lang.to_string(),
            languages: request.languages.to_vec(),
            quiet: request.quiet,
            ..Default::default()
        };
        self.engine.request(samples, &stt).map_err(|e| e.message)
    }
}

#[cfg(feature = "whisper")]
fn whisper(model: &str) -> Result<Box<dyn Engine>, String> {
    if hams_core::stt::models::info(model).is_none() {
        let known: Vec<_> = hams_core::stt::models::CATALOG.iter().map(|m| m.id).collect();
        return Err(format!("unknown model \"{model}\" (known: {})", known.join(", ")));
    }
    Ok(Box::new(Whisper { engine: hams_core::stt::WhisperEngine::new(), model: model.to_string() }))
}

#[cfg(not(feature = "whisper"))]
fn whisper(_: &str) -> Result<Box<dyn Engine>, String> {
    Err("this build has no whisper engine (built without the `whisper` feature)".into())
}

#[cfg(feature = "whisper")]
struct Whisper {
    engine: hams_core::stt::WhisperEngine,
    model: String,
}

#[cfg(feature = "whisper")]
impl Engine for Whisper {
    fn label(&self) -> String {
        format!("whisper:{}", self.model)
    }

    fn warm_up(&self) -> Result<(), String> {
        use hams_core::stt::Transcriber;
        let request = hams_core::stt::SttRequest { language: "en".into(), model: self.model.clone(), ..Default::default() };
        self.engine.transcribe(&vec![0.0; 16_000], &request).map(|_| ()).map_err(|e| e.to_string())
    }

    fn resolve_language(&self, samples: &[f32], request: &Request) -> String {
        use hams_core::stt::Transcriber;
        let stt = hams_core::stt::SttRequest {
            language: request.lang.to_string(),
            languages: request.languages.to_vec(),
            model: self.model.clone(),
            quiet: request.quiet,
            ..Default::default()
        };
        self.engine.resolve_language(samples, &stt)
    }

    fn transcribe(&self, samples: &[f32], request: &Request) -> Result<String, String> {
        use hams_core::stt::Transcriber;
        let stt = hams_core::stt::SttRequest {
            language: request.lang.to_string(),
            languages: request.languages.to_vec(),
            model: self.model.clone(),
            quiet: request.quiet,
            ..Default::default()
        };
        self.engine.transcribe(samples, &stt).map_err(|e| e.to_string())
    }
}

struct Oracle;

impl Engine for Oracle {
    fn label(&self) -> String {
        "oracle".into()
    }
    fn transcribe(&self, _: &[f32], request: &Request) -> Result<String, String> {
        Ok(request.reference.to_string())
    }
}

struct Silence;

impl Engine for Silence {
    fn label(&self) -> String {
        "silence".into()
    }
    fn transcribe(&self, _: &[f32], _: &Request) -> Result<String, String> {
        Ok(String::new())
    }
}

/// Runs a shell command per clip. `{wav}` is a temporary 16 kHz mono WAV, `{lang}` the
/// language code and `{id}` the clip id. The transcript is the command's stdout.
struct Command {
    template: String,
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

impl Engine for Command {
    fn label(&self) -> String {
        format!("cmd:{}", self.template)
    }

    fn transcribe(&self, samples: &[f32], request: &Request) -> Result<String, String> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!("hams-bench-{}-{}.wav", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        std::fs::write(&path, crate::wav::encode(samples, 16_000)).map_err(|e| e.to_string())?;
        let line = self
            .template
            .replace("{wav}", &shell_quote(&path.to_string_lossy()))
            .replace("{lang}", &shell_quote(request.lang))
            .replace("{id}", &shell_quote(request.id));
        let output = std::process::Command::new("sh").arg("-c").arg(&line).output();
        let _ = std::fs::remove_file(&path);
        let output = output.map_err(|e| format!("could not run the command: {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("command failed ({}): {}", output.status, stderr.lines().last().unwrap_or("").trim()));
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request<'a>(reference: &'a str) -> Request<'a> {
        Request { id: "c1", lang: "en", languages: &[], quiet: false, reference }
    }

    #[test]
    fn parses_engine_specs() {
        assert_eq!(parse("oracle").unwrap().label(), "oracle");
        assert!(parse("cmd:").is_err());
        assert!(parse("nonsense").is_err());
        assert!(parse("http://stt.example.com").is_err(), "plain http to the internet is refused here too");
        assert_eq!(parse("http://127.0.0.1:8080").unwrap().label(), "http://127.0.0.1:8080");
        assert_eq!(parse("cmd: echo hi").unwrap().label(), "cmd:echo hi");
    }

    #[test]
    fn oracle_and_silence_are_the_two_extremes() {
        assert_eq!(parse("oracle").unwrap().transcribe(&[], &request("hello")).unwrap(), "hello");
        assert_eq!(parse("silence").unwrap().transcribe(&[], &request("hello")).unwrap(), "");
    }

    #[test]
    #[cfg(unix)]
    fn a_command_gets_the_audio_and_language() {
        // Prints the language and how many bytes the WAV has: 44-byte header + 2 per sample.
        let engine = parse("cmd:echo {lang} $(wc -c < {wav} | tr -d ' ')").unwrap();
        assert_eq!(engine.transcribe(&[0.0; 100], &request("")).unwrap(), "en 244");
    }

    #[test]
    #[cfg(unix)]
    fn a_failing_command_is_an_error_with_its_message() {
        let engine = parse("cmd:echo boom >&2; exit 3").unwrap();
        let error = engine.transcribe(&[0.0; 10], &request("")).unwrap_err();
        assert!(error.contains("boom"), "{error}");
    }

    #[test]
    fn quoting_survives_apostrophes() {
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
    }
}
