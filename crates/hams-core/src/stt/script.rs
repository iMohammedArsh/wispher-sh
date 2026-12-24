//! Is this text in a script the speaker can have meant?
//!
//! Stock Whisper can't write Malayalam (or Tamil, Telugu, Kannada, Sinhala well): asked to,
//! it answers in Devanagari or Tamil letters, loops, or emits bytes that aren't valid UTF-8
//! (shown as U+FFFD, the "?" boxes). Pasting that is worse than pasting nothing, so a
//! result in a script the user doesn't speak is an error, whichever engine made it.
//!
//! The check only runs when the user speaks one of [`GUARDED`]; for everyone else no
//! engine's text is ever second-guessed.

use super::SttRequest;

/// Writing systems this module tells apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Script {
    Latin,
    Devanagari,
    Bengali,
    Gurmukhi,
    Gujarati,
    Tamil,
    Telugu,
    Kannada,
    Malayalam,
    Sinhala,
    Arabic,
    Cyrillic,
    Cjk,
    Thai,
}

/// Languages whose stock-Whisper output is not trustworthy. When the user speaks one of
/// them the result is checked.
const GUARDED: &[&str] = &["ml", "ta", "te", "kn", "si"];

/// The script each language is written in. A code that is in neither this list nor
/// [`LATIN`] switches the check off (we don't know what to expect).
const SCRIPTS: &[(&str, Script)] = &[
    ("hi", Script::Devanagari),
    ("mr", Script::Devanagari),
    ("ne", Script::Devanagari),
    ("sa", Script::Devanagari),
    ("bn", Script::Bengali),
    ("as", Script::Bengali),
    ("pa", Script::Gurmukhi),
    ("gu", Script::Gujarati),
    ("ta", Script::Tamil),
    ("te", Script::Telugu),
    ("kn", Script::Kannada),
    ("ml", Script::Malayalam),
    ("si", Script::Sinhala),
    ("ar", Script::Arabic),
    ("fa", Script::Arabic),
    ("ur", Script::Arabic),
    ("ru", Script::Cyrillic),
    ("uk", Script::Cyrillic),
    ("bg", Script::Cyrillic),
    ("sr", Script::Cyrillic),
    ("zh", Script::Cjk),
    ("ja", Script::Cjk),
    ("ko", Script::Cjk),
    ("th", Script::Thai),
];

const LATIN: &[&str] = &[
    "en", "es", "fr", "de", "it", "pt", "nl", "id", "ms", "tl", "sv", "da", "no", "fi", "pl", "tr", "vi", "ro", "cs", "hu",
];

/// More than this share of the letters in a script the speaker doesn't use is wrong.
const FOREIGN_SHARE: f32 = 0.5;

fn script_of(c: char) -> Option<Script> {
    if !c.is_alphabetic() {
        return None;
    }
    Some(match c as u32 {
        0x0041..=0x024F | 0x1E00..=0x1EFF => Script::Latin,
        0x0400..=0x04FF => Script::Cyrillic,
        0x0600..=0x06FF | 0x0750..=0x077F => Script::Arabic,
        0x0900..=0x097F => Script::Devanagari,
        0x0980..=0x09FF => Script::Bengali,
        0x0A00..=0x0A7F => Script::Gurmukhi,
        0x0A80..=0x0AFF => Script::Gujarati,
        0x0B80..=0x0BFF => Script::Tamil,
        0x0C00..=0x0C7F => Script::Telugu,
        0x0C80..=0x0CFF => Script::Kannada,
        0x0D00..=0x0D7F => Script::Malayalam,
        0x0D80..=0x0DFF => Script::Sinhala,
        0x0E00..=0x0E7F => Script::Thai,
        0x3040..=0x30FF | 0x4E00..=0x9FFF | 0xAC00..=0xD7AF => Script::Cjk,
        _ => return None,
    })
}

/// Which of the speaker's languages `text` was written in, told from its letters. More than
/// one when those languages share a script. Empty when there are no letters to go by.
pub(crate) fn languages_of(text: &str, spoken: &[String]) -> Vec<String> {
    let mut counts: Vec<(Script, usize, char)> = Vec::new();
    for c in text.chars() {
        let Some(script) = script_of(c) else { continue };
        match counts.iter_mut().find(|(s, ..)| *s == script) {
            Some((_, n, _)) => *n += 1,
            None => counts.push((script, 1, c)),
        }
    }
    let Some(&(main, _, sample)) = counts.iter().max_by_key(|(_, n, _)| *n) else {
        return Vec::new();
    };
    let written_in = |code: &str| {
        SCRIPTS.iter().any(|(c, s)| *c == code && *s == main) || (main == Script::Latin && LATIN.contains(&code))
    };
    let mine: Vec<String> = spoken.iter().filter(|l| written_in(l)).cloned().collect();
    if !mine.is_empty() {
        return mine;
    }
    // Not a language they listed: name the usual one for these letters.
    let usual = match main {
        Script::Latin => "en",
        Script::Devanagari => "hi",
        Script::Bengali => "bn",
        Script::Gurmukhi => "pa",
        Script::Gujarati => "gu",
        Script::Tamil => "ta",
        Script::Telugu => "te",
        Script::Kannada => "kn",
        Script::Malayalam => "ml",
        Script::Sinhala => "si",
        Script::Arabic => "ar",
        Script::Cyrillic => "ru",
        Script::Thai => "th",
        Script::Cjk => match sample as u32 {
            0xAC00..=0xD7AF => "ko",
            0x3040..=0x30FF => "ja",
            _ => "zh",
        },
    };
    vec![usual.to_string()]
}

