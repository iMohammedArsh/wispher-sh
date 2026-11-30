//! Reads the WAV files clients send (16-bit PCM or 32-bit float, any rate, any
//! number of channels) into mono samples.

#[derive(Debug)]
pub struct Decoded {
    pub samples: Vec<f32>,
    pub rate: u32,
}

pub fn decode(bytes: &[u8]) -> Result<Decoded, String> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("the audio is not a WAV file".into());
    }
    let (mut format, mut channels, mut rate, mut bits) = (0u16, 0u16, 0u32, 0u16);
    let mut data: Option<&[u8]> = None;
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        let body_start = at + 8;
        let body_end = body_start.saturating_add(size).min(bytes.len());
        let body = &bytes[body_start..body_end];
        match id {
            b"fmt " if body.len() >= 16 => {
                format = u16::from_le_bytes([body[0], body[1]]);
                channels = u16::from_le_bytes([body[2], body[3]]);
                rate = u32::from_le_bytes([body[4], body[5], body[6], body[7]]);
                bits = u16::from_le_bytes([body[14], body[15]]);
            }
            b"data" => data = Some(body),
            _ => {}
        }
        at = body_start.saturating_add(size).saturating_add(size & 1);
    }
    let data = data.ok_or("the WAV file has no audio")?;
    if channels == 0 || rate == 0 {
        return Err("the WAV file has no format".into());
    }
    let channels = channels as usize;
    let frame_bytes = channels * (bits as usize / 8);
    if frame_bytes == 0 {
        return Err("unsupported WAV format".into());
    }
    let read = |chunk: &[u8]| -> Result<f32, String> {
        match (format, bits) {
            (1, 16) => Ok(i16::from_le_bytes([chunk[0], chunk[1]]) as f32 / 32768.0),
            (3, 32) => Ok(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]])),
            _ => Err(format!("unsupported WAV format (type {format}, {bits} bit): send 16-bit PCM or 32-bit float")),
        }
    };
    let width = bits as usize / 8;
    let mut samples = Vec::with_capacity(data.len() / frame_bytes);
    for frame in data.chunks_exact(frame_bytes) {
        let mut sum = 0.0;
        for channel in 0..channels {
            sum += read(&frame[channel * width..(channel + 1) * width])?;
        }
        samples.push(sum / channels as f32);
    }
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

    #[test]
    fn rubbish_and_unsupported_formats_are_explained() {
        assert!(decode(b"not audio at all").unwrap_err().contains("not a WAV"));
        assert!(decode(&wav(1, 8, 1, 16_000, &[0, 1, 2])).unwrap_err().contains("unsupported"));
        assert!(decode(&wav(1, 16, 1, 16_000, &[])).is_ok());
    }
}
