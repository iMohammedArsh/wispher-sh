//! The one [`Recorder`], used on every platform. The platform captures audio
//! itself (desktop: cpal, Android: `AudioRecord`, iOS: `AVAudioEngine`) and hands
//! it over: the engine tells it when to open and close the microphone through
//! [`MicControl`], and the platform pushes mono frames with
//! [`PushRecorder::push`] in between. Buffering, the level meter, the tail after
//! release, the length cap, previews and note chunks all live here, so a change
//! to any of them reaches every platform at once.
//!
//! The microphone is open only while a recording runs.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;

use super::mix::Mixer;
use super::dsp::{self, PieceRules};
use super::{Captured, RawAudio};
use crate::controller::{Recorder, PREVIEW_WINDOW_SECONDS};
use crate::error::AppResult;

/// Extra audio kept after release so the last word isn't clipped.
const TAIL: Duration = Duration::from_millis(150);
/// Hard cap so a forgotten hands-free session can't eat all memory (10 minutes).
const MAX_SECONDS: usize = 600;

/// Opens and closes the platform microphone.
pub trait MicControl: Send + Sync {
    /// Start capturing and pushing frames. `device` is the microphone the user
    /// picked, by name; platforms that can't choose one (phones) ignore it.
    /// Errors (no permission, busy mic) are shown to the user.
    fn start(&self, device: Option<&str>) -> AppResult<()>;
    /// Also capture what the computer plays, delivered through
    /// [`PushRecorder::push_system`] until `stop`. False where it can't be done.
    fn start_system_audio(&self) -> bool {
        false
    }
    /// Stop capturing. Frames pushed after this are ignored.
    fn stop(&self);
}

pub struct PushRecorder {
    mic: Arc<dyn MicControl>,
    samples: Mutex<Vec<f32>>,
    rate: AtomicU32,
    level: AtomicU32,
    capturing: AtomicBool,
    /// Audio arrived with the buffer full and was thrown away (until the next start).
    overflowed: AtomicBool,
    tail: Duration,
    /// Set while the computer's audio is recorded too.
    mixer: Mutex<Option<Mixer>>,
    system_level: AtomicU32,
}

impl PushRecorder {
    pub fn new(mic: Arc<dyn MicControl>) -> Self {
        Self {
            mic,
            samples: Mutex::new(Vec::new()),
            rate: AtomicU32::new(super::TARGET_RATE),
            level: AtomicU32::new(0),
            capturing: AtomicBool::new(false),
            overflowed: AtomicBool::new(false),
            tail: TAIL,
            mixer: Mutex::new(None),
            system_level: AtomicU32::new(0),
        }
    }

    /// Mono frames in -1..1 at `rate` Hz, from the platform's capture thread.
    pub fn push(&self, frames: &[f32], rate: u32) {
        if frames.is_empty() || rate == 0 || !self.capturing.load(Ordering::Acquire) {
            return;
        }
        let mut samples = self.samples.lock();
        let previous_rate = self.rate.swap(rate, Ordering::Relaxed);
        if previous_rate != rate && !samples.is_empty() {
            // The platform changed rate mid-recording (rare: a headset plugged in).
            // Resample what we have so the buffer stays at one rate.
            let converted = dsp::resample(&samples, previous_rate, rate);
            *samples = converted;
        }
        if samples.len() >= rate as usize * MAX_SECONDS {
            self.overflowed.store(true, Ordering::Relaxed);
            return;
        }
        match self.mixer.lock().as_mut() {
            Some(mixer) => samples.extend(mixer.mix(frames, rate)),
            None => samples.extend_from_slice(frames),
        }
        // The meter is the microphone's own, whatever else is mixed in.
        let level = dsp::meter_level(frames);
        drop(samples);
        // Fast attack, slower release, so the meter looks alive but not jittery.
        let previous = f32::from_bits(self.level.load(Ordering::Relaxed));
        let smoothed = if level > previous { level } else { previous * 0.8 + level * 0.2 };
        self.level.store(smoothed.to_bits(), Ordering::Relaxed);
    }

    /// Mono frames of what the computer plays, from the platform's capture thread.
    pub fn push_system(&self, frames: &[f32], rate: u32) {
        if frames.is_empty() || !self.capturing.load(Ordering::Acquire) {
            return;
        }
        if let Some(mixer) = self.mixer.lock().as_mut() {
            mixer.push_other(frames, rate);
            self.system_level.store(dsp::meter_level(frames).to_bits(), Ordering::Relaxed);
        }
    }

    /// 16-bit PCM convenience for platforms that capture `short`s.
    pub fn push_i16(&self, frames: &[i16], rate: u32) {
        let converted: Vec<f32> = frames.iter().map(|&s| s as f32 / 32_768.0).collect();
        self.push(&converted, rate);
    }

    pub fn is_capturing(&self) -> bool {
        self.capturing.load(Ordering::Acquire)
    }

