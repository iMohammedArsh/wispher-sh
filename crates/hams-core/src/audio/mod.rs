//! Audio types and signal processing. Capturing from a microphone is the app's
//! job (cpal on desktop, AudioRecord/AVAudioEngine on phones); the result goes
//! through [`dsp::prepare`] to become a [`Captured`].

pub mod dsp;
pub mod mix;
pub mod push;

pub use push::PushRecorder;

/// Whisper's input rate.
pub const TARGET_RATE: u32 = 16_000;

/// A finished recording, ready for speech-to-text.
#[derive(Debug, Clone, Default)]
pub struct Captured {
    /// 16 kHz mono, cleaned up and trimmed to the speech.
    pub samples: Vec<f32>,
    /// Length of the raw recording.
    pub duration_ms: u64,
    pub has_speech: bool,
    /// The speech was whispered or far from the microphone (very low level).
    /// `prepare` already compensated; the decoder can be more forgiving too.
    pub quiet: bool,
    /// The recording as the microphone delivered it (before any clean-up), kept so
    /// a hosted engine can do the clean-up itself and improve without app updates.
    /// Set by [`PushRecorder`]; shared, so holding it costs nothing.
    pub raw: Option<std::sync::Arc<RawAudio>>,
}

/// Mono samples at the device's own rate.
#[derive(Debug, Clone, Default)]
pub struct RawAudio {
    pub samples: Vec<f32>,
    pub rate: u32,
}
