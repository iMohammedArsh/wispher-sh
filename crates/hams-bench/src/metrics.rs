//! Text normalization and error rates.
//!
//! Both the reference and the hypothesis go through [`words`] before they are
//! compared, so punctuation, case and spelling-variant noise never counts as an
//! error. What counts is decided here, in one place, so two runs are comparable.

/// Substitutions, deletions and insertions of one alignment, and the reference length.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Ops {
    pub sub: u32,
    pub del: u32,
    pub ins: u32,
    pub ref_len: u32,
}

impl Ops {
    pub fn errors(&self) -> u32 {
        self.sub + self.del + self.ins
    }

    /// Error rate of this one clip. An empty reference is 0 with an empty
    /// hypothesis and 1 otherwise (so a clip of silence can't divide by zero).
    pub fn rate(&self) -> f64 {
        if self.ref_len == 0 {
            if self.ins == 0 { 0.0 } else { 1.0 }
        } else {
            self.errors() as f64 / self.ref_len as f64
        }
    }
}

/// Minimum-edit alignment of `reference` to `hypothesis`, counting each kind of
/// error. Ties prefer a substitution, then a deletion, then an insertion.
pub fn align<T: PartialEq>(reference: &[T], hypothesis: &[T]) -> Ops {
    // Each cell: [cost, substitutions, deletions, insertions].
    let mut prev: Vec<[u32; 4]> = (0..=hypothesis.len()).map(|j| [j as u32, 0, 0, j as u32]).collect();
    for i in 1..=reference.len() {
        let mut cur = vec![[0u32; 4]; hypothesis.len() + 1];
        cur[0] = [i as u32, 0, i as u32, 0];
        for j in 1..=hypothesis.len() {
            let diag = prev[j - 1];
            let mut best = if reference[i - 1] == hypothesis[j - 1] { diag } else { [diag[0] + 1, diag[1] + 1, diag[2], diag[3]] };
            let up = prev[j];
            if up[0] + 1 < best[0] {
                best = [up[0] + 1, up[1], up[2] + 1, up[3]];
            }
            let left = cur[j - 1];
            if left[0] + 1 < best[0] {
                best = [left[0] + 1, left[1], left[2], left[3] + 1];
            }
            cur[j] = best;
        }
        prev = cur;
    }
    let [_, sub, del, ins] = prev[hypothesis.len()];
    Ops { sub, del, ins, ref_len: reference.len() as u32 }
}

/// Characters that are punctuation or symbols for scoring. Everything not listed
/// here is kept, which matters for Indic scripts: their vowel signs and viramas
/// are not "alphanumeric" to Rust but are part of the word.
fn is_punctuation(c: char) -> bool {
    if c.is_ascii_punctuation() {
        return true;
    }
    matches!(c,
        '\u{00A1}' | '\u{00A6}'..='\u{00A9}' | '\u{00AB}' | '\u{00AC}' | '\u{00AE}'..='\u{00B1}' | '\u{00B4}' | '\u{00B6}'..='\u{00B8}' | '\u{00BB}' | '\u{00BF}' | '\u{00D7}' | '\u{00F7}'
        | '\u{2010}'..='\u{2027}' | '\u{2030}'..='\u{205E}' | '\u{20A0}'..='\u{20CF}' | '\u{2190}'..='\u{2BFF}'
        | '\u{3001}'..='\u{3003}' | '\u{3008}'..='\u{3011}' | '\u{FF01}'..='\u{FF0F}' | '\u{FF1A}'..='\u{FF20}' | '\u{FF3B}'..='\u{FF40}' | '\u{FF5B}'..='\u{FF65}'
        | '\u{0964}' | '\u{0965}' // danda, double danda
        | '\u{060C}' | '\u{061B}' | '\u{061F}' | '\u{066A}'..='\u{066D}' // Arabic comma, semicolon, question mark
        | '\u{FEFF}'
    )
}

/// Old Malayalam spelling of a chillu (consonant + virama + ZWJ) → the atomic
/// chillu letter. Models and annotators use both; they must not count as errors.
fn atomic_chillu(base: char) -> Option<char> {
    Some(match base {
        '\u{0D23}' => '\u{0D7A}', // ണ
        '\u{0D28}' => '\u{0D7B}', // ന
        '\u{0D30}' => '\u{0D7C}', // ര
        '\u{0D32}' => '\u{0D7D}', // ല
        '\u{0D33}' => '\u{0D7E}', // ള
        '\u{0D15}' => '\u{0D7F}', // ക
        _ => return None,
    })
}

