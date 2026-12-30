//! Which turns were said by the same person. Each turn of speech is reduced to a
//! "voice print" (a list of numbers); prints that point the same way are one voice.
//! Pure: no audio, no models.
//!
//! The grouping is worked out again from every print each time a piece of the
//! meeting comes in, so later talk can correct what was thought earlier.

/// Two prints at least this alike (cosine) are taken to be one person. On the sample
/// recordings different people reached about 0.52 and one person was mostly 0.65 or
/// more: 0.55 to 0.6 got every file and short slice of them right, 0.5 took two for one
/// in short pieces and 0.65 split people up. Leaning strict: one person taken for two
/// can be joined by naming them, two taken for one can't be pulled apart.
const SAME: f32 = 0.55;

/// A turn shorter than this says too little to start a new voice on.
const ENOUGH_S: f32 = 1.5;

/// A voice heard for less than this in a whole meeting is a cough or a bad print:
/// it is given to whoever it sounds most like.
const PASSING_S: f32 = 2.0;

/// The most prints compared with each other at the end. Past it (hours of talk) the
/// shorter ones are matched to the voices the longer ones made.
const MOST_COMPARED: usize = 900;

#[derive(Debug, Clone)]
struct Print {
    /// Unit length.
    vector: Vec<f32>,
    seconds: f32,
}

/// The prints of one meeting.
#[derive(Debug, Default)]
pub struct Voices {
    prints: Vec<Print>,
}

impl Voices {
    /// Take one turn's print, `seconds` long. Returns its number.
    pub fn add(&mut self, mut vector: Vec<f32>, seconds: f32) -> usize {
        normalise(&mut vector);
        self.prints.push(Print { vector, seconds });
        self.prints.len() - 1
    }

    /// The voice of each print, numbered from 0 in the order first heard.
    pub fn settle(&self) -> Vec<usize> {
        let n = self.prints.len();
        if n == 0 {
            return Vec::new();
        }
        // The long turns say who is there; the short ones are then matched to them.
        let mut compared: Vec<usize> = (0..n).filter(|&i| self.prints[i].seconds >= ENOUGH_S).collect();
        if compared.is_empty() {
            compared = (0..n).collect();
        }
        if compared.len() > MOST_COMPARED {
            compared.sort_by(|&a, &b| self.prints[b].seconds.total_cmp(&self.prints[a].seconds));
            compared.truncate(MOST_COMPARED);
        }
        let mut groups = self.join(&compared);
        // Passing voices go to the voice they sound most like, if there is a real one.
        let heard = |group: &[usize]| group.iter().map(|&i| self.prints[i].seconds).sum::<f32>();
        if groups.iter().any(|g| heard(g) >= PASSING_S) {
            groups.retain(|g| heard(g) >= PASSING_S);
        }
        let centres: Vec<Vec<f32>> = groups.iter().map(|g| self.centre(g)).collect();
        let mut voice = vec![usize::MAX; n];
        for (index, group) in groups.iter().enumerate() {
            for &i in group {
                voice[i] = index;
            }
        }
        for i in 0..n {
            if voice[i] == usize::MAX {
                voice[i] = nearest(&centres, &self.prints[i].vector).map_or(0, |(v, _)| v);
            }
        }
        renumber(&voice)
    }

    /// Average-linkage agglomerative grouping of the chosen prints.
    fn join(&self, chosen: &[usize]) -> Vec<Vec<usize>> {
        let n = chosen.len();
        let mut alike = vec![0.0_f32; n * n];
        for a in 0..n {
            for b in a + 1..n {
                let value = dot(&self.prints[chosen[a]].vector, &self.prints[chosen[b]].vector);
                alike[a * n + b] = value;
                alike[b * n + a] = value;
            }
        }
        let mut groups: Vec<Vec<usize>> = chosen.iter().map(|&i| vec![i]).collect();
        let mut live: Vec<bool> = vec![true; n];
        // Each group's most alike partner, so a merge doesn't rescan the whole table.
        let best_of = |a: usize, alike: &[f32], live: &[bool]| {
            (0..n)
                .filter(|&b| b != a && live[b])
                .map(|b| (b, alike[a * n + b]))
                .max_by(|x, y| x.1.total_cmp(&y.1))
        };
        let mut best: Vec<Option<(usize, f32)>> = (0..n).map(|a| best_of(a, &alike, &live)).collect();
        loop {
            let Some((a, (b, value))) = (0..n)
                .filter(|&a| live[a])
                .filter_map(|a| best[a].map(|found| (a, found)))
                .max_by(|x, y| x.1 .1.total_cmp(&y.1 .1))
            else {
                break;
            };
            if value < SAME {
                break;
            }
            let (size_a, size_b) = (groups[a].len() as f32, groups[b].len() as f32);
            let taken = std::mem::take(&mut groups[b]);
            groups[a].extend(taken);
            live[b] = false;
            for other in 0..n {
                if other != a && live[other] {
                    let joined = (alike[a * n + other] * size_a + alike[b * n + other] * size_b) / (size_a + size_b);
                    alike[a * n + other] = joined;
                    alike[other * n + a] = joined;
                }
            }
            for other in 0..n {
                if live[other] && (other == a || best[other].is_some_and(|(with, _)| with == a || with == b)) {
                    best[other] = best_of(other, &alike, &live);
                } else if live[other] {
                    let with_a = alike[other * n + a];
                    if best[other].map_or(true, |(_, v)| with_a > v) {
                        best[other] = Some((a, with_a));
                    }
                }
            }
        }
        (0..n).filter(|&i| live[i]).map(|i| std::mem::take(&mut groups[i])).collect()
    }

