//! Reads the WAV files clients send (16-bit PCM or 32-bit float, mono or stereo)
//! into mono samples.
//!
//! The upload comes from strangers, so everything is checked before memory is
//! set aside: what the header claims decides how much work the audio becomes.

use std::ops::RangeInclusive;

/// The apps stop recording at 10 minutes (`MAX_SECONDS` in hams-core's recorder);
/// the margin covers the last frame and the release tail.
const MAX_SECONDS: u64 = 605;
/// What microphones record at. Resampling to 16 kHz multiplies the audio by
/// `16000 / rate`, so a tiny rate would turn a small file into a huge one.
const RATES: RangeInclusive<u32> = 8_000..=96_000;

#[derive(Debug)]
pub struct Decoded {
    pub samples: Vec<f32>,
    pub rate: u32,
}

pub fn decode(bytes: &[u8]) -> Result<Decoded, String> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("the audio is not a WAV file".into());
    }
    let mut header: Option<(u16, u16, u32, u16)> = None;
    let mut data: Option<&[u8]> = None;
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        let body_start = at + 8;
        let body_end = body_start.saturating_add(size).min(bytes.len());
        let body = &bytes[body_start..body_end];
        // Exactly one of each: a checker in front of this server and this reader
        // must not be able to pick different ones.
        match id {
            b"fmt " => {
                if header.is_some() {
                    return Err("the WAV file has two format blocks".into());
                }
                if body.len() < 16 {
                    return Err("the WAV file has no format".into());
                }
                header = Some((
                    u16::from_le_bytes([body[0], body[1]]),
                    u16::from_le_bytes([body[2], body[3]]),
                    u32::from_le_bytes([body[4], body[5], body[6], body[7]]),
                    u16::from_le_bytes([body[14], body[15]]),
                ));
            }
            b"data" => {
                if data.replace(body).is_some() {
                    return Err("the WAV file has two audio blocks".into());
                }
            }
            _ => {}
        }
        at = body_start.saturating_add(size).saturating_add(size & 1);
    }
    let data = data.ok_or("the WAV file has no audio")?;
    let (format, channels, rate, bits) = header.ok_or("the WAV file has no format")?;
    if !matches!((format, bits), (1, 16) | (3, 32)) {
        return Err(format!("unsupported WAV format (type {format}, {bits} bit): send 16-bit PCM or 32-bit float"));
    }
    if !(1..=2).contains(&channels) {
        return Err(format!("unsupported WAV format ({channels} channels): send mono or stereo"));
    }
    if !RATES.contains(&rate) {
        return Err(format!("unsupported sample rate ({rate} Hz): send {} to {} Hz", RATES.start(), RATES.end()));
    }
    let (channels, width) = (channels as usize, bits as usize / 8);
    let frame_bytes = channels * width;
    if (data.len() / frame_bytes) as u64 > u64::from(rate) * MAX_SECONDS {
        return Err("the recording is too long (10 minutes at most)".into());
    }
    let read = |chunk: &[u8]| -> f32 {
        let value = match width {
            2 => i16::from_le_bytes([chunk[0], chunk[1]]) as f32 / 32768.0,
            _ => f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]),
        };
        if value.is_finite() {
            value.clamp(-1.0, 1.0)
        } else {
            0.0
        }
    };
    let samples = data
        .chunks_exact(frame_bytes)
        .map(|frame| frame.chunks_exact(width).map(read).sum::<f32>() / channels as f32)
        .collect();
    Ok(Decoded { samples, rate })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(format: u16, bits: u16, channels: u16, rate: u32, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&format.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&(rate * channels as u32 * bits as u32 / 8).to_le_bytes());
        out.extend_from_slice(&(channels * bits / 8).to_le_bytes());
        out.extend_from_slice(&bits.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        out
    }

    #[test]
    fn reads_what_hams_clients_send() {
        let bytes = hams_core::stt::remote::wav_bytes_at(&[0.5, -0.5, 0.25], 48_000);
        let decoded = decode(&bytes).unwrap();
        assert_eq!(decoded.rate, 48_000);
        assert_eq!(decoded.samples.len(), 3);
        assert!((decoded.samples[0] - 0.5).abs() < 1e-3 && (decoded.samples[1] + 0.5).abs() < 1e-3);
    }

    #[test]
    fn float_and_stereo_are_mixed_to_mono() {
        let mut data = Vec::new();
        for s in [0.5f32, -0.5, 1.0, 0.0] {
            data.extend_from_slice(&s.to_le_bytes());
        }
        let decoded = decode(&wav(3, 32, 2, 44_100, &data)).unwrap();
        assert_eq!(decoded.samples, vec![0.0, 0.5]);
    }

    /// `wav` with one more block on the end.
    fn with_block(mut file: Vec<u8>, id: &[u8; 4], body: &[u8]) -> Vec<u8> {
        file.extend_from_slice(id);
        file.extend_from_slice(&(body.len() as u32).to_le_bytes());
        file.extend_from_slice(body);
        file
    }

    #[test]
    fn a_second_format_or_audio_block_is_refused() {
        // The cloud worker reads the first block; reading a later one let a file be
        // billed as 2 seconds and decoded as half an hour.
        let honest = wav(1, 16, 1, 16_000, &[0; 3200]);
        let mut slow = Vec::new();
        slow.extend_from_slice(&honest[20..36]);
        slow[4..8].copy_from_slice(&10u32.to_le_bytes());
        assert!(decode(&with_block(honest.clone(), b"fmt ", &slow)).unwrap_err().contains("two"));
        assert!(decode(&with_block(honest, b"data", &[0; 4])).unwrap_err().contains("two"));
    }

    #[test]
    fn only_rates_and_channel_counts_a_microphone_could_have() {
        for rate in [0, 1, 10, 7_999, 96_001, 10_000_000] {
            assert!(decode(&wav(1, 16, 1, rate, &[0; 320])).is_err(), "{rate} Hz");
        }
        assert!(decode(&wav(1, 16, 3, 16_000, &[0; 600])).is_err());
        for rate in [8_000, 16_000, 44_100, 48_000, 96_000] {
            assert!(decode(&wav(1, 16, 1, rate, &[0; 320])).is_ok(), "{rate} Hz");
        }
    }

    #[test]
    fn longer_than_the_apps_can_record_is_refused() {
        let ten_minutes = vec![0u8; 8_000 * 2 * 600];
        assert!(decode(&wav(1, 16, 1, 8_000, &ten_minutes)).is_ok());
        let longer = vec![0u8; 8_000 * 2 * 620];
        assert!(decode(&wav(1, 16, 1, 8_000, &longer)).unwrap_err().contains("too long"));
    }

    #[test]
    fn numbers_that_are_not_sound_become_silence() {
        let mut data = Vec::new();
        for s in [f32::NAN, f32::INFINITY, -f32::INFINITY, 7.0] {
            data.extend_from_slice(&s.to_le_bytes());
        }
        assert_eq!(decode(&wav(3, 32, 1, 16_000, &data)).unwrap().samples, vec![0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn rubbish_and_unsupported_formats_are_explained() {
        assert!(decode(b"not audio at all").unwrap_err().contains("not a WAV"));
        assert!(decode(&wav(1, 8, 1, 16_000, &[0, 1, 2])).unwrap_err().contains("unsupported"));
        assert!(decode(&wav(1, 16, 1, 16_000, &[])).is_ok());
    }

    /// A header that lies about its sizes, a cut file, flipped bytes: always an answer, never a
    /// panic or an allocation the file's size doesn't justify.
    #[test]
    fn corrupted_files_never_panic() {
        let good = wav(1, 16, 1, 16_000, &[0u8; 64]);
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..20_000 {
            let mut bytes = good.clone();
            for _ in 0..(next() % 4 + 1) {
                let at = (next() % bytes.len() as u64) as usize;
                bytes[at] = next() as u8;
            }
            if next() % 3 == 0 {
                bytes.truncate((next() % bytes.len() as u64) as usize);
            }
            if let Ok(decoded) = decode(&bytes) {
                assert!(decoded.samples.len() <= bytes.len(), "more audio than the file holds");
            }
        }
    }
}
