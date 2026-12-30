//! Who said what in a meeting: the audio is cut into turns, one for each change of
//! voice, and each turn is given a number ("Voice 1", "Voice 2"). All on this device.
//!
//! Nothing is kept: the audio is dropped as soon as it has been written down, and the
//! voice prints (numbers that describe how someone sounds) live in memory only until
//! the meeting ends. They are never saved or sent anywhere.
//!
//! Two small models do the listening: pyannote segmentation 3.0 (MIT) finds who is
//! speaking when, and 3D-Speaker's CAM++ (Apache 2.0) makes the voice prints. They
//! are downloaded the first time they are asked for.

#[cfg_attr(not(feature = "voices"), allow(dead_code))]
mod fbank;
mod group;
#[cfg(feature = "voices")]
mod onnx;
mod turns;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::error::{AppError, AppResult};
use group::Voices;
pub use turns::Turn;

/// What the speech model looks at in one go.
pub(crate) const WINDOW: usize = 10 * 16_000;

/// The length of audio a voice print is made from: 300 feature frames.
pub(crate) const PRINT_SAMPLES: usize = fbank::samples_for(300);

/// A long turn is printed in this many places and averaged.
const MOST_PRINTS_PER_TURN: usize = 4;

/// The two models. A trait so tests can stand in for them.
pub trait VoiceModel: Send + Sync {
    /// For each frame of `window` (exactly [`WINDOW`] samples), who is speaking:
    /// one of the speech model's seven classes.
    fn frames(&self, window: &[f32]) -> AppResult<Vec<usize>>;
    /// The voice print of `samples` (exactly [`PRINT_SAMPLES`] of 16 kHz audio).
    fn print(&self, samples: &[f32]) -> AppResult<Vec<f32>>;
}

/// Where the engine gets the models from; `None` when voices can't be told apart here
/// (not downloaded), and the meeting is written without labels.
pub trait VoiceModels: Send + Sync {
    /// May take a moment (the models are read from disk): call it off the async thread.
    fn open(&self) -> Option<Arc<dyn VoiceModel>>;
}

/// The models downloaded to this device.
pub struct Installed;

impl VoiceModels for Installed {
    fn open(&self) -> Option<Arc<dyn VoiceModel>> {
        #[cfg(feature = "voices")]
        {
            if !installed() {
                return None;
            }
            match onnx::Onnx::load(&path(&SEGMENTATION), &path(&PRINTS)) {
                Ok(model) => return Some(Arc::new(model)),
                Err(error) => tracing::warn!("Voices can't be told apart: {error}"),
            }
        }
        None
    }
}

/// The voices of one meeting.
pub struct Meeting {
    model: Arc<dyn VoiceModel>,
    voices: Voices,
    /// How long each print's turn was, by print number.
    seconds: Vec<f32>,
}

impl Meeting {
    pub fn new(model: Arc<dyn VoiceModel>) -> Self {
        Self { model, voices: Voices::default(), seconds: Vec::new() }
    }

    /// Cut a piece of the meeting (16 kHz) into turns. They cover all of it, in order.
    /// Voices are judged on everything heard so far, this piece included.
    /// No turns means nobody was heard.
    pub fn turns(&mut self, samples: &[f32]) -> AppResult<Vec<Turn>> {
        let mut heard = Vec::new();
        let mut covered = 0;
        while covered < samples.len() {
            // The last window ends where the audio does, so it sees ten whole seconds.
            let offset = covered.min(samples.len().saturating_sub(WINDOW));
            let mut window = samples[offset..(offset + WINDOW).min(samples.len())].to_vec();
            window.resize(WINDOW, 0.0);
            let classes = self.model.frames(&window)?;
            for stretch in turns::stretches(&classes, offset, covered, samples.len()) {
                let print = self.print_of(samples, &stretch)?;
                let seconds = (stretch.end - stretch.start) as f32 / 16_000.0;
                let number = self.voices.add(print, seconds);
                self.seconds.push(seconds);
                heard.push((stretch, number));
            }
            covered = offset + WINDOW;
        }
        let voices = self.voices.settle();
        let heard: Vec<_> = heard.into_iter().map(|(stretch, number)| (stretch, number, voices[number])).collect();
        Ok(turns::turns(&heard, samples.len()))
    }