    fn centre(&self, group: &[usize]) -> Vec<f32> {
        let mut sum = vec![0.0; self.prints.first().map_or(0, |p| p.vector.len())];
        for &i in group {
            for (s, v) in sum.iter_mut().zip(&self.prints[i].vector) {
                *s += v * self.prints[i].seconds;
            }
        }
        sum
    }
}

/// Numbers in the order first seen, without gaps.
pub(crate) fn renumber(voices: &[usize]) -> Vec<usize> {
    let mut seen: Vec<usize> = Vec::new();
    voices
        .iter()
        .map(|v| match seen.iter().position(|s| s == v) {
            Some(at) => at,
            None => {
                seen.push(*v);
                seen.len() - 1
            }
        })
        .collect()
}

fn nearest(centres: &[Vec<f32>], vector: &[f32]) -> Option<(usize, f32)> {
    centres
        .iter()
        .enumerate()
        .map(|(i, centre)| {
            let length = dot(centre, centre).sqrt().max(f32::EPSILON);
            (i, dot(centre, vector) / length)
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

fn normalise(vector: &mut [f32]) {
    let length = dot(vector, vector).sqrt().max(f32::EPSILON);
    vector.iter_mut().for_each(|v| *v /= length);
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A print near one of three directions.
    fn person(which: usize, wobble: f32) -> Vec<f32> {
        let mut v = vec![wobble, wobble * 0.5, -wobble];
        v[which] += 1.0;
        v
    }

    #[test]
    fn voices_are_numbered_as_they_are_first_heard() {
        let mut voices = Voices::default();
        for (who, wobble) in [(1, 0.0), (0, 0.05), (1, 0.1), (2, 0.0), (0, -0.05)] {
            voices.add(person(who, wobble), 4.0);
        }
        assert_eq!(voices.settle(), [0, 1, 0, 2, 1]);
    }

    #[test]
    fn a_passing_sound_is_not_a_new_person() {
        let mut voices = Voices::default();
        voices.add(person(0, 0.0), 6.0);
        // Half a second, then nearly two seconds, that sound like nobody else in the meeting.
        voices.add(person(1, 0.0), 0.5);
        voices.add(person(2, 0.0), 1.8);
        assert_eq!(voices.settle(), [0, 0, 0]);
    }

    #[test]
    fn a_later_turn_can_join_two_that_seemed_apart() {
        let mut voices = Voices::default();
        // Two takes of one person that are too unlike to match alone, then one between them.
        voices.add(vec![1.0, 0.0, 0.0], 5.0);
        voices.add(vec![0.3, 0.954, 0.0], 5.0);
        assert_eq!(voices.settle(), [0, 1]);
        voices.add(vec![0.8, 0.6, 0.0], 5.0);
        voices.add(vec![0.8, 0.6, 0.0], 5.0);
        assert_eq!(voices.settle(), [0, 0, 0, 0]);
    }

    #[test]
    fn hundreds_of_turns_still_settle() {
        let mut voices = Voices::default();
        for i in 0..1_200 {
            voices.add(person(i % 3, (i % 7) as f32 * 0.01), 2.0);
        }
        let settled = voices.settle();
        assert_eq!(settled.len(), 1_200);
        assert!(settled.iter().enumerate().all(|(i, v)| *v == i % 3));
    }
}
