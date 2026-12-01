//! Mixes what the computer plays (the other people on a call) into the mic
//! recording. The mic is the clock: its frames are never delayed or dropped.
//! The other source is resampled to the mic's rate, held in a small buffer to
//! ride out jitter, and replaced by silence whenever it has nothing to give.

use std::collections::VecDeque;

use rubato::{FftFixedIn, Resampler};

/// Wait for this much of the other source before mixing it, so jitter between
/// the two callbacks doesn't punch holes in it.
const PRIME_MS: usize = 50;
/// Never fall further behind the other source than this.
const MAX_BEHIND_MS: usize = 500;
const CHUNK: usize = 1024;

struct Converter {
    from: u32,
    to: u32,
    resampler: FftFixedIn<f32>,
    input: Vec<f32>,
}

#[derive(Default)]
pub struct Mixer {
    pending: VecDeque<f32>,
    /// The mic's rate, once its first frames have arrived.
    rate: u32,
    primed: bool,
    converter: Option<Converter>,
}

impl Mixer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Mono audio from the computer at `rate` Hz.
    pub fn push_other(&mut self, frames: &[f32], rate: u32) {
        if self.rate == 0 || rate == 0 {
            return;
        }
        if rate == self.rate {
            self.pending.extend(frames);
        } else {
            self.convert(frames, rate);
        }
        let most = self.rate as usize * MAX_BEHIND_MS / 1000;
        if self.pending.len() > most {
            let extra = self.pending.len() - most;
            self.pending.drain(..extra);
        }
    }

    fn convert(&mut self, frames: &[f32], from: u32) {
        let to = self.rate;
        if self.converter.as_ref().is_none_or(|c| c.from != from || c.to != to) {
            self.converter = FftFixedIn::<f32>::new(from as usize, to as usize, CHUNK, 2, 1)
                .ok()
                .map(|resampler| Converter { from, to, resampler, input: Vec::new() });
        }
        let Some(converter) = &mut self.converter else { return };
        converter.input.extend_from_slice(frames);
        loop {
            let needed = converter.resampler.input_frames_next();
            if converter.input.len() < needed {
                break;
            }
            if let Ok(out) = converter.resampler.process(&[&converter.input[..needed]], None) {
                self.pending.extend(&out[0]);
            }
            converter.input.drain(..needed);
        }
    }

    /// The mic frames with the computer's audio added.
    pub fn mix(&mut self, mic: &[f32], rate: u32) -> Vec<f32> {
        if rate != self.rate {
            self.rate = rate;
            self.pending.clear();
            self.primed = false;
        }
        if !self.primed {
            if self.pending.len() < mic.len().max(rate as usize * PRIME_MS / 1000) {
                return mic.to_vec();
            }
            self.primed = true;
        }
        // Ran dry: give what's left, then wait for a cushion again.
        if self.pending.len() < mic.len() {
            self.primed = false;
        }
        mic.iter().map(|&s| (s + self.pending.pop_front().unwrap_or(0.0)).clamp(-1.0, 1.0)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    #[test]
    fn the_mic_passes_through_when_there_is_nothing_else() {
        let mut mixer = Mixer::new();
        assert_eq!(mixer.mix(&[0.5; 480], RATE), vec![0.5; 480]);
        assert_eq!(mixer.mix(&[0.5; 480], RATE).len(), 480);
    }

    #[test]
    fn the_two_sources_are_added_once_there_is_a_cushion() {
        let mut mixer = Mixer::new();
        mixer.mix(&[0.0; 480], RATE); // learns the mic's rate
        mixer.push_other(&[0.25; 480], RATE);
        assert_eq!(mixer.mix(&[0.5; 480], RATE)[0], 0.5, "10 ms isn't enough yet");
        mixer.push_other(&vec![0.25; 4_800], RATE);
        let out = mixer.mix(&[0.5; 480], RATE);
        assert!(out.iter().all(|&s| s == 0.75));
        // Loud on both sides clips instead of wrapping.
        assert_eq!(mixer.mix(&[0.9; 480], RATE)[0], 1.0);
    }

    #[test]
    fn a_stalled_source_becomes_silence_and_a_flood_is_trimmed() {
        let mut mixer = Mixer::new();
        mixer.mix(&[0.0; 480], RATE);
        mixer.push_other(&vec![0.25; 2_640], RATE);
        for _ in 0..5 {
            mixer.mix(&[0.0; 480], RATE);
        }
        let dry = mixer.mix(&[0.5; 480], RATE);
        assert_eq!((dry[0], dry[479]), (0.75, 0.5), "the last of it, then silence");
        assert_eq!(mixer.mix(&[0.5; 480], RATE), vec![0.5; 480]);
        mixer.push_other(&vec![0.25; 480_000], RATE);
        assert_eq!(mixer.pending.len(), 24_000);
    }

    #[test]
    fn another_rate_is_resampled_to_the_mics() {
        let mut mixer = Mixer::new();
        mixer.mix(&[0.0; 160], 16_000);
        for _ in 0..100 {
            mixer.push_other(&[0.25; 480], RATE); // 10 ms at 48 kHz
        }
        // One second in, about a second at 16 kHz out, capped at half of it.
        assert_eq!(mixer.pending.len(), 8_000);
        let out = mixer.mix(&[0.0; 160], 16_000);
        assert!((out[80] - 0.25).abs() < 0.01, "{}", out[80]);
    }
}