    /// The voice (from 0) of the turn holding these prints, going by `settled`.
    pub fn voice_of(&self, prints: &[usize], settled: &[usize]) -> usize {
        let mut heard: Vec<(usize, f32)> = Vec::new();
        for &number in prints {
            let (Some(&voice), Some(&seconds)) = (settled.get(number), self.seconds.get(number)) else { continue };
            match heard.iter_mut().find(|(v, _)| *v == voice) {
                Some((_, total)) => *total += seconds,
                None => heard.push((voice, seconds)),
            }
        }
        heard.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |(v, _)| v)
    }

    /// Each print's voice, worked out from everything heard so far.
    pub fn settle(&self) -> Vec<usize> {
        self.voices.settle()
    }

    fn print_of(&self, samples: &[f32], stretch: &turns::Stretch) -> AppResult<Vec<f32>> {
        let mut audio: Vec<f32> = stretch.alone.iter().flat_map(|&(a, b)| samples[a..b].iter().copied()).collect();
        // Mostly talked over: the whole of it is better than a scrap.
        if audio.len() < 8_000 {
            audio = samples[stretch.start..stretch.end].to_vec();
        }
        if audio.len() <= PRINT_SAMPLES {
            // Said again until it is long enough.
            let tiled: Vec<f32> = audio.iter().copied().cycle().take(PRINT_SAMPLES).collect();
            return self.model.print(&tiled);
        }
        let places = audio.len().div_ceil(PRINT_SAMPLES).min(MOST_PRINTS_PER_TURN);
        let mut sum: Vec<f32> = Vec::new();
        for place in 0..places {
            let at = (audio.len() - PRINT_SAMPLES) * place / (places - 1).max(1);
            let print = self.model.print(&audio[at..at + PRINT_SAMPLES])?;
            sum.resize(print.len(), 0.0);
            let length = print.iter().map(|v| v * v).sum::<f32>().sqrt().max(f32::EPSILON);
            sum.iter_mut().zip(&print).for_each(|(s, v)| *s += v / length);
        }
        Ok(sum)
    }
}

// ---- the model files -----------------------------------------------------------

struct File {
    name: &'static str,
    url: &'static str,
    bytes: u64,
    /// The file as it was when tried. A different one is not used.
    sha256: &'static str,
}

const SEGMENTATION: File = File {
    name: "voices-segmentation.onnx",
    url: "https://huggingface.co/csukuangfj/sherpa-onnx-pyannote-segmentation-3-0/resolve/main/model.onnx",
    bytes: 5_992_913,
    sha256: "220ad67ca923bef2fa91f2390c786097bf305bceb5e261d4af67b38e938e1079",
};

const PRINTS: File = File {
    name: "voices-prints.onnx",
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/3dspeaker_speech_campplus_sv_zh_en_16k-common_advanced.onnx",
    bytes: 28_281_165,
    sha256: "53cab20ba8f2eb2f6e2d89ecc18e88ef3222169b61b4419cbc13666744a4574b",
};

/// What the download is, for the button that asks.
pub const DOWNLOAD_MB: u32 = ((SEGMENTATION.bytes + PRINTS.bytes) / 1_000_000) as u32;

fn path(file: &File) -> PathBuf {
    crate::paths::models_dir().join(file.name)
}

/// Whether this build can tell voices apart at all.
pub const SUPPORTED: bool = cfg!(feature = "voices");

pub fn installed() -> bool {
    SUPPORTED && [&SEGMENTATION, &PRINTS].iter().all(|f| std::fs::metadata(path(f)).is_ok_and(|m| m.len() == f.bytes))
}

/// Download whichever of the two models is missing, reporting progress in 0..1.
/// An interrupted download is resumed the next time.
pub async fn download(cancel: Arc<AtomicBool>, mut progress: impl FnMut(f32)) -> AppResult<()> {
    let total = (SEGMENTATION.bytes + PRINTS.bytes) as f32;
    let mut done = 0;
    for file in [&SEGMENTATION, &PRINTS] {
        let target = path(file);
        if !std::fs::metadata(&target).is_ok_and(|m| m.len() == file.bytes) {
            let before = done as f32;
            crate::stt::models::fetch(file.url, &target, file.bytes, &cancel, Duration::from_secs(30), |part| {
                progress((before + part * file.bytes as f32) / total);
            })
            .await?;
            let checked = target.clone();
            let found = tokio::task::spawn_blocking(move || sha256(&checked)).await.map_err(|e| AppError::Model(e.to_string()))??;
            if found != file.sha256 {
                let _ = std::fs::remove_file(&target);
                return Err(AppError::Model("the downloaded file isn't the one expected".into()));
            }
        }
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        done += file.bytes;
    }
    progress(1.0);
    Ok(())
}

pub fn delete() -> AppResult<()> {
    for file in [&SEGMENTATION, &PRINTS] {
        if path(file).is_file() {
            std::fs::remove_file(path(file))?;
        }
    }
    Ok(())
}