    fn stop_raw(&self, keep_tail: bool) -> Vec<f32> {
        if keep_tail && self.capturing.load(Ordering::Acquire) {
            std::thread::sleep(self.tail);
        }
        self.capturing.store(false, Ordering::Release);
        self.mic.stop();
        self.level.store(0, Ordering::Relaxed);
        *self.mixer.lock() = None;
        self.system_level.store(0, Ordering::Relaxed);
        std::mem::take(&mut *self.samples.lock())
    }
}

impl Recorder for PushRecorder {
    fn lost_audio(&self) -> bool {
        self.overflowed.load(Ordering::Relaxed)
    }

    fn start_with_system_audio(&self, device: Option<&str>) -> AppResult<bool> {
        self.overflowed.store(false, Ordering::Relaxed);
        self.start(device)?;
        *self.mixer.lock() = Some(Mixer::new());
        let started = self.mic.start_system_audio();
        if !started {
            *self.mixer.lock() = None;
        }
        Ok(started)
    }

    fn system_level(&self) -> Option<f32> {
        self.mixer.lock().is_some().then(|| f32::from_bits(self.system_level.load(Ordering::Relaxed)))
    }

    fn start(&self, device: Option<&str>) -> AppResult<()> {
        *self.mixer.lock() = None;
        self.samples.lock().clear();
        self.capturing.store(true, Ordering::Release);
        if let Err(error) = self.mic.start(device) {
            self.capturing.store(false, Ordering::Release);
            return Err(error);
        }
        Ok(())
    }

    fn stop(&self) -> AppResult<Captured> {
        let raw = self.stop_raw(true);
        let rate = self.rate.load(Ordering::Relaxed);
        let mut captured = dsp::prepare(&raw, rate);
        captured.raw = Some(Arc::new(RawAudio { samples: raw, rate }));
        Ok(captured)
    }

    fn cancel(&self) {
        let _ = self.stop_raw(false);
    }

    fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }

    fn snapshot(&self) -> Option<Captured> {
        let rate = self.rate.load(Ordering::Relaxed);
        let tail = {
            let samples = self.samples.lock();
            let keep = (rate as usize * PREVIEW_WINDOW_SECONDS as usize).min(samples.len());
            samples[samples.len() - keep..].to_vec()
        };
        Some(dsp::prepare(&tail, rate))
    }

    fn drain(&self, min_seconds: u32) -> Option<Captured> {
        let rate = self.rate.load(Ordering::Relaxed);
        let chunk = dsp::take_chunk(&mut self.samples.lock(), rate, min_seconds)?;
        Some(prepared(chunk, rate))
    }

    fn drain_at_pause(&self, rules: &PieceRules, first: bool) -> Option<Captured> {
        let rate = self.rate.load(Ordering::Relaxed);
        // Look for the pause in a copy: the capture thread must never wait for it.
        let so_far = {
            let samples = self.samples.lock();
            let enough = rate as usize * (rules.max_s as usize + 3);
            samples[..enough.min(samples.len())].to_vec()
        };
        let cut = dsp::pause_cut(&so_far, rate, rules, first)?;
        let chunk: Vec<f32> = {
            let mut samples = self.samples.lock();
            // Frames are only ever added at the end, so the cut still holds, unless
            // the recording was stopped meanwhile or the microphone changed rate.
            if self.rate.load(Ordering::Relaxed) != rate || samples.len() < cut {
                return None;
            }
            samples.drain(..cut).collect()
        };
        Some(prepared(chunk, rate))
    }
}

