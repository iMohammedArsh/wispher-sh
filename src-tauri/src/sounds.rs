//! The two soft sounds: listening has started, and it has stopped. Made here, so there is no
//! file to ship, and played on the default output, which is open only while one plays.
//!
//! Timing matters more than the sound. A key tapped by accident, or held for a combination,
//! makes no noise, and neither sound lands in the recording: the start one is short and soft,
//! and the stop one waits until the microphone is closed.

use std::sync::Arc;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use parking_lot::Mutex;

/// A press that ends sooner than this stays silent.
const START_AFTER: Duration = Duration::from_millis(180);
/// The recorder keeps listening 150 ms after release (`audio::push`), then closes the stream.
const STOP_AFTER: Duration = Duration::from_millis(230);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    Start,
    Stop,
}

#[derive(Default)]
struct State {
    listening: bool,
    /// Counts recordings, so a late start sound knows its recording is over.
    recording: u64,
    /// The start sound was played, so the stop one is owed.
    sounded: bool,
}

pub struct Cues {
    state: Arc<Mutex<State>>,
    play: Arc<dyn Fn(Cue) + Send + Sync>,
}

impl Default for Cues {
    fn default() -> Self {
        Self::new(play)
    }
}

impl Cues {
    fn new(play: impl Fn(Cue) + Send + Sync + 'static) -> Self {
        Self { state: Arc::default(), play: Arc::new(play) }
    }

    /// Told on every status. `listening` is a dictation or command recording; `wanted` is the
    /// setting.
    pub fn follow(&self, listening: bool, wanted: bool) {
        let mut state = self.state.lock();
        if state.listening == listening {
            return;
        }
        state.listening = listening;
        if listening {
            state.recording += 1;
            state.sounded = false;
            if !wanted {
                return;
            }
            let (recording, shared, play) = (state.recording, Arc::clone(&self.state), Arc::clone(&self.play));
            std::thread::spawn(move || {
                std::thread::sleep(START_AFTER);
                {
                    let mut state = shared.lock();
                    if !state.listening || state.recording != recording {
                        return;
                    }
                    state.sounded = true;
                }
                play(Cue::Start);
            });
        } else if std::mem::take(&mut state.sounded) {
            let play = Arc::clone(&self.play);
            std::thread::spawn(move || {
                std::thread::sleep(STOP_AFTER);
                play(Cue::Stop);
            });
        }
    }
}

/// Two short notes, rising to start and falling to stop, faded so they don't click.
fn tone(cue: Cue, rate: u32) -> Vec<f32> {
    const NOTE_SECONDS: f32 = 0.045;
    const LOUDNESS: f32 = 0.09;
    let notes: [f32; 2] = match cue {
        Cue::Start => [660.0, 880.0],
        Cue::Stop => [880.0, 660.0],
    };
    let length = (rate as f32 * NOTE_SECONDS) as usize;
    notes
        .into_iter()
        .flat_map(|hz| {
            (0..length).map(move |i| {
                let fade = (std::f32::consts::PI * i as f32 / length as f32).sin();
                (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin() * fade * LOUDNESS
            })
        })
        .collect()
}

/// Play one cue on the default output. Blocks for as long as it sounds, so it is only
/// called from a cue's own thread. A computer with no output just stays quiet.
fn play(cue: Cue) {
    let Some(device) = cpal::default_host().default_output_device() else { return };
    let Ok(supported) = device.default_output_config() else { return };
    let channels = supported.channels() as usize;
    let rate = supported.sample_rate().0;
    let config: cpal::StreamConfig = supported.config();
    let samples = tone(cue, rate);
    let length = Duration::from_secs_f32(samples.len() as f32 / rate.max(1) as f32);

    macro_rules! build {
        ($t:ty) => {{
            let mut left = samples.into_iter();
            device.build_output_stream(
                &config,
                move |data: &mut [$t], _: &cpal::OutputCallbackInfo| {
                    for frame in data.chunks_mut(channels.max(1)) {
                        frame.fill(<$t as cpal::Sample>::from_sample(left.next().unwrap_or(0.0)));
                    }
                },
                |error| tracing::debug!("Sound output error: {error}"),
                None,
            )
        }};
    }
    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => build!(f32),
        cpal::SampleFormat::I16 => build!(i16),
        cpal::SampleFormat::I32 => build!(i32),
        cpal::SampleFormat::U16 => build!(u16),
        other => return tracing::debug!("No sound for output format {other:?}"),
    };
    match stream {
        Ok(stream) if stream.play().is_ok() => {
            // The device plays a little behind what it is handed.
            std::thread::sleep(length + Duration::from_millis(250));
        }
        _ => tracing::debug!("The sound could not be played"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listening() -> (Cues, Arc<Mutex<Vec<Cue>>>) {
        let played = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&played);
        (Cues::new(move |cue| log.lock().push(cue)), played)
    }

    fn wait() {
        std::thread::sleep(START_AFTER.max(STOP_AFTER) + Duration::from_millis(150));
    }

    #[test]
    fn a_recording_sounds_once_at_each_end() {
        let (cues, played) = listening();
        cues.follow(true, true);
        // Going hands-free sends another "recording" status.
        cues.follow(true, true);
        wait();
        cues.follow(false, true);
        cues.follow(false, true);
        wait();
        assert_eq!(*played.lock(), vec![Cue::Start, Cue::Stop]);
    }

    #[test]
    fn a_tap_and_a_switched_off_setting_are_silent() {
        let (cues, played) = listening();
        cues.follow(true, true);
        cues.follow(false, true);
        cues.follow(true, false);
        wait();
        cues.follow(false, false);
        wait();
        assert!(played.lock().is_empty());
    }

    /// On speakers the microphone hears the start sound. Alone, it must not count as speech.
    #[test]
    fn the_start_sound_is_not_taken_for_speech() {
        let mut heard = vec![0.0005_f32; 8_000];
        heard.extend(tone(Cue::Start, 16_000));
        heard.extend(vec![0.0005_f32; 24_000]);
        assert!(!hams_core::audio::dsp::prepare(&heard, 16_000).has_speech);
    }
}
