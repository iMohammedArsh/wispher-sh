//! Recording conditions applied to a clip before it is transcribed: quieter, and in
//! a room with a fan or office noise. The noise is deterministic, so a before/after
//! run hears exactly the same room. (Ported from `quiet_speech_bench` in hams-core.)
//!
//! Spec: comma-separated. `clean` leaves the clip alone. `-30dB` attenuates, `fan` or
//! `office` adds a room, `-30dB+fan` does both. `quiet-matrix` is the 4 levels × 3
//! rooms grid the old bench used.

#[derive(Debug, Clone, PartialEq)]
pub struct Condition {
    pub name: String,
    pub gain_db: f32,
    pub room: Room,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Room {
    Silent,
    Fan,
    Office,
}

impl Condition {
    pub fn clean() -> Self {
        Condition { name: "clean".into(), gain_db: 0.0, room: Room::Silent }
    }
    fn is_clean(&self) -> bool {
        self.gain_db == 0.0 && self.room == Room::Silent
    }
}

pub fn parse(spec: &str) -> Result<Vec<Condition>, String> {
    let mut out: Vec<Condition> = Vec::new();
    for part in spec.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        if part == "quiet-matrix" {
            for gain in [0, -20, -30, -40] {
                for room in ["silent", "fan", "office"] {
                    out.push(single(&format!("{gain}dB+{room}"))?);
                }
            }
        } else {
            out.push(single(part)?);
        }
    }
    if out.is_empty() {
        out.push(Condition::clean());
    }
    Ok(out)
}

fn single(part: &str) -> Result<Condition, String> {
    if part == "clean" {
        return Ok(Condition::clean());
    }
    let (mut gain_db, mut room) = (0.0, Room::Silent);
    for piece in part.split('+') {
        match piece {
            "silent" => {}
            "fan" => room = Room::Fan,
            "office" => room = Room::Office,
            other => {
                let db = other.strip_suffix("dB").or_else(|| other.strip_suffix("db")).and_then(|n| n.parse::<f32>().ok());
                gain_db = db.ok_or_else(|| format!("unknown condition \"{other}\" (use clean, -30dB, fan, office, -30dB+fan or quiet-matrix)"))?;
            }
        }
    }
    let name = if gain_db == 0.0 && room == Room::Silent { "clean".to_string() } else { part.to_string() };
    Ok(Condition { name, gain_db, room })
}

/// Small deterministic noise source (xorshift32).
struct Noise(u32);

impl Noise {
    fn white(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// The clip under `condition`. A clean condition returns the clip untouched; any other
/// gets a second of silence before and after so the room is heard on its own, as in a
/// real recording.
pub fn apply(condition: &Condition, samples: &[f32], rate: u32) -> Vec<f32> {
    if condition.is_clean() {
        return samples.to_vec();
    }
    let gain = 10f32.powf(condition.gain_db / 20.0);
    let pad = rate as usize;
    let mut audio = vec![0.0; pad];
    audio.extend(samples.iter().map(|s| s * gain));
    audio.extend(std::iter::repeat_n(0.0, pad));
    let level_db = match condition.room {
        Room::Silent => return audio,
        Room::Fan => -65.0,
        Room::Office => -55.0,
    };
    let amplitude = 10f32.powf(level_db / 20.0) * 3f32.sqrt(); // uniform noise: RMS = peak / sqrt(3)
    let mut noise = Noise(0x9E37_79B9);
    let mut low = 0.0f32;
    for (i, sample) in audio.iter_mut().enumerate() {
        let white = noise.white();
        let shaped = match condition.room {
            Room::Fan => {
                low += 0.02 * (white - low); // low-passed: rumbly, like HVAC
                low * 6.0
            }
            _ => white * (0.6 + 0.4 * (i as f32 / rate as f32 * 2.0 * std::f32::consts::PI * 3.0).sin()), // slow wobble: distant chatter
        };
        *sample += shaped * amplitude;
    }
    audio
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt()
    }

    #[test]
    fn parses_specs() {
        assert_eq!(parse("").unwrap(), vec![Condition::clean()]);
        let c = parse("clean, -30dB, fan, -20dB+office").unwrap();
        assert_eq!(c.len(), 4);
        assert_eq!((c[1].gain_db, c[1].room), (-30.0, Room::Silent));
        assert_eq!((c[3].gain_db, c[3].room), (-20.0, Room::Office));
        assert_eq!(parse("quiet-matrix").unwrap().len(), 12);
        assert!(parse("loud").is_err());
    }

    #[test]
    fn zero_db_and_silent_room_is_clean() {
        assert_eq!(parse("0dB+silent").unwrap()[0].name, "clean");
    }

    #[test]
    fn clean_is_the_clip_itself() {
        let clip = vec![0.1, -0.2, 0.3];
        assert_eq!(apply(&Condition::clean(), &clip, 16_000), clip);
    }

    #[test]
    fn attenuation_scales_and_pads() {
        let clip = vec![0.5; 16_000];
        let out = apply(&parse("-20dB").unwrap()[0], &clip, 16_000);
        assert_eq!(out.len(), 3 * 16_000);
        assert!((out[20_000] - 0.05).abs() < 1e-6);
        assert_eq!(out[0], 0.0);
    }

    #[test]
    fn rooms_are_deterministic_and_at_their_level() {
        let clip = vec![0.0; 16_000];
        let office = parse("office").unwrap().remove(0);
        let a = apply(&office, &clip, 16_000);
        assert_eq!(a, apply(&office, &clip, 16_000));
        let level = 20.0 * rms(&a).log10();
        assert!((-62.0..-50.0).contains(&level), "office noise at {level} dBFS");
        let fan = apply(&parse("fan").unwrap()[0], &clip, 16_000);
        assert!(rms(&fan) < rms(&a), "the fan room is quieter than the office");
    }
}