/// A piece of a recording still going on, ready for speech-to-text.
fn prepared(chunk: Vec<f32>, rate: u32) -> Captured {
    let mut captured = dsp::prepare(&chunk, rate);
    captured.raw = Some(Arc::new(RawAudio { samples: chunk, rate }));
    captured
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[derive(Default)]
    struct FakeMic {
        open: AtomicUsize,
        fail: AtomicBool,
        /// The microphone each start asked for.
        devices: Mutex<Vec<Option<String>>>,
        /// Whether the computer's audio can be captured.
        call_audio: AtomicBool,
    }
    impl MicControl for FakeMic {
        fn start_system_audio(&self) -> bool {
            self.call_audio.load(Ordering::SeqCst)
        }
        fn start(&self, device: Option<&str>) -> AppResult<()> {
            self.devices.lock().push(device.map(str::to_string));
            if self.fail.load(Ordering::SeqCst) {
                return Err(crate::error::AppError::Audio("no permission".into()));
            }
            self.open.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
        fn stop(&self) {
            let _ = self.open.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1));
        }
    }

    fn recorder() -> (Arc<FakeMic>, PushRecorder) {
        let mic = Arc::new(FakeMic::default());
        let mut recorder = PushRecorder::new(mic.clone());
        recorder.tail = Duration::ZERO;
        (mic, recorder)
    }

    fn tone(seconds: f32, rate: u32) -> Vec<f32> {
        (0..(seconds * rate as f32) as usize).map(|i| (i as f32 * 0.05).sin() * 0.3).collect()
    }

    #[test]
    fn frames_are_kept_only_while_recording() {
        let (mic, recorder) = recorder();
        recorder.push(&tone(0.5, 16_000), 16_000);
        assert!(recorder.samples.lock().is_empty());
        recorder.start(None).unwrap();
        assert_eq!(mic.open.load(Ordering::SeqCst), 1);
        recorder.push(&tone(2.0, 16_000), 16_000);
        assert!(recorder.level() > 0.0);
        let captured = recorder.stop().unwrap();
        assert_eq!(mic.open.load(Ordering::SeqCst), 0);
        assert_eq!(captured.duration_ms, 2_000);
        assert!(captured.has_speech);
        assert_eq!(recorder.level(), 0.0);
    }

    #[test]
    fn the_chosen_microphone_reaches_the_platform() {
        let (mic, recorder) = recorder();
        recorder.start(Some("USB Mic")).unwrap();
        recorder.cancel();
        recorder.start(None).unwrap();
        recorder.cancel();
        assert_eq!(*mic.devices.lock(), vec![Some("USB Mic".to_string()), None]);
    }

    #[test]
    fn a_failed_start_leaves_nothing_capturing() {
        let (mic, recorder) = recorder();
        mic.fail.store(true, Ordering::SeqCst);
        assert!(recorder.start(None).is_err());
        assert!(!recorder.is_capturing());
        recorder.push(&tone(1.0, 16_000), 16_000);
        assert!(recorder.samples.lock().is_empty());
    }

    #[test]
    fn cancel_throws_the_audio_away() {
        let (mic, recorder) = recorder();
        recorder.start(None).unwrap();
        recorder.push_i16(&[1000; 16_000], 16_000);
        recorder.cancel();
        assert_eq!(mic.open.load(Ordering::SeqCst), 0);
        assert!(recorder.samples.lock().is_empty());
    }

    #[test]
    fn a_rate_change_mid_recording_keeps_one_rate() {
        let (_mic, recorder) = recorder();
        recorder.start(None).unwrap();
        recorder.push(&tone(1.0, 48_000), 48_000);
        recorder.push(&tone(1.0, 16_000), 16_000);
        let captured = recorder.stop().unwrap();
        assert!((1_900..=2_100).contains(&captured.duration_ms), "{}", captured.duration_ms);
    }

    #[test]
    fn call_audio_is_mixed_into_the_recording_only_when_asked() {
        let (mic, recorder) = recorder();
        mic.call_audio.store(true, Ordering::SeqCst);
        // An ordinary dictation ignores it.
        recorder.start(None).unwrap();
        recorder.push_system(&tone(1.0, 16_000), 16_000);
        recorder.push(&[0.0; 1_600], 16_000);
        assert!(recorder.system_level().is_none());
        assert!(recorder.samples.lock().iter().all(|&s| s == 0.0));
        recorder.cancel();

        assert!(recorder.start_with_system_audio(None).unwrap());
        recorder.push(&[0.0; 160], 16_000); // the mic's rate is known
        recorder.push_system(&tone(0.2, 16_000), 16_000);
        recorder.push(&[0.0; 1_600], 16_000);
        assert!(recorder.system_level().unwrap() > 0.0);
        assert_eq!(recorder.level(), 0.0, "the meter is the mic's own");
        assert!(recorder.samples.lock().iter().any(|&s| s.abs() > 0.2));
        recorder.cancel();
        assert!(recorder.system_level().is_none());
    }

    #[test]
    fn a_computer_that_cannot_capture_call_audio_records_the_mic() {
        let (mic, recorder) = recorder();
        assert!(!recorder.start_with_system_audio(None).unwrap());
        assert_eq!(mic.open.load(Ordering::SeqCst), 1);
        assert!(recorder.system_level().is_none());
    }

    #[test]
    fn drain_hands_over_chunks_while_recording() {
        let (_mic, recorder) = recorder();
        recorder.start(None).unwrap();
        recorder.push(&tone(5.0, 16_000), 16_000);
        assert!(recorder.drain(10).is_none());
        recorder.push(&tone(6.0, 16_000), 16_000);
        assert!(recorder.drain(10).is_some());
        assert!(recorder.is_capturing());
    }

    #[test]
    fn a_piece_is_taken_at_a_pause_and_recording_goes_on() {
        let (_mic, recorder) = recorder();
        let rules = PieceRules::default();
        recorder.start(None).unwrap();
        recorder.push(&tone(7.0, 16_000), 16_000);
        assert!(recorder.drain_at_pause(&rules, true).is_none(), "still talking");
        recorder.push(&vec![0.0; 16_000], 16_000);
        let piece = recorder.drain_at_pause(&rules, true).unwrap();
        assert!(piece.has_speech);
        let taken = piece.raw.unwrap().samples.len();
        assert!((7 * 16_000..8 * 16_000).contains(&taken), "took {taken}");
        // What is left is the rest of the pause, still being recorded.
        assert_eq!(recorder.samples.lock().len(), 8 * 16_000 - taken);
        assert!(recorder.drain_at_pause(&rules, false).is_none());
        assert!(recorder.is_capturing());
    }
}
