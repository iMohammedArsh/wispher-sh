//! AI4Bharat's IndicConformer (a NeMo Conformer-CTC exported to ONNX), used for the
//! languages Whisper spells badly. It only transcribes: detecting the language stays
//! with Whisper. It writes no punctuation and takes no vocabulary prompt.
//!
//! A pack is a folder holding `model.onnx` (or the less accurate `model.int8.onnx`) and `vocab.txt`
//! (`token id` per line, the CTC blank last). `scripts/get-malayalam-model.sh` fetches it.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use ort::environment::Environment;
use ort::session::builder::AutoDevicePolicy;
use ort::session::Session;
use ort::value::Tensor;
use realfft::{RealFftPlanner, RealToComplex};

use crate::error::{AppError, AppResult};

// NeMo's `AudioToMelSpectrogramPreprocessor` settings. The model was trained on
// exactly these features, so none of them is a tuning knob.
const SAMPLE_RATE: f32 = 16_000.0;
const FFT: usize = 512;
const WINDOW: usize = 400;
const HOP: usize = 160;
const MELS: usize = 80;
const BINS: usize = FFT / 2 + 1;
const PREEMPHASIS: f32 = 0.97;

pub struct Conformer {
    path: PathBuf,
    session: Session,
    vocab: Vec<String>,
    features: Features,
}

impl Conformer {
    pub fn load(dir: &Path) -> AppResult<Self> {
        let started = std::time::Instant::now();
        let model = ["model.onnx", "model.int8.onnx"]
            .map(|name| dir.join(name))
            .into_iter()
            .find(|path| path.is_file())
            .ok_or_else(|| failed(format!("no model in {}", dir.display())))?;
        let vocab = parse_vocab(&std::fs::read_to_string(dir.join("vocab.txt")).map_err(failed)?)?;
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
        // The CPU is already far faster than speech here. Left to itself, macOS splits
        // the model across CoreML: slower to load, and not the arithmetic that was measured.
        let session = Session::builder(environment()?)
            .map_err(failed)?
            .with_auto_device(AutoDevicePolicy::PreferCPU)
            .map_err(failed)?
            .with_intra_threads(threads)
            .map_err(failed)?
            .commit_from_file(&model)
            .map_err(failed)?;
        tracing::info!("Loaded conformer model {} in {:?}", model.display(), started.elapsed());
        Ok(Self { path: dir.to_path_buf(), session, vocab, features: Features::new() })
    }

    pub fn dir(&self) -> &Path {
        &self.path
    }

    /// 16 kHz mono speech to text.
    pub fn transcribe(&mut self, samples: &[f32]) -> AppResult<String> {
        // Shorter than one window there is nothing to hear.
        if samples.len() < WINDOW {
            return Ok(String::new());
        }
        let (mel, frames) = self.features.compute(samples);
        let signal = Tensor::from_array(([1, MELS, frames], mel)).map_err(failed)?;
        let length = Tensor::from_array(([1], vec![frames as i64])).map_err(failed)?;
        let outputs = self.session.run(ort::inputs!["audio_signal" => signal, "length" => length]).map_err(failed)?;
        let (shape, scores) = outputs["logprobs"].try_extract_tensor::<f32>().map_err(failed)?;
        let classes = shape.last().map_or(0, |&n| n as usize);
        if classes != self.vocab.len() {
            return Err(failed(format!("the model has {classes} outputs but vocab.txt lists {}", self.vocab.len())));
        }
        Ok(decode_ctc(scores, &self.vocab))
    }
}

/// ONNX Runtime's process-wide state, with its telemetry off: nothing about a
/// dictation leaves this computer.
fn environment() -> AppResult<&'static Environment> {
    static ENVIRONMENT: OnceLock<Environment> = OnceLock::new();
    if let Some(environment) = ENVIRONMENT.get() {
        return Ok(environment);
    }
    let environment = ort::environment::init().with_telemetry(false).build().map_err(failed)?;
    Ok(ENVIRONMENT.get_or_init(|| environment))
}

fn failed(error: impl std::fmt::Display) -> AppError {
    AppError::Transcription(format!("conformer: {error}"))
}

fn parse_vocab(text: &str) -> AppResult<Vec<String>> {
    text.lines()
        .filter(|line| !line.is_empty())
        .enumerate()
        .map(|(index, line)| match line.rsplit_once(' ') {
            Some((token, id)) if id.parse() == Ok(index) => Ok(token.to_string()),
            _ => Err(failed(format!("vocab.txt line {} is not `token id`", index + 1))),
        })
        .collect()
}

/// Greedy CTC: the best class per frame, repeats merged, blanks (the last class) dropped.
fn decode_ctc(scores: &[f32], vocab: &[String]) -> String {
    let blank = vocab.len() - 1;
    let mut previous = blank;
    let mut text = String::new();
    for frame in scores.chunks_exact(vocab.len()) {
        let best = (0..frame.len()).max_by(|&a, &b| frame[a].total_cmp(&frame[b])).unwrap_or(blank);
        if best != previous && best != blank && vocab[best] != "<unk>" {
            text.push_str(&vocab[best]);
        }
        previous = best;
    }
    tidy(&text)
}

