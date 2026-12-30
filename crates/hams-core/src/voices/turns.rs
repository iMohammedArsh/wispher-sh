//! From "who is speaking in each instant" to turns worth writing down. Pure.

/// Frames of the speech model: the first one starts here and each is this long
/// (samples at 16 kHz).
pub(crate) const FRAME_FROM: usize = 360;
pub(crate) const FRAME_LEN: usize = 270;

const RATE: usize = 16_000;

/// Silence shorter than this doesn't end a stretch of speech.
const BRIDGE: usize = RATE / 2;

/// A stretch shorter than this is noise.
const SHORTEST: usize = RATE * 3 / 10;

/// A turn shorter than this joins the one before it: too little to write on its own.
const SHORTEST_TURN: usize = RATE * 3 / 2;

/// One stretch of one person speaking, by the speech model's local count.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Stretch {
    pub start: usize,
    pub end: usize,
    /// The parts where nobody talks over them: what their voice print is made from.
    pub alone: Vec<(usize, usize)>,
}

/// The model's seven classes: who of up to three people is speaking in a frame.
fn speakers(class: usize) -> &'static [usize] {
    match class {
        1 => &[0],
        2 => &[1],
        3 => &[2],
        4 => &[0, 1],
        5 => &[0, 2],
        6 => &[1, 2],
        _ => &[],
    }
}

/// The stretches in one window of frames that starts `offset` samples into the audio.
/// Frames at or before `from` were already covered by the window before.
pub(crate) fn stretches(classes: &[usize], offset: usize, from: usize, total: usize) -> Vec<Stretch> {
    let mut out: Vec<(usize, Stretch)> = Vec::new();
    // The person whose turn it is: kept through overlap, so "mm-hm" doesn't split a sentence.
    let mut floor: Option<usize> = None;
    for (frame, &class) in classes.iter().enumerate() {
        let start = offset + FRAME_FROM + frame * FRAME_LEN;
        let end = (start + FRAME_LEN).min(total);
        if start < from || start >= end {
            continue;
        }
        let talking = speakers(class);
        let Some(&first) = talking.first() else { continue };
        let who = floor.filter(|f| talking.contains(f)).unwrap_or(first);
        floor = Some(who);
        match out.last_mut() {
            Some((last, stretch)) if *last == who && start <= stretch.end + BRIDGE => stretch.end = end,
            _ => out.push((who, Stretch { start, end, alone: Vec::new() })),
        }
        if talking.len() == 1 {
            if let Some((_, stretch)) = out.last_mut() {
                match stretch.alone.last_mut() {
                    Some(range) if range.1 == start => range.1 = end,
                    _ => stretch.alone.push((start, end)),
                }
            }
        }
    }
    out.into_iter().map(|(_, s)| s).filter(|s| s.end - s.start >= SHORTEST).collect()
}

/// A part of the audio to write down, and the prints (by number) heard in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Turn {
    pub start: usize,
    pub end: usize,
    pub prints: Vec<usize>,
}

/// One turn per change of voice. `heard` is each stretch with its print number and
/// voice, in time order. The turns cover the audio from 0 to `total` with no gaps, so
/// nothing said goes unwritten.
pub(crate) fn turns(heard: &[(Stretch, usize, usize)], total: usize) -> Vec<Turn> {
    struct Run {
        voice: usize,
        start: usize,
        end: usize,
        prints: Vec<usize>,
    }
    let mut runs: Vec<Run> = Vec::new();
    for (stretch, print, voice) in heard {
        match runs.last_mut() {
            Some(run) if run.voice == *voice => {
                run.end = stretch.end;
                run.prints.push(*print);
            }
            _ => runs.push(Run { voice: *voice, start: stretch.start, end: stretch.end, prints: vec![*print] }),
        }
    }
    // Fold a very short run into its neighbour, then join runs that now touch.
    let mut merged: Vec<Run> = Vec::new();
    for run in runs {
        match merged.last_mut() {
            Some(before) if run.voice == before.voice || run.end - run.start < SHORTEST_TURN => {
                before.end = run.end;
                before.prints.extend(run.prints);
            }
            Some(before) if before.end - before.start < SHORTEST_TURN => {
                before.voice = run.voice;
                before.end = run.end;
                before.prints.extend(run.prints);
            }
            _ => merged.push(run),
        }
    }
    let mut out: Vec<Turn> = Vec::new();
    for (i, run) in merged.iter().enumerate() {
        let start = out.last().map_or(0, |t| t.end);
        // Cut in the middle of the gap, so neither side loses the edge of a word.
        let end = merged.get(i + 1).map_or(total, |next| (run.end + next.start) / 2).clamp(start, total);
        out.push(Turn { start, end, prints: run.prints.clone() });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames(parts: &[(usize, usize)]) -> Vec<usize> {
        parts.iter().flat_map(|&(class, seconds)| vec![class; seconds * RATE / FRAME_LEN]).collect()
    }

    fn stretch(from_s: f32, to_s: f32) -> Stretch {
        let at = |s: f32| (s * RATE as f32) as usize;
        Stretch { start: at(from_s), end: at(to_s), alone: vec![(at(from_s), at(to_s))] }
    }

    #[test]
    fn talking_over_someone_does_not_split_their_sentence() {
        let found = stretches(&frames(&[(1, 3), (4, 1), (1, 2), (0, 1), (2, 2)]), 0, 0, 16 * RATE);
        assert_eq!(found.len(), 2);
        assert!(found[0].end > 5 * RATE, "the overlap stays with who was speaking");
        assert_eq!(found[0].alone.len(), 2, "but is left out of their voice print");
    }

    #[test]
    fn a_window_only_adds_what_the_one_before_did_not() {
        let found = stretches(&frames(&[(1, 10)]), 4 * RATE, 10 * RATE, 14 * RATE);
        assert!(found[0].start >= 10 * RATE && found[0].end <= 14 * RATE);
    }

    #[test]
    fn turns_follow_the_voice_and_leave_no_gaps() {
        let heard = [
            (stretch(0.5, 3.0), 0, 0),
            (stretch(3.2, 5.0), 1, 0),
            (stretch(6.0, 6.5), 2, 2), // somebody else's "okay": folded in
            (stretch(8.0, 12.0), 3, 1),
        ];
        let turns = turns(&heard, 13 * RATE);
        assert_eq!(turns.len(), 2);
        assert_eq!(turns[0], Turn { start: 0, end: turns[1].start, prints: vec![0, 1, 2] });
        assert_eq!(turns[1].end, 13 * RATE);
    }

    #[test]
    fn nobody_heard_is_no_turns() {
        assert!(turns(&[], 1_000).is_empty());
    }
}
