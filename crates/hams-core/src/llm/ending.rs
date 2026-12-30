//! How a sentence someone is still typing might end, for the phone keyboard to show
//! before anything is added.

use super::{Request, Task};

/// The most words an ending may have. A longer reply is an answer, not an ending.
const MAX_WORDS: usize = 12;
const MAX_CHARS: usize = 120;

const INSTRUCTION: &str = "The selected text is the start of a message the person is still typing. \
Its last word is complete. Guess how they would finish this sentence. Reply with only the words that come next, \
at most 10, in the same language and tone. Do not repeat what is already there, do not explain, \
and do not start a second sentence.";

pub fn request(sentence: &str, style_prompt: String, vocabulary: Vec<String>) -> Request {
    let task = Task::Edit { instruction: INSTRUCTION.into(), selection: Some(sentence.trim().to_string()) };
    Request { task, style_prompt, vocabulary }
}

/// What to put after `sentence`, with its leading space, from the model's reply. None when
/// the sentence is already closed or the reply isn't the ending of one.
pub fn ending(sentence: &str, reply: &str) -> Option<String> {
    let typed = sentence.trim();
    if typed.ends_with(is_stop) {
        return None;
    }
    let mut text = reply.trim().lines().next()?.trim().trim_matches('"').trim();
    // A model that wrote the whole sentence again.
    if let Some(rest) = after_prefix(text, typed) {
        text = rest;
    }
    text = text.trim_start_matches(['…', '.']).trim();
    // Only as far as this sentence goes.
    if let Some((at, stop)) = text.char_indices().find(|&(at, c)| is_stop(c) && text[at + c.len_utf8()..].chars().next().is_none_or(char::is_whitespace)) {
        text = &text[..at + stop.len_utf8()];
    }
    let fits = text.chars().any(char::is_alphanumeric)
        && text.split_whitespace().count() <= MAX_WORDS
        && text.chars().count() <= MAX_CHARS
        && !text.contains(|c: char| c.is_control() || c == '<' || c == '>');
    if !fits {
        return None;
    }
    let joined = sentence.ends_with(char::is_whitespace) || text.starts_with([',', ';', ':']);
    Some(if joined { text.to_string() } else { format!(" {text}") })
}

fn is_stop(c: char) -> bool {
    matches!(c, '.' | '!' | '?' | '…' | '。' | '！' | '？' | '।' | '۔' | '؟')
}

/// `text` after `prefix`, ignoring capitals.
fn after_prefix<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let mut chars = text.chars();
    for wanted in prefix.chars() {
        if !chars.next()?.to_lowercase().eq(wanted.to_lowercase()) {
            return None;
        }
    }
    Some(chars.as_str())
}

#[cfg(test)]
mod tests {
    use super::ending;

    #[test]
    fn the_ending_is_joined_with_one_space() {
        assert_eq!(ending("I will send the report", "by tomorrow morning."), Some(" by tomorrow morning.".into()));
        assert_eq!(ending("I will send the report ", "by tomorrow"), Some("by tomorrow".into()));
        assert_eq!(ending("Thanks for your help", ", it made my day"), Some(", it made my day".into()));
    }

    #[test]
    fn a_repeated_sentence_quotes_and_a_second_sentence_are_cut() {
        assert_eq!(ending("I will send it", "\"i will send it today. Let me know.\""), Some(" today.".into()));
        assert_eq!(ending("It costs about", "…2.5 lakh in total"), Some(" 2.5 lakh in total".into()));
    }

    #[test]
    fn nothing_is_offered_for_answers_empty_replies_or_closed_sentences() {
        let long = "one two three four five six seven eight nine ten eleven twelve thirteen";
        assert_eq!(ending("Can you tell me", long), None);
        assert_eq!(ending("Can you tell me", "  "), None);
        assert_eq!(ending("Can you tell me", "-"), None);
        assert_eq!(ending("Can you tell me", "<selected_text>"), None);
        assert_eq!(ending("Can you tell me?", "yes"), None);
    }
}