const ANUSVARA: char = '\u{0D02}';
const VIRAMA: char = '\u{0D4D}';

/// The letter a Malayalam vowel sign stands for when it opens a word.
fn independent_vowel(sign: char) -> Option<char> {
    Some(match sign {
        '\u{0D3E}' => 'ആ',
        '\u{0D3F}' => 'ഇ',
        '\u{0D40}' => 'ഈ',
        '\u{0D41}' => 'ഉ',
        '\u{0D42}' => 'ഊ',
        '\u{0D43}' => 'ഋ',
        '\u{0D46}' => 'എ',
        '\u{0D47}' => 'ഏ',
        '\u{0D48}' => 'ഐ',
        '\u{0D4A}' => 'ഒ',
        '\u{0D4B}' => 'ഓ',
        '\u{0D4C}' | '\u{0D57}' => 'ഔ',
        _ => return None,
    })
}

/// Word marks to spaces, and the spellings people actually type. In fast, everyday
/// speech the model also writes sequences Malayalam has no way to spell, mostly
/// where two words run together (`ഇങ്ങനെൊരു`); those are repaired here. Spoken
/// forms that can be spelled (`വെച്ചാല്`) are left as they were said.
fn tidy(text: &str) -> String {
    // Two-part vowel signs as one character, and ന്റ the common way: the model writes
    // it as chillu N + virama + RRA, which many fonts and searches miss.
    let text = text
        .replace('▁', " ")
        .replace("\u{0D46}\u{0D3E}", "\u{0D4A}")
        .replace("\u{0D47}\u{0D3E}", "\u{0D4B}")
        .replace("\u{0D46}\u{0D57}", "\u{0D4C}")
        .replace("\u{0D7B}\u{0D4D}\u{0D31}", "\u{0D28}\u{0D4D}\u{0D31}");
    let mut out = String::with_capacity(text.len());
    for c in text.trim().chars() {
        let last = out.chars().next_back().unwrap_or(' ');
        let chillu = ('\u{0D7A}'..='\u{0D7F}').contains(&last);
        if let Some(vowel) = independent_vowel(c) {
            if c == last {
                continue;
            }
            if last == VIRAMA {
                // The vowel sign takes the virama's place.
                out.pop();
            } else if independent_vowel(last).is_some() || last == ANUSVARA || chillu {
                // Nothing can follow these but a new word.
                out.push(' ');
                out.push(vowel);
                continue;
            } else if last == ' ' {
                out.push(vowel);
                continue;
            }
        } else if (c == VIRAMA && (last == VIRAMA || chillu)) || (c == ' ' && last == ' ') {
            continue;
        } else if ('\u{0D15}'..='\u{0D39}').contains(&c) && !matches!(c, 'യ' | 'ര') && out.ends_with("ര\u{0D4D}") {
            // Before a consonant ര് is written ർ (ര്യ stays).
            out.truncate(out.len() - "ര\u{0D4D}".len());
            out.push('ർ');
        }
        out.push(c);
    }
    out
}

/// Log-mel features, normalised per band over the clip.
struct Features {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    filters: Vec<Vec<f32>>,
}

impl Features {
    fn new() -> Self {
        let offset = (FFT - WINDOW) / 2;
        let mut window = vec![0.0; FFT];
        for n in 0..WINDOW {
            window[offset + n] = 0.5 - 0.5 * (std::f32::consts::TAU * n as f32 / (WINDOW - 1) as f32).cos();
        }
        Self { fft: RealFftPlanner::new().plan_fft_forward(FFT), window, filters: mel_filters() }
    }

    /// (`MELS` × frames values, band by band; frames)
    fn compute(&self, samples: &[f32]) -> (Vec<f32>, usize) {
        let mut signal = vec![0.0; FFT / 2];
        signal.push(samples[0]);
        signal.extend(samples.windows(2).map(|w| w[1] - PREEMPHASIS * w[0]));
        signal.resize(signal.len() + FFT / 2, 0.0);
        let frames = 1 + (signal.len() - FFT) / HOP;
        let mut mel = vec![0.0; MELS * frames];
        let mut input = self.fft.make_input_vec();
        let mut spectrum = self.fft.make_output_vec();
        let mut power = [0.0_f32; BINS];
        for t in 0..frames {
            for (i, value) in input.iter_mut().enumerate() {
                *value = signal[t * HOP + i] * self.window[i];
            }
            // The buffers come from the planner, so their sizes always match.
            let _ = self.fft.process(&mut input, &mut spectrum);
            for (p, c) in power.iter_mut().zip(&spectrum) {
                *p = c.norm_sqr();
            }
            for (band, filter) in self.filters.iter().enumerate() {
                let energy: f32 = filter.iter().zip(&power).map(|(f, p)| f * p).sum();
                mel[band * frames + t] = (energy + 2.0_f32.powi(-24)).ln();
            }
        }
        for band in mel.chunks_exact_mut(frames) {
            let mean = band.iter().sum::<f32>() / frames as f32;
            let variance = band.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / (frames.max(2) - 1) as f32;
            let scale = 1.0 / (variance.sqrt() + 1e-5);
            band.iter_mut().for_each(|v| *v = (*v - mean) * scale);
        }
        (mel, frames)
    }
}

