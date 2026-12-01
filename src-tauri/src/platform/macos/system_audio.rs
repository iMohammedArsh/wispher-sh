//! What the Mac plays (the other people on a call), through a Core Audio
//! process tap (macOS 14.2+; see `system_audio.m`). Open only while a meeting
//! records, like the microphone. macOS asks the user once ("System Audio
//! Recording"); if they say no, the tap delivers silence.

use std::ffi::c_void;

type FramesFn = extern "C" fn(*const f32, u32, u32, *mut c_void);

extern "C" {
    fn hams_system_audio_supported() -> i32;
    fn hams_system_audio_start(frames: FramesFn, context: *mut c_void, status: *mut i32) -> *mut c_void;
    fn hams_system_audio_stop(handle: *mut c_void);
}

type Sink = Box<dyn Fn(&[f32], u32) + Send + Sync>;

pub fn system_audio_supported() -> bool {
    unsafe { hams_system_audio_supported() != 0 }
}

/// A running tap. Dropping it stops the capture.
pub struct SystemTap {
    handle: *mut c_void,
    sink: *mut Sink,
}

// The handle is only ever stopped once, from whichever thread drops the tap.
unsafe impl Send for SystemTap {}

extern "C" fn deliver(samples: *const f32, count: u32, rate: u32, context: *mut c_void) {
    // `context` is the sink, alive until after the tap has stopped.
    let sink = unsafe { &*(context as *const Sink) };
    let frames = unsafe { std::slice::from_raw_parts(samples, count as usize) };
    sink(frames, rate);
}

impl SystemTap {
    /// `sink` gets mono frames and their sample rate on a capture queue.
    pub fn start(sink: impl Fn(&[f32], u32) + Send + Sync + 'static) -> Option<Self> {
        let sink: *mut Sink = Box::into_raw(Box::new(Box::new(sink)));
        let mut status = 0;
        let handle = unsafe { hams_system_audio_start(deliver, sink as *mut c_void, &mut status) };
        if handle.is_null() {
            drop(unsafe { Box::from_raw(sink) });
            tracing::warn!("Call audio can't be recorded (Core Audio status {status})");
            return None;
        }
        Some(Self { handle, sink })
    }
}

impl Drop for SystemTap {
    fn drop(&mut self) {
        // Stop waits for a callback in flight, so the sink is free to go after it.
        unsafe {
            hams_system_audio_stop(self.handle);
            drop(Box::from_raw(self.sink));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Opens the real tap. Needs macOS 14.2+; run by hand, it may show the
    /// System Audio Recording prompt: `cargo test -p hams system_tap -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn system_tap_starts_and_stops() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        let (count, loudest) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let (c, l) = (Arc::clone(&count), Arc::clone(&loudest));
        let tap = SystemTap::start(move |frames, rate| {
            assert!(rate >= 16_000);
            c.fetch_add(frames.len(), Ordering::SeqCst);
            let peak = frames.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            l.fetch_max((peak * 10_000.0) as usize, Ordering::SeqCst);
        })
        .expect("the tap starts");
        std::thread::sleep(std::time::Duration::from_secs(4));
        drop(tap);
        println!("{} frames, peak {:.4}", count.load(Ordering::SeqCst), loudest.load(Ordering::SeqCst) as f32 / 10_000.0);
    }
}
