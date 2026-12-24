//! Spoken emoji: "fire emoji" → 🔥. Only a known name followed by the word
//! "emoji" changes, so "the house is on fire" stays as it was said.
//! The names are in `rules/rules.json`.

use crate::rules::Compiled;

/// The most one phrase can repeat ("five fire emojis").
const MAX_REPEAT: usize = 5;

fn repeat(count: &str) -> usize {
    match count.to_ascii_lowercase().as_str() {
        "two" => 2,
        "three" => 3,
        "four" => 4,
        "five" => MAX_REPEAT,
        other => other.parse().unwrap_or(1).clamp(1, MAX_REPEAT),
    }
}

/// "I love emojis" is a sentence about emoji, not a request for a heart. The phone
/// keyboard has the same rule for typing (`ime/Emoji.kt`): change both.
const LOVES: [&str; 17] = [
    "i", "we", "you", "they", "people", "to", "do", "does", "not", "don't", "dont", "really", "also", "absolutely",
    "totally", "still", "would",
];

fn about_emoji(name: &str, before: &str, phrase: &str, counted: bool) -> bool {
    if name != "love" || counted {
        return false;
    }
    let previous = before.split_whitespace().next_back().unwrap_or_default().to_lowercase().replace('’', "'");
    LOVES.contains(&previous.as_str()) || phrase.to_lowercase().trim_end_matches([',', '.']).ends_with('s')
}

/// Replace every "<name> emoji" with the emoji.
pub fn apply(text: &str, rules: &Compiled) -> String {
    let Some(pattern) = &rules.emoji else { return text.to_string() };
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for found in pattern.captures_iter(text) {
        let whole = found.get(0).expect("match");
        let name = found["name"]
            .to_lowercase()
            .split(|c: char| c.is_whitespace() || c == '-')
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        // "e-mail" is the one name with a hyphen of its own.
        let Some(emoji) = rules.emoji_names.get(&name).or_else(|| rules.emoji_names.get(&name.replace(' ', "-"))) else {
            continue;
        };
        if about_emoji(&name, &text[..whole.start()], whole.as_str(), found.name("count").is_some()) {
            continue;
        }
        out.push_str(&text[last..whole.start()]);
        last = whole.end();

        let rest = &text[last..];
        let more = !rest.trim_start_matches([' ', '\t']).is_empty() && !rest.starts_with('\n');
        // "Really? Fire emoji" keeps its question mark. A comma before an emoji
        // goes, and so does a full stop when the emoji ends the line.
        if let Some(lead) = found.name("lead").map(|m| m.as_str()) {
            if matches!(lead, "!" | "?") || (lead == "." && more) {
                out.push_str(lead);
            }
        }
        if out.chars().next_back().is_some_and(|c| !c.is_whitespace()) {
            out.push(' ');
        }
        out.push_str(&emoji.repeat(found.name("count").map_or(1, |m| repeat(m.as_str()))));
        if rest.chars().next().is_some_and(char::is_alphanumeric) {
            out.push(' ');
        }
    }
    out.push_str(&text[last..]);
    out
}

#[cfg(test)]
mod tests {
    fn apply(text: &str) -> String {
        super::apply(text, &crate::rules::builtin())
    }

    #[test]
    fn a_spoken_name_becomes_the_emoji() {
        assert_eq!(apply("This is great fire emoji"), "This is great 🔥");
        assert_eq!(apply("Thumbs up emoji"), "👍");
        assert_eq!(apply("thumbs-up emoji"), "👍");
        assert_eq!(apply("Red Heart Emoji"), "❤️");
        assert_eq!(apply("broken heart emoji"), "💔");
        assert_eq!(apply("smiley face emoji"), "😊");
        assert_eq!(apply("campfire emoji"), "campfire emoji");
    }

    #[test]
    fn a_feeling_is_enough_of_a_name() {
        assert_eq!(apply("depression emoji"), "😞");
        assert_eq!(apply("I am done tired emoji"), "I am done 😫");
        assert_eq!(apply("so excited face emoji"), "so 🤩");
        assert_eq!(apply("I feel depressed"), "I feel depressed");
    }

    #[test]
    fn punctuation_around_the_phrase_is_tidied() {
        assert_eq!(apply("That's great. Fire emoji."), "That's great 🔥");
        assert_eq!(apply("Thanks, heart emoji."), "Thanks ❤️");
        assert_eq!(apply("Great. Fire emoji. See you."), "Great. 🔥 See you.");
        assert_eq!(apply("Really? Fire emoji"), "Really? 🔥");
        assert_eq!(apply("Fire emoji, heart emoji."), "🔥 ❤️");
        assert_eq!(apply("Done check mark emoji!"), "Done ✅!");
        assert_eq!(apply("Thanks\nheart emoji"), "Thanks\n❤️");
    }

    #[test]
    fn a_number_repeats_it() {
        assert_eq!(apply("three fire emojis"), "🔥🔥🔥");
        assert_eq!(apply("Nice, 2 clap emojis"), "Nice 👏👏");
        assert_eq!(apply("100 emoji"), "💯");
    }

    #[test]
    fn love_is_a_heart_unless_the_sentence_is_about_emoji() {
        assert_eq!(apply("love emoji"), "❤️");
        assert_eq!(apply("See you soon love emoji"), "See you soon ❤️");
        assert_eq!(apply("two love emojis"), "❤️❤️");
        for text in ["I love emoji.", "I love emojis", "My kids love emojis.", "I really love emoji", "We don’t love emoji"] {
            assert_eq!(apply(text), text);
        }
    }

    #[test]
    fn other_words_are_left_alone() {
        for text in ["The house is on fire.", "I love emoji.", "Which emoji do you like?", "blah emoji"] {
            assert_eq!(apply(text), text);
        }
    }
}