fn sha256(file: &std::path::Path) -> AppResult<String> {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    std::io::copy(&mut std::fs::File::open(file)?, &mut hasher)?;
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// "Hears" a voice from how loud the audio is: quiet, middling or loud.
    pub(crate) struct ByLoudness;

    fn level(samples: &[f32]) -> usize {
        let loud = samples.iter().fold(0.0_f32, |m, s| m.max(s.abs()));
        match loud {
            l if l < 0.05 => 0,
            l if l < 0.3 => 1,
            l if l < 0.6 => 2,
            _ => 3,
        }
    }

    impl VoiceModel for ByLoudness {
        fn frames(&self, window: &[f32]) -> AppResult<Vec<usize>> {
            Ok((0..(WINDOW - turns::FRAME_FROM) / turns::FRAME_LEN)
                .map(|f| {
                    let start = turns::FRAME_FROM + f * turns::FRAME_LEN;
                    level(&window[start..start + turns::FRAME_LEN])
                })
                .collect())
        }

        fn print(&self, samples: &[f32]) -> AppResult<Vec<f32>> {
            let mut print = vec![0.0; 3];
            print[level(samples).saturating_sub(1)] = 1.0;
            Ok(print)
        }
    }

    /// The fake models, as the engine is given them.
    pub(crate) struct Fake;

    impl VoiceModels for Fake {
        fn open(&self) -> Option<Arc<dyn VoiceModel>> {
            Some(Arc::new(ByLoudness))
        }
    }

    fn audio(parts: &[(f32, usize)]) -> Vec<f32> {
        parts.iter().flat_map(|&(loud, seconds)| vec![loud; seconds * 16_000]).collect()
    }

    #[test]
    fn the_same_voice_keeps_its_number_across_pieces() {
        let mut meeting = Meeting::new(Arc::new(ByLoudness));
        let first = meeting.turns(&audio(&[(0.2, 6), (0.0, 1), (0.5, 6), (0.0, 1), (0.2, 4)])).unwrap();
        let second = meeting.turns(&audio(&[(0.5, 5), (0.0, 1), (0.8, 5), (0.2, 12)])).unwrap();
        let settled = meeting.settle();
        let voices = |turns: &[Turn]| turns.iter().map(|t| meeting.voice_of(&t.prints, &settled)).collect::<Vec<_>>();
        assert_eq!(voices(&first), [0, 1, 0]);
        assert_eq!(voices(&second), [1, 2, 0]);
        assert_eq!((first.last().unwrap().end, second.last().unwrap().end), (18 * 16_000, 23 * 16_000));
        assert!(meeting.turns(&audio(&[(0.0, 3)])).unwrap().is_empty());
    }

    /// Needs the models and a recording:
    /// `HAMS_VOICES_DIR=… HAMS_TEST_WAV=… cargo test -p hams-core --release real_voices -- --ignored --nocapture`
    #[cfg(feature = "voices")]
    #[test]
    #[ignore]
    fn real_voices() {
        let dir = PathBuf::from(std::env::var("HAMS_VOICES_DIR").expect("HAMS_VOICES_DIR"));
        let model = onnx::Onnx::load(&dir.join(SEGMENTATION.name), &dir.join(PRINTS.name)).unwrap();
        let model: Arc<dyn VoiceModel> = Arc::new(model);
        for file in std::env::var("HAMS_TEST_WAV").expect("HAMS_TEST_WAV").split(',') {
            let bytes = std::fs::read(file).unwrap();
            let samples: Vec<f32> = bytes[44..].chunks_exact(2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0).collect();
            let mut meeting = Meeting::new(Arc::clone(&model));
            let started = std::time::Instant::now();
            // Half a minute at a time, as a meeting is heard.
            let mut turns = Vec::new();
            for (i, piece) in samples.chunks(30 * 16_000).enumerate() {
                turns.extend(meeting.turns(piece).unwrap().into_iter().map(|t| (i * 30 * 16_000 + t.start, i * 30 * 16_000 + t.end, t.prints)));
            }
            let settled = meeting.settle();
            let line = |voices: &[usize]| {
                turns.iter().map(|(a, b, p)| format!("[{}-{} V{}]", a / 16_000, b / 16_000, meeting.voice_of(p, voices) + 1)).collect::<Vec<_>>().join(" ")
            };
            let people = settled.iter().max().map_or(0, |m| m + 1);
            println!("{}: {}s in {:?}, {people} voices", file.rsplit('/').next().unwrap(), samples.len() / 16_000, started.elapsed());
            println!("  {}", line(&settled));
        }
    }

    #[tokio::test]
    #[ignore]
    async fn the_download_is_the_expected_files() {
        download(Arc::new(AtomicBool::new(false)), |_| {}).await.unwrap();
        assert!(installed());
    }
}