/// The languages the user wants this audio written in: the fixed one, else the list.
fn wanted(request: &SttRequest) -> Vec<&str> {
    let fixed = request.language.trim();
    if !fixed.is_empty() && fixed != "auto" {
        return vec![fixed];
    }
    request.languages.iter().map(|l| l.trim()).filter(|l| !l.is_empty() && *l != "auto").collect()
}

/// Whether the user speaks a language stock Whisper can't write, so engines that can't
/// write it must not be trusted with it. `ml` is the one that matters most.
pub fn wants_guarded(request: &SttRequest) -> bool {
    wanted(request).iter().any(|l| GUARDED.contains(l))
}

/// The languages the user speaks that stock Whisper can't write ([`GUARDED`]).
pub fn guarded_wanted(request: &SttRequest) -> Vec<&str> {
    wanted(request).into_iter().filter(|l| GUARDED.contains(l)).collect()
}

/// Whether the user speaks Malayalam (fixed, or among the languages detection may pick).
pub fn wants_malayalam(request: &SttRequest) -> bool {
    wanted(request).contains(&"ml")
}

/// The text is in the wrong script for what the user speaks (or has the broken-character
/// marks stock Whisper leaves when it can't spell a language). `false` when the check
/// doesn't apply, and for empty text.
pub fn wrong_script(text: &str, request: &SttRequest) -> bool {
    let wanted = wanted(request);
    if !wanted.iter().any(|l| GUARDED.contains(l)) {
        return false;
    }
    if text.contains('\u{FFFD}') {
        return true;
    }
    let mut allowed = Vec::new();
    for language in &wanted {
        match SCRIPTS.iter().find(|(code, _)| code == language) {
            Some((_, script)) => allowed.push(*script),
            None if LATIN.contains(language) => allowed.push(Script::Latin),
            None => return false,
        }
    }
    let (mut total, mut foreign) = (0usize, 0usize);
    for script in text.chars().filter_map(script_of) {
        total += 1;
        if !allowed.contains(&script) {
            foreign += 1;
        }
    }
    total > 0 && foreign as f32 / total as f32 > FOREIGN_SHARE
}

#[cfg(test)]
mod tests {
    use super::*;

    const MALAYALAM: &str = "ഇന്ന് ഞാൻ ഓഫീസിൽ പോകുന്നു";
    const HINDI: &str = "आज मैं ऑफिस जा रहा हूँ";

    fn ask(language: &str, languages: &[&str]) -> SttRequest {
        SttRequest { language: language.into(), languages: languages.iter().map(|l| l.to_string()).collect(), ..Default::default() }
    }

    #[test]
    fn malayalam_in_malayalam_letters_is_fine() {
        assert!(!wrong_script(MALAYALAM, &ask("ml", &[])));
        assert!(!wrong_script(MALAYALAM, &ask("auto", &["en", "ml"])));
    }

    #[test]
    fn hindi_letters_for_a_malayalam_speaker_are_wrong() {
        assert!(wrong_script(HINDI, &ask("ml", &[])));
        assert!(wrong_script(HINDI, &ask("auto", &["en", "ml"])));
    }

    #[test]
    fn broken_character_marks_are_wrong_even_among_good_letters() {
        assert!(wrong_script(&format!("{MALAYALAM} \u{FFFD}\u{FFFD}"), &ask("ml", &[])));
    }

    #[test]
    fn a_bilingual_speaker_may_get_english_or_malayalam() {
        let both = ask("auto", &["en", "ml"]);
        assert!(!wrong_script("Send the report to Anna.", &both));
        assert!(!wrong_script(&format!("Okay {MALAYALAM}"), &both));
    }

    #[test]
    fn english_for_a_malayalam_only_speaker_is_wrong() {
        // The server writes Malayalam letters for a fixed Malayalam request; English
        // here means an engine that translated or couldn't spell it.
        assert!(wrong_script("Today I am going to the office.", &ask("ml", &[])));
    }

    #[test]
    fn nobody_else_is_second_guessed() {
        assert!(!wrong_script(HINDI, &ask("hi", &[])));
        assert!(!wrong_script(HINDI, &ask("auto", &["hi", "en"])), "Hindi speaker: no guarded language");
        assert!(!wrong_script("anything \u{FFFD}", &ask("en", &[])));
        assert!(!wrong_script(HINDI, &ask("auto", &[])), "no language list: nothing to compare with");
    }

    #[test]
    fn a_hindi_and_malayalam_speaker_may_get_either() {
        let both = ask("auto", &["hi", "ml"]);
        assert!(!wrong_script(HINDI, &both));
        assert!(!wrong_script(MALAYALAM, &both));
    }

    #[test]
    fn an_unknown_language_in_the_list_switches_the_check_off() {
        assert!(!wrong_script(HINDI, &ask("auto", &["ml", "xx"])));
    }

    #[test]
    fn digits_and_punctuation_alone_pass() {
        assert!(!wrong_script("123, 456.", &ask("ml", &[])));
        assert!(!wrong_script("", &ask("ml", &[])));
    }

    #[test]
    fn which_requests_want_malayalam() {
        assert!(wants_malayalam(&ask("ml", &[])));
        assert!(wants_malayalam(&ask("auto", &["en", "ml"])));
        assert!(!wants_malayalam(&ask("auto", &["en", "ta"])));
        assert!(wants_guarded(&ask("auto", &["en", "ta"])));
        assert!(!wants_guarded(&ask("en", &["ml"])), "a fixed language wins over the list");
    }
}
