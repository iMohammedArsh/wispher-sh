#![no_main]
// The speech server reads WAV files from strangers. The real decoder, included as it is.
#![allow(dead_code)]
use libfuzzer_sys::fuzz_target;

#[path = "../../crates/hams-server/src/wav.rs"]
mod wav;

fuzz_target!(|bytes: &[u8]| {
    if let Ok(decoded) = wav::decode(bytes) {
        // Never more audio than the file could hold.
        assert!(decoded.samples.len() <= bytes.len());
    }
});