/// Normalize to scoring text: lowercase, punctuation dropped, apostrophes removed
/// (don't = dont), hyphens and slashes as spaces, Malayalam chillus unified, zero-width
/// joiners removed. Not Unicode NFC (no dependency for it); references and hypotheses
/// are normalized the same way, so only a mixed-form pair would differ.
pub fn normalize(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if let (Some(chillu), Some('\u{0D4D}'), Some('\u{200D}')) = (atomic_chillu(c), chars.get(i + 1).copied(), chars.get(i + 2).copied()) {
            out.push(chillu);
            i += 3;
            continue;
        }
        i += 1;
        match c {
            '\'' | '\u{2019}' | '\u{2018}' | '\u{02BC}' | '\u{200C}' | '\u{200D}' => {}
            '-' | '\u{2010}'..='\u{2015}' | '/' | '_' => out.push(' '),
            c if is_punctuation(c) => out.push(' '),
            c if c.is_whitespace() => out.push(' '),
            c => out.extend(c.to_lowercase()),
        }
    }
    out
}

/// The scoring words of `text`.
pub fn words(text: &str) -> Vec<String> {
    normalize(text).split_whitespace().map(str::to_owned).collect()
}

/// The scoring characters of `text`: its words joined, spaces dropped.
pub fn letters(text: &str) -> Vec<char> {
    normalize(text).chars().filter(|c| !c.is_whitespace()).collect()
}

/// Word and character alignment of one clip.
pub fn score(reference: &str, hypothesis: &str) -> (Ops, Ops) {
    (align(&words(reference), &words(hypothesis)), align(&letters(reference), &letters(hypothesis)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wer(r: &str, h: &str) -> f64 {
        score(r, h).0.rate()
    }

    #[test]
    fn counts_substitutions_insertions_and_deletions() {
        assert_eq!(wer("the cat sat", "The cat sat."), 0.0);
        assert!((wer("the cat sat", "the dog sat") - 1.0 / 3.0).abs() < 1e-9);
        assert!((wer("the cat sat", "the cat") - 1.0 / 3.0).abs() < 1e-9);
        assert!((wer("the cat", "the big cat") - 0.5).abs() < 1e-9);
        assert_eq!(wer("hello", ""), 1.0);
        let ops = score("a b c d", "a x c d e").0;
        assert_eq!((ops.sub, ops.del, ops.ins, ops.ref_len), (1, 0, 1, 4));
    }

    #[test]
    fn empty_reference_does_not_divide_by_zero() {
        assert_eq!(wer("", ""), 0.0);
        assert_eq!(wer("", "noise"), 1.0);
    }

    #[test]
    fn can_exceed_one_when_the_hypothesis_is_long() {
        assert!(wer("hi", "hi there how are you") > 1.0);
    }

    #[test]
    fn punctuation_case_and_apostrophes_are_ignored() {
        assert_eq!(words("Don't stop — please!"), ["dont", "stop", "please"]);
        assert_eq!(words("well-known \"quote\"… ok?"), ["well", "known", "quote", "ok"]);
        assert_eq!(words("it\u{2019}s"), ["its"]);
    }

    #[test]
    fn indic_words_keep_their_vowel_signs_and_viramas() {
        // Ends in a vowel sign (ി) and in a virama (്): neither is punctuation.
        assert_eq!(words("മലയാളം, ഭാഷ."), ["മലയാളം", "ഭാഷ"]);
        assert_eq!(words("അവൻ്"), ["അവൻ്"]);
        assert_eq!(words("नमस्ते। दुनिया"), ["नमस्ते", "दुनिया"]);
    }

    #[test]
    fn old_and_atomic_malayalam_chillu_are_the_same() {
        let old = "അവന്\u{200D}"; // ന + virama + ZWJ
        let atomic = "അവൻ";
        assert_eq!(words(old), words(atomic));
        assert_eq!(wer(atomic, old), 0.0);
    }

    #[test]
    fn character_rate_sees_what_word_rate_misses() {
        let (word, chars) = score("transcription", "transcripton");
        assert_eq!(word.rate(), 1.0);
        assert!(chars.rate() < 0.1);
    }

    #[test]
    fn digits_and_unicode_case_are_kept_or_folded() {
        assert_eq!(words("Ärger 42"), ["ärger", "42"]);
    }
}
