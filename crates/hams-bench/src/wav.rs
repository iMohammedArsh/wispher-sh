//! Minimal WAV reading and writing (RIFF; PCM 16/24/32-bit and 32-bit float).

/// Samples in -1..1, mono (channels averaged), and the sample rate.
pub fn read(path: &std::path::Path) -> Result<(Vec<f32>, u32), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn parse(bytes: &[u8]) -> Result<(Vec<f32>, u32), String> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a WAV file".into());
    }
    let (mut format, mut channels, mut rate, mut bits) = (1u16, 1usize, 16_000u32, 16u16);
    let mut i = 12;
    while i + 8 <= bytes.len() {
        let id = &bytes[i..i + 4];
        let size = u32::from_le_bytes(bytes[i + 4..i + 8].try_into().unwrap()) as usize;
        let body = &bytes[i + 8..(i + 8 + size).min(bytes.len())];
        if id == b"fmt " && body.len() >= 16 {
            format = u16::from_le_bytes([body[0], body[1]]);
            channels = (u16::from_le_bytes([body[2], body[3]]) as usize).max(1);
            rate = u32::from_le_bytes(body[4..8].try_into().unwrap());
            bits = u16::from_le_bytes([body[14], body[15]]);
            if format == 0xFFFE && body.len() >= 26 {
                format = u16::from_le_bytes([body[24], body[25]]); // extensible: the real tag
            }
        } else if id == b"data" {
            let width = (bits / 8) as usize;
            let frame = width * channels;
            if frame == 0 {
                return Err("bad format chunk".into());
            }
            let sample = |b: &[u8]| -> Result<f32, String> {
                Ok(match (format, bits) {
                    (1, 16) => i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0,
                    (1, 24) => (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0,
                    (1, 32) => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2_147_483_648.0,
                    (3, 32) => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                    _ => return Err(format!("unsupported WAV format {format} with {bits} bits")),
                })
            };
            let mut samples = Vec::with_capacity(body.len() / frame);
            for f in body.chunks_exact(frame) {
                let mut sum = 0.0;
                for c in 0..channels {
                    sum += sample(&f[c * width..(c + 1) * width])?;
                }
                samples.push(sum / channels as f32);
            }
            return Ok((samples, rate));
        }
        i += 8 + size + (size & 1);
    }
    Err("no data chunk".into())
}

/// 16-bit mono PCM.
pub fn encode(samples: &[f32], rate: u32) -> Vec<u8> {
    let data = samples.len() * 2;
    let mut out = Vec::with_capacity(44 + data);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data as u32).to_le_bytes());
    for s in samples {
        out.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_16_bit_mono() {
        let samples: Vec<f32> = (0..100).map(|i| (i as f32 / 100.0) - 0.5).collect();
        let (back, rate) = parse(&encode(&samples, 22_050)).unwrap();
        assert_eq!(rate, 22_050);
        assert_eq!(back.len(), samples.len());
        assert!(samples.iter().zip(&back).all(|(a, b)| (a - b).abs() < 1e-3));
    }

    #[test]
    fn stereo_is_averaged_to_mono() {
        let mut wav = encode(&[0.0; 4], 16_000);
        wav[22] = 2; // two channels
        let samples = [0.5f32, -0.5, 0.25, 0.25];
        for (k, s) in samples.iter().enumerate() {
            let v = (s * 32767.0) as i16;
            wav[44 + k * 2..46 + k * 2].copy_from_slice(&v.to_le_bytes());
        }
        let (mono, _) = parse(&wav).unwrap();
        assert_eq!(mono.len(), 2);
        assert!(mono[0].abs() < 1e-3 && (mono[1] - 0.25).abs() < 1e-3);
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse(b"hello world, this is not audio").is_err());
    }
}