/// Triangular filters on the Slaney mel scale, area-normalised (librosa's default).
fn mel_filters() -> Vec<Vec<f32>> {
    // Linear up to 1 kHz (15 mel), logarithmic above.
    let step = 6.4_f32.ln() / 27.0;
    let to_mel = |hz: f32| if hz < 1000.0 { hz * 3.0 / 200.0 } else { 15.0 + (hz / 1000.0).ln() / step };
    let to_hz = |mel: f32| if mel < 15.0 { mel * 200.0 / 3.0 } else { 1000.0 * ((mel - 15.0) * step).exp() };
    let top = to_mel(SAMPLE_RATE / 2.0);
    let edges: Vec<f32> = (0..MELS + 2).map(|i| to_hz(top * i as f32 / (MELS + 1) as f32)).collect();
    edges
        .windows(3)
        .map(|edge| {
            let (low, mid, high) = (edge[0], edge[1], edge[2]);
            (0..BINS)
                .map(|bin| {
                    let hz = bin as f32 * SAMPLE_RATE / FFT as f32;
                    let rise = (hz - low) / (mid - low);
                    let fall = (high - hz) / (high - mid);
                    rise.min(fall).max(0.0) * 2.0 / (high - low)
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vocab() -> Vec<String> {
        parse_vocab("<unk> 0\n▁ന 1\nി 2\n▁ 3\n<blk> 4\n").unwrap()
    }

    /// One frame per id, with that class scoring highest.
    fn frames(ids: &[usize]) -> Vec<f32> {
        ids.iter().flat_map(|&id| (0..5).map(move |class| if class == id { 0.0 } else { -9.0 })).collect()
    }

    #[test]
    fn ctc_merges_repeats_and_drops_blanks_and_unknowns() {
        assert_eq!(decode_ctc(&frames(&[4, 1, 1, 4, 2, 2, 0, 3, 1, 4]), &vocab()), "നി ന");
        assert_eq!(decode_ctc(&frames(&[1, 2, 4, 2]), &vocab()), "നി", "a doubled vowel sign is written once");
        assert_eq!(decode_ctc(&frames(&[4, 4]), &vocab()), "");
    }

    #[test]
    fn a_vocabulary_out_of_order_is_refused() {
        assert!(parse_vocab("a 1\nb 0\n").is_err());
    }

    #[test]
    fn chillu_nta_is_written_the_common_way() {
        assert_eq!(tidy("▁ഇതി\u{0D7B}\u{0D4D}\u{0D31}െ"), "ഇതി\u{0D28}\u{0D4D}\u{0D31}െ");
    }

    #[test]
    fn spellings_malayalam_cannot_write_are_repaired() {
        for (heard, written) in [
            ("ഇങ്ങനെ\u{0D4A}രു", "ഇങ്ങനെ ഒരു"),
            ("പുറകിൽ\u{0D41}ണ്ട്", "പുറകിൽ ഉണ്ട്"),
            ("\u{0D47}ബിൾ", "ഏബിൾ"),
            ("കുത്ത്\u{0D41}", "കുത്തു"),
            ("നിർ\u{0D4D}മാണം", "നിർമാണം"),
            ("സ്പോര്ട്സ്", "സ്പോർട്സ്"),
            ("വേറ\u{0D46}\u{0D3E}രു", "വേറൊരു"),
        ] {
            assert_eq!(tidy(heard), written, "{heard}");
        }
        for kept in ["ഭാര്യ ആണ്", "വെച്ചാല് അവര്", "meeting at 5"] {
            assert_eq!(tidy(kept), kept);
        }
    }

    #[test]
    fn features_have_80_bands_per_10_ms_and_are_normalised() {
        let tone: Vec<f32> = (0..16_000).map(|i| (i as f32 * 0.3).sin() * if i < 8_000 { 0.5 } else { 0.01 }).collect();
        let (mel, frames) = Features::new().compute(&tone);
        assert_eq!((frames, mel.len()), (101, 80 * 101));
        let mean: f32 = mel[..frames].iter().sum::<f32>() / frames as f32;
        assert!(mean.abs() < 1e-3, "{mean}");
        assert!(mel_filters().iter().all(|f| f.iter().sum::<f32>() > 0.0), "no empty band");
    }
}
