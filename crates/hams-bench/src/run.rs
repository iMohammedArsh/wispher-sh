//! Running a corpus through an engine and recording every clip's result.

use crate::conditions::{self, Condition};
use crate::corpus::Clip;
use crate::engine::{Engine, Request};
use crate::metrics::{self, Ops};
use hams_core::audio::dsp::{self, PieceRules};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ClipResult {
    pub id: String,
    pub lang: String,
    pub tags: Vec<String>,
    pub condition: String,
    pub reference: String,
    pub hypothesis: String,
    pub words: Ops,
    pub chars: Ops,
    /// DSP + transcription time: what the user waits for after letting go. With
    /// `--pieces`, the wait for whatever wasn't done by the end of the clip.
    pub ms: u64,
    /// All processing time (with `--pieces`, the work done while "recording" too).
    #[serde(default)]
    pub work_ms: u64,
    /// How many pieces the clip was transcribed in.
    #[serde(default)]
    pub pieces: u32,
    pub audio_ms: u64,
    /// The DSP found no speech, so nothing was transcribed (counts as all words deleted).
    pub no_speech: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Meta {
    pub engine: String,
    pub pipeline: String,
    pub language_mode: String,
    pub conditions: Vec<String>,
    pub corpus: String,
    pub git_rev: String,
    pub unix_time: u64,
    pub version: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Run {
    pub meta: Meta,
    pub clips: Vec<ClipResult>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pipeline {
    /// Hams' own `dsp::prepare` first (resample, rumble, VAD trim, normalize, quiet
    /// handling), like a real dictation.
    Dsp,
    /// Only resample to 16 kHz: the model on its own.
    Raw,
}

impl Pipeline {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "dsp" => Ok(Pipeline::Dsp),
            "raw" => Ok(Pipeline::Raw),
            other => Err(format!("unknown pipeline \"{other}\" (dsp or raw)")),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Pipeline::Dsp => "dsp",
            Pipeline::Raw => "raw",
        }
    }
}

pub struct Options {
    pub pipeline: Pipeline,
    pub conditions: Vec<Condition>,
    /// Ignore each clip's language and let the engine detect it.
    pub detect: bool,
    pub languages: Vec<String>,
    pub verbose: bool,
    /// Transcribe in pieces cut at pauses, as a dictation with "Write while I
    /// speak" does, replaying the clip as if it were being recorded.
    pub pieces: Option<PieceRules>,
}

/// What was made of one clip.
struct Heard {
    text: String,
    speech: bool,
    error: Option<String>,
    wait_ms: u64,
    work_ms: u64,
    pieces: u32,
}

struct Piece {
    text: String,
    speech: bool,
    error: Option<String>,
    ms: u64,
}

/// Clean up and transcribe a stretch of audio, timed.
fn one_piece(engine: &dyn Engine, clip: &Clip, audio: &[f32], rate: u32, lang: &str, options: &Options) -> Piece {
    let started = std::time::Instant::now();
    let (prepared, quiet, speech) = match options.pipeline {
        Pipeline::Dsp => {
            let captured = dsp::prepare(audio, rate);
            (captured.samples, captured.quiet, captured.has_speech)
        }
        Pipeline::Raw => (dsp::resample(audio, rate, 16_000), false, true),
    };
    let (text, error) = if speech {
        let request = Request { id: &clip.id, lang, languages: &options.languages, quiet, reference: &clip.text };
        match engine.transcribe(&prepared, &request) {
            Ok(text) => (text, None),
            Err(e) => (String::new(), Some(e)),
        }
    } else {
        (String::new(), None)
    };
    Piece { text, speech, error, ms: started.elapsed().as_millis() as u64 }
}

/// How often the app looks for a pause (`PIECE_POLL` in the controller).
const POLL_MS: u64 = 250;

/// Replay a clip as a recording: look for a pause every [`POLL_MS`] of audio,
/// transcribe what comes before it, and count the time that takes against the
/// clock, so a slow engine looks for its next pause late, as in the app. At the
/// end of the clip ("release"), the wait is what is left of the piece in flight
/// plus the last bit.
fn in_pieces(engine: &dyn Engine, clip: &Clip, audio: &[f32], rate: u32, rules: &PieceRules, options: &Options) -> Heard {
    let at = |ms: u64| ((ms * rate as u64 / 1000) as usize).min(audio.len());
    let end_ms = audio.len() as u64 * 1000 / rate.max(1) as u64;
    let mut language = if options.detect { "auto".to_string() } else { clip.lang.clone() };
    let mut texts: Vec<String> = Vec::new();
    let (mut taken, mut now, mut busy_until, mut work_ms, mut pieces) = (0usize, POLL_MS, 0u64, 0u64, 0u32);
    let (mut speech, mut error) = (false, None);

    // The language is picked on the first piece with words and then kept.
    let transcribe = |audio: &[f32], language: &mut String, first: bool| {
        if first && language == "auto" {
            let prepared = dsp::prepare(audio, rate);
            if prepared.has_speech {
                let request = Request { id: &clip.id, lang: "auto", languages: &options.languages, quiet: prepared.quiet, reference: &clip.text };
                *language = engine.resolve_language(&prepared.samples, &request);
            }
        }
        one_piece(engine, clip, audio, rate, language, options)
    };

    while now < end_ms {
        let available = at(now);
        let Some(cut) = dsp::pause_cut(&audio[taken..available], rate, rules, texts.is_empty()) else {
            now += POLL_MS;
            continue;
        };
        let piece = transcribe(&audio[taken..taken + cut], &mut language, texts.is_empty());
        taken += cut;
        work_ms += piece.ms;
        pieces += 1;
        speech |= piece.speech;
        error = error.or(piece.error);
        if !piece.text.trim().is_empty() {
            texts.push(piece.text.trim().to_string());
        }
        busy_until = now + piece.ms;
        now = busy_until + POLL_MS;
    }
    let mut wait_ms = busy_until.saturating_sub(end_ms);
    if taken < audio.len() {
        let last = transcribe(&audio[taken..], &mut language, texts.is_empty());
        wait_ms += last.ms;
        work_ms += last.ms;
        pieces += last.speech as u32;
        speech |= last.speech;
        error = error.or(last.error);
        if !last.text.trim().is_empty() {
            texts.push(last.text.trim().to_string());
        }
    }
    Heard { text: texts.join(" "), speech, error, wait_ms, work_ms, pieces }
}

/// Transcribe one clip under one condition.
pub fn run_clip(engine: &dyn Engine, clip: &Clip, samples: &[f32], rate: u32, condition: &Condition, options: &Options) -> ClipResult {
    let audio = conditions::apply(condition, samples, rate);
    let heard = match &options.pieces {
        Some(rules) => in_pieces(engine, clip, &audio, rate, rules, options),
        None => {
            let lang = if options.detect { "auto" } else { clip.lang.as_str() };
            let piece = one_piece(engine, clip, &audio, rate, lang, options);
            Heard { wait_ms: piece.ms, work_ms: piece.ms, pieces: 1, text: piece.text, speech: piece.speech, error: piece.error }
        }
    };
    let Heard { text: hypothesis, speech, error, wait_ms: ms, work_ms, pieces } = heard;
    let (words, chars) = metrics::score(&clip.text, &hypothesis);
    ClipResult {
        id: clip.id.clone(),
        lang: clip.lang.clone(),
        tags: clip.tags.clone(),
        condition: condition.name.clone(),
        reference: clip.text.clone(),
        hypothesis,
        words,
        chars,
        ms,
        work_ms,
        pieces,
        audio_ms: samples.len() as u64 * 1000 / rate.max(1) as u64,
        no_speech: !speech,
        error,
    }
}

pub fn run(engine: &dyn Engine, clips: &[Clip], corpus: &str, options: &Options) -> Result<Run, String> {
    engine.warm_up().map_err(|e| format!("{}: {e}", engine.label()))?;
    use std::io::IsTerminal;
    let progress = std::io::stderr().is_terminal() && !options.verbose;
    let mut results = Vec::with_capacity(clips.len() * options.conditions.len());
    for (n, clip) in clips.iter().enumerate() {
        let (samples, rate) = crate::wav::read(&clip.audio)?;
        for condition in &options.conditions {
            let result = run_clip(engine, clip, &samples, rate, condition, options);
            if options.verbose && (result.words.rate() > 0.2 || result.error.is_some() || result.no_speech) {
                let what = match (&result.error, result.no_speech) {
                    (Some(e), _) => format!("ERROR {e}"),
                    (_, true) => "no speech found".to_string(),
                    _ => format!("{:?}", result.hypothesis),
                };
                eprintln!("  [{} {}] WER {:.0}% → {what}\n      wanted {:?}", result.id, result.condition, result.words.rate() * 100.0, result.reference);
            }
            results.push(result);
        }
        if progress {
            eprint!("\r  {}/{} clips", n + 1, clips.len());
        }
    }
    if progress {
        eprintln!();
    }
    Ok(Run {
        meta: Meta {
            engine: engine.label(),
            pipeline: match &options.pieces {
                Some(r) => format!("{} pieces {},{},{},{}", options.pipeline.name(), r.first_min_s, r.min_s, r.pause_ms, r.max_s),
                None => options.pipeline.name().into(),
            },
            language_mode: if options.detect { format!("detect {:?}", options.languages) } else { "clip".into() },
            conditions: options.conditions.iter().map(|c| c.name.clone()).collect(),
            corpus: corpus.into(),
            git_rev: git_rev(),
            unix_time: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
            version: env!("CARGO_PKG_VERSION").into(),
        },
        clips: results,
    })
}

fn git_rev() -> String {
    let run = |args: &[&str]| std::process::Command::new("git").args(args).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    match run(&["rev-parse", "--short", "HEAD"]) {
        Some(rev) if run(&["status", "--porcelain"]).is_some_and(|s| !s.is_empty()) => format!("{rev}+dirty"),
        Some(rev) => rev,
        None => "unknown".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine;

    fn clip(text: &str) -> Clip {
        Clip { id: "c".into(), audio: Default::default(), text: text.into(), lang: "en".into(), tags: vec![] }
    }

    /// A tone burst with silence around it, loud enough to count as speech.
    fn speechlike() -> Vec<f32> {
        let mut audio = vec![0.0; 8_000];
        audio.extend((0..16_000).map(|i| 0.3 * (i as f32 * 0.35).sin() * (1.0 + (i as f32 * 0.002).sin()) / 2.0));
        audio.extend(vec![0.0; 8_000]);
        audio
    }

    fn options(pipeline: Pipeline) -> Options {
        Options { pipeline, conditions: vec![Condition::clean()], detect: false, languages: vec![], verbose: false, pieces: None }
    }

    #[test]
    fn the_oracle_scores_zero_and_silence_scores_everything_wrong() {
        let oracle = engine::parse("oracle").unwrap();
        let silence = engine::parse("silence").unwrap();
        let c = clip("send the report today");
        let good = run_clip(&*oracle, &c, &speechlike(), 16_000, &Condition::clean(), &options(Pipeline::Raw));
        assert_eq!(good.words.errors(), 0);
        let bad = run_clip(&*silence, &c, &speechlike(), 16_000, &Condition::clean(), &options(Pipeline::Raw));
        assert_eq!((bad.words.del, bad.words.rate()), (4, 1.0));
    }

    #[test]
    fn a_clip_with_no_speech_is_marked_and_counts_as_all_deleted() {
        let oracle = engine::parse("oracle").unwrap();
        let result = run_clip(&*oracle, &clip("hello world"), &vec![0.0; 32_000], 16_000, &Condition::clean(), &options(Pipeline::Dsp));
        assert!(result.no_speech);
        assert_eq!(result.words.del, 2);
    }

    #[test]
    #[cfg(unix)]
    fn an_engine_error_is_recorded_not_fatal() {
        let failing = engine::parse("cmd:exit 1").unwrap();
        let result = run_clip(&*failing, &clip("hello"), &speechlike(), 16_000, &Condition::clean(), &options(Pipeline::Raw));
        assert!(result.error.is_some());
        assert_eq!(result.words.del, 1);
    }

    #[test]
    fn a_clip_with_a_pause_is_transcribed_in_two_pieces() {
        let engine = engine::parse("cmd:echo word").unwrap();
        let tone = |seconds: usize| (0..seconds * 16_000).map(|i| 0.3 * (i as f32 * 0.35).sin() * (1.0 + (i as f32 * 0.002).sin()) / 2.0).collect::<Vec<f32>>();
        let audio = [tone(7), vec![0.0; 16_000], tone(2)].concat();
        let options = Options { pieces: Some(PieceRules::default()), ..options(Pipeline::Dsp) };
        let result = run_clip(&*engine, &clip("word word"), &audio, 16_000, &Condition::clean(), &options);
        assert_eq!((result.pieces, result.hypothesis.as_str()), (2, "word word"));
        assert!(result.work_ms >= result.ms);
    }

    #[test]
    fn audio_length_is_the_original_clip_not_the_padded_one() {
        let oracle = engine::parse("oracle").unwrap();
        let noisy = conditions::parse("-20dB+fan").unwrap().remove(0);
        let result = run_clip(&*oracle, &clip("x"), &speechlike(), 16_000, &noisy, &options(Pipeline::Raw));
        assert_eq!(result.audio_ms, 2_000);
        assert_eq!(result.condition, "-20dB+fan");
    }
}
