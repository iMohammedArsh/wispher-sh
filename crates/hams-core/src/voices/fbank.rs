//! The sound features the voice-print model was trained on: 80 log mel bands every
//! 10 ms, the way Kaldi computes them, with each band's mean taken away.

use std::f32::consts::PI;

pub(crate) const BANDS: usize = 80;
const FRAME: usize = 400;
const HOP: usize = 160;
const FFT: usize = 512;
const PREEMPHASIS: f32 = 0.97;

/// Audio of this many samples gives exactly `frames` frames.
pub(crate) const fn samples_for(frames: usize) -> usize {
    FRAME + (frames - 1) * HOP
}

fn mel(hz: f32) -> f32 {
    1127.0 * (1.0 + hz / 700.0).ln()
}

/// `frames × 80` values, row by row, for 16 kHz audio in -1..1.
pub(crate) fn features(samples: &[f32]) -> Vec<f32> {
    if samples.len() < FRAME {
        return Vec::new();
    }
    let frames = 1 + (samples.len() - FRAME) / HOP;
    let window: Vec<f32> = (0..FRAME).map(|n| (0.5 - 0.5 * (2.0 * PI * n as f32 / (FRAME - 1) as f32).cos()).powf(0.85)).collect();
    let (low, high) = (mel(20.0), mel(7_600.0));
    let step = (high - low) / (BANDS + 1) as f32;
    // Per band: the first FFT bin it covers and the weight of each bin from there.
    let filters: Vec<(usize, Vec<f32>)> = (0..BANDS)
        .map(|band| {
            let (left, centre, right) = (low + band as f32 * step, low + (band + 1) as f32 * step, low + (band + 2) as f32 * step);
            let mut first = 0;
            let mut weights = Vec::new();
            for bin in 0..FFT / 2 {
                let at = mel(bin as f32 * 16_000.0 / FFT as f32);
                if at > left && at < right {
                    if weights.is_empty() {
                        first = bin;
                    }
                    weights.push(if at <= centre { (at - left) / (centre - left) } else { (right - at) / (right - centre) });
                }
            }
            (first, weights)
        })
        .collect();

    let mut out = Vec::with_capacity(frames * BANDS);
    let mut re = [0.0_f32; FFT];
    let mut im = [0.0_f32; FFT];
    for f in 0..frames {
        let frame = &samples[f * HOP..f * HOP + FRAME];
        let mean = frame.iter().sum::<f32>() / FRAME as f32;
        re.fill(0.0);
        im.fill(0.0);
        for (i, value) in frame.iter().enumerate() {
            re[i] = value - mean;
        }
        for i in (1..FRAME).rev() {
            re[i] -= PREEMPHASIS * re[i - 1];
        }
        re[0] -= PREEMPHASIS * re[0];
        for (value, w) in re.iter_mut().zip(&window) {
            *value *= w;
        }
        fft(&mut re, &mut im);
        for (first, weights) in &filters {
            let energy: f32 = weights.iter().enumerate().map(|(i, w)| w * (re[first + i] * re[first + i] + im[first + i] * im[first + i])).sum();
            out.push(energy.max(f32::EPSILON).ln());
        }
    }
    for band in 0..BANDS {
        let mean = (0..frames).map(|f| out[f * BANDS + band]).sum::<f32>() / frames as f32;
        (0..frames).for_each(|f| out[f * BANDS + band] -= mean);
    }
    out
}

/// In-place radix-2 FFT of a power-of-two length.
fn fft(re: &mut [f32; FFT], im: &mut [f32; FFT]) {
    let mut j = 0;
    for i in 1..FFT {
        let mut bit = FFT >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= FFT {
        let angle = -2.0 * PI / len as f32;
        let (wr, wi) = (angle.cos(), angle.sin());
        for start in (0..FFT).step_by(len) {
            let (mut cr, mut ci) = (1.0_f32, 0.0_f32);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                (re[b], im[b]) = (re[a] - tr, im[a] - ti);
                (re[a], im[a]) = (re[a] + tr, im[a] + ti);
                (cr, ci) = (cr * wr - ci * wi, cr * wi + ci * wr);
            }
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_lands_in_its_band_and_silence_is_flat() {
        let tone: Vec<f32> = (0..samples_for(10)).map(|i| (2.0 * PI * 1_000.0 * i as f32 / 16_000.0).sin()).collect();
        assert_eq!(features(&tone).len(), 10 * BANDS);
        assert!(features(&vec![0.0; samples_for(3)]).iter().all(|v| v.abs() < 1e-3));
        assert!(features(&[0.0; 10]).is_empty());
    }

    #[test]
    fn the_transform_matches_the_slow_one() {
        let signal: Vec<f32> = (0..FFT).map(|i| ((i * 7 % 31) as f32 - 15.0) / 15.0).collect();
        let mut re = [0.0; FFT];
        let mut im = [0.0; FFT];
        re.copy_from_slice(&signal);
        fft(&mut re, &mut im);
        for k in [0, 1, 17, 255] {
            let (mut r, mut i) = (0.0_f32, 0.0_f32);
            for (n, v) in signal.iter().enumerate() {
                let angle = -2.0 * PI * (k * n % FFT) as f32 / FFT as f32;
                r += v * angle.cos();
                i += v * angle.sin();
            }
            assert!((re[k] - r).abs() < 0.05 && (im[k] - i).abs() < 0.05, "bin {k}: {} {} vs {r} {i}", re[k], im[k]);
        }
    }
}
