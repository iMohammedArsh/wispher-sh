//! Rewrite: text someone pasted (usually an AI's) written again the way they write. It was
//! never spoken, so none of the speech clean-up runs on it: "um" and "new line" are words
//! here. Nothing is saved, so it can't be learned as their own writing.

use crate::error::{AppError, AppResult};
use crate::llm::{self, facts, prompts, Polisher, Task};
use crate::mystyle;

/// The most text one rewrite takes.
pub const MAX_CHARS: usize = 4_000;
/// The AI's answer has a length limit (about 1,000 tokens on Hams cloud), so longer text is
/// rewritten a piece at a time.
const PIECE_CHARS: usize = 1_800;

/// What the rewrite copies.
#[derive(Debug, Clone, PartialEq)]
pub enum Voice {
    /// Something they typed themselves (see `mystyle::WritingSamples`): the best there is.
    Own(String),
    /// The learned description of their style, for chats only: it was learned from speech.
    Guide(String),
    /// Plain writing that fits the kind of message.
    Plain,
}

/// `text` (a draft, or rough notes) written in `voice`, as a work message or a chat.
/// A piece whose numbers or "not"s change is asked for once more, then refused: there is
/// no half-right answer to send to someone.
pub async fn pasted(
    text: &str,
    voice: &Voice,
    work: bool,
    vocabulary: Vec<String>,
    polisher: &dyn Polisher,
) -> AppResult<String> {
    let text = plain(text);
    if text.is_empty() {
        return Err(AppError::Other("Paste some text first.".into()));
    }
    if text.chars().count() > MAX_CHARS {
        return Err(AppError::Other(format!("That's too long. Rewrite takes up to {MAX_CHARS} characters at a time.")));
    }
    // English examples and quoted words get copied into text in another script.
    let (style, own_writing) = match voice {
        Voice::Own(sample) if latin(&text) == latin(sample) => {
            (format!("<example>{}</example>", prompts::escape(&mystyle::mask(sample.trim()))), true)
        }
        Voice::Guide(guide) if latin(&text) => (guide.clone(), false),
        Voice::Guide(guide) => (without_latin_phrases(guide), false),
        Voice::Own(_) | Voice::Plain => (String::new(), false),
    };
    let listed = list_lines(&text) >= 3;
    let mut out = String::new();
    for (piece, gap) in pieces(&text, PIECE_CHARS) {
        let mut careful = false;
        let written = loop {
            let reply = polisher
                .run(llm::Request {
                    task: Task::Rewrite { text: piece.to_string(), work, own_writing, listed, careful },
                    style_prompt: style.clone(),
                    vocabulary: vocabulary.clone(),
                })
                .await?;
            let reply = as_written(piece, without_ai_marks(&plain(&reply)));
            let mut reply = mystyle::without_added_nicknames(piece, &reply);
            if work {
                reply = spelled_for_work(&reply);
            }
            match check(piece, &reply) {
                // Lost bullets are asked for again, but aren't worth refusing over.
                Ok(()) if !careful && lost_layout(piece, &reply) => careful = true,
                Ok(()) => break reply,
                Err(_) if !careful => careful = true,
                Err(why) => return Err(AppError::Other(format!("{why}, so the rewrite wasn't used. Try again."))),
            }
        };
        out.push_str(&written);
        out.push_str(gap);
    }
    Ok(out)
}

/// Why a reply can't stand in for `source`.
fn check(source: &str, reply: &str) -> Result<(), String> {
    prompts::vet_polish(source, reply).map_err(|_| "The AI's reply didn't look like your text".to_string())?;
    let (before, after) = (source.chars().count(), reply.chars().count());
    // A person says it shorter than an AI does, but not this much shorter.
    if before > 400 && after < before / 4 {
        return Err("The AI left out most of the text".to_string());
    }
    if latin(source) != latin(reply) {
        return Err("The AI translated your text".to_string());
    }
    facts::check(&without_set_phrases(source), &without_set_phrases(reply), false).map_err(|slip| slip.to_string())
}

/// A style without the English words it quotes and the English examples it shows, for text in
/// another script: a model copies them into it, whatever it is told.
fn without_latin_phrases(style: &str) -> String {
    let mut out = String::new();
    let mut rest = style;
    while let Some((before, after)) = rest.split_once("<example>") {
        let Some((example, after)) = after.split_once("</example>") else { break };
        out.push_str(before);
        if !latin(example) {
            out.push_str(&format!("<example>{example}</example>"));
        }
        rest = after;
    }
    out.push_str(rest);
    // Every other part between double quotes is a quoted phrase.
    let quoted = out.replace(['\u{201c}', '\u{201d}'], "\"");
    if quoted.matches('"').count() % 2 != 0 {
        return quoted;
    }
    quoted.split('"').enumerate().filter(|(i, part)| i % 2 == 0 || !latin(part)).map(|(_, part)| part).collect()
}

/// Puts "10:30" and "45,000" back where the reply wrote "1030" and "45000".
fn as_written(source: &str, mut reply: String) -> String {
    for word in source.split_whitespace() {
        let number = word.trim_matches(|c: char| !c.is_alphanumeric());
        if !number.contains([':', ',']) || !number.starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        let bare = number.replace([':', ','], "");
        if !bare.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let alone = |at: usize| {
            !reply[..at].ends_with(|c: char| c.is_alphanumeric()) && !reply[at + bare.len()..].starts_with(|c: char| c.is_alphanumeric())
        };
        if let Some(at) = reply.match_indices(&bare).map(|(at, _)| at).find(|at| alone(*at)) {
            reply.replace_range(at..at + bare.len(), number);
        }
    }
    reply
}

/// Whether most of the letters are Latin ones.
fn latin(text: &str) -> bool {
    let letters = text.chars().filter(|c| c.is_alphabetic());
    let (latin, other) = letters.fold((0, 0), |(l, o), c| if c < '\u{250}' { (l + 1, o) } else { (l, o + 1) });
    latin >= other
}

/// Without the turns of phrase that hold a "not" or "no" but deny nothing. An AI is full of
/// them and a rewrite rightly drops them, so they don't count as a changed fact.
fn without_set_phrases(text: &str) -> String {
    const SET: [&str; 8] =
        ["don't hesitate", "do not hesitate", "not just", "not only", "no need to worry", "no worries", "no problem", "no doubt"];
    let text = SET.iter().fold(text.to_lowercase().replace('\u{2019}', "'"), |text, phrase| text.replace(phrase, " "));
    // "Unable to" says what "can't" says.
    text.replace("unable", "not able")
}

/// Bulleted and numbered lines.
fn list_lines(text: &str) -> usize {
    text.lines()
        .map(str::trim_start)
        .filter(|line| {
            let number = line.trim_start_matches(|c: char| c.is_ascii_digit());
            line.starts_with("* ") || line.starts_with("- ") || line.starts_with("\u{2022} ")
                || (number.len() < line.len() && (number.starts_with(". ") || number.starts_with(") ")))
        })
        .count()
}

/// Whether most of the list lines are gone.
fn lost_layout(source: &str, reply: &str) -> bool {
    let before = list_lines(source);
    before >= 3 && list_lines(reply) * 3 < before * 2
}

/// Chat shorthand that typed notes carry into a work message, whatever the model is told.
fn spelled_for_work(text: &str) -> String {
    const FIXES: [(&str, &str); 10] = [
        ("cant", "can't"), ("dont", "don't"), ("didnt", "didn't"), ("doesnt", "doesn't"), ("isnt", "isn't"),
        ("im", "I'm"), ("ive", "I've"), ("pls", "please"), ("plz", "please"), ("u", "you"),
    ];
    let fix = |word: &str| {
        let core = word.trim_matches(|c: char| !c.is_alphanumeric());
        let Some((_, right)) = FIXES.iter().find(|(wrong, _)| core.eq_ignore_ascii_case(wrong)) else { return word.to_string() };
        // "U.S." is not "you", and neither is the u in "u-turn".
        let at = word.find(core).unwrap_or(0);
        if word[at + core.len()..].starts_with(['.', '-']) && word.len() > at + core.len() + 1 {
            return word.to_string();
        }
        let mut right = right.to_string();
        if core.starts_with(char::is_uppercase) {
            right[..1].make_ascii_uppercase();
        }
        word.replacen(core, &right, 1)
    };
    text.split('\n').map(|line| line.split(' ').map(fix).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n")
}

/// Without the Markdown marks an AI leaves in its text: bold and headings.
fn plain(text: &str) -> String {
    let lines: Vec<String> = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .lines()
        .map(|line| {
            let heading = line.trim_start_matches('#');
            let line = match heading.strip_prefix(' ') {
                Some(rest) if heading.len() < line.len() => rest,
                _ => line,
            };
            line.replace("**", "").trim_end().to_string()
        })
        .collect();
    crate::text::strip_controls(lines.join("\n").trim())
}

/// A long dash used as a pause is the best known sign of AI writing; a comma reads the same.
fn without_ai_marks(text: &str) -> String {
    let parts: Vec<&str> = text.split('\u{2014}').collect();
    let mut out = parts[0].to_string();
    for part in &parts[1..] {
        let before = out.trim_end_matches(' ');
        let after = part.trim_start_matches(' ');
        // Only between two words on one line; a dash that opens or ends a line stays.
        if before.ends_with(|c: char| c.is_alphanumeric()) && after.starts_with(|c: char| c.is_alphanumeric()) {
            // "Design \u{2014} We finished" is a label and what it says.
            let line = &before[before.rfind('\n').map_or(0, |at| at + 1)..];
            let label = line.split_whitespace().count() <= 3 && after.starts_with(char::is_uppercase);
            out.truncate(before.len());
            out.push_str(if label { ": " } else { ", " });
            out.push_str(after);
        } else {
            out.push('\u{2014}');
            out.push_str(part);
        }
    }
    out
}

/// `text` in pieces of at most `limit` characters, cut at the best break there is, each with
/// the gap that followed it.
fn pieces(text: &str, limit: usize) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some((end, _)) = rest.char_indices().nth(limit) {
        let window = &rest[..end];
        let after = |mark: &str| window.rfind(mark).map(|at| at + mark.trim_end().len()).filter(|at| *at > window.len() / 3);
        let cut = after("\n\n")
            .or_else(|| window.rfind('\n').filter(|at| *at > window.len() / 3))
            .or_else(|| after(". "))
            .or_else(|| after("? "))
            .or_else(|| after("! "))
            .or_else(|| window.rfind(' ').filter(|at| *at > 0))
            .unwrap_or(end);
        let piece = rest[..cut].trim_end();
        let next = rest[cut..].trim_start();
        out.push((piece, &rest[piece.len()..rest.len() - next.len()]));
        rest = next;
    }
    out.push((rest, ""));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::future::BoxFuture;
    use std::sync::{Arc, Mutex};

    /// Answers with `replies` in turn, then echoes the text.
    #[derive(Default)]
    struct Fake {
        replies: Mutex<Vec<String>>,
        seen: Arc<Mutex<Vec<(String, bool)>>>,
        styles: Mutex<Vec<(String, bool)>>,
    }

    impl Polisher for Fake {
        fn enabled(&self) -> bool {
            true
        }

        fn run(&self, request: llm::Request) -> BoxFuture<'static, AppResult<String>> {
            let Task::Rewrite { text, careful, own_writing, .. } = request.task else { panic!("only rewrites here") };
            self.styles.lock().unwrap().push((request.style_prompt.clone(), own_writing));
            self.seen.lock().unwrap().push((text.clone(), careful));
            let mut replies = self.replies.lock().unwrap();
            let reply = if replies.is_empty() { text } else { replies.remove(0) };
            Box::pin(async move { Ok(reply) })
        }
    }

    fn fake(replies: &[&str]) -> Fake {
        Fake { replies: Mutex::new(replies.iter().map(|r| r.to_string()).collect()), ..Fake::default() }
    }

    async fn rewrite(text: &str, fake: &Fake) -> AppResult<String> {
        pasted(text, &Voice::Plain, false, vec![], fake).await
    }

    #[tokio::test]
    async fn pasted_words_are_not_treated_as_speech() {
        let fake = fake(&[]);
        let text = "Um, add a new line here. Scratch that.\n\n- one\n- two";
        assert_eq!(rewrite(text, &fake).await.unwrap(), text);
    }

    #[tokio::test]
    async fn markdown_and_long_dashes_are_taken_out() {
        let fake = fake(&["**Done** \u{2014} see you at 5"]);
        assert_eq!(rewrite("## Update\nIt is **done**, see you at 5.", &fake).await.unwrap(), "Done, see you at 5");
        assert_eq!(fake.seen.lock().unwrap()[0].0, "Update\nIt is done, see you at 5.");
    }

    #[tokio::test]
    async fn a_dash_after_a_label_becomes_a_colon_and_translations_are_refused() {
        let labelled = fake(&["1. Design \u{2014} We finished it."]);
        assert_eq!(rewrite("1. Design \u{2014} We finished it.", &labelled).await.unwrap(), "1. Design: We finished it.");
        let english = fake(&["I will send it.", "I will send it."]);
        assert!(rewrite("سأرسل التقرير غدا", &english).await.is_err());
    }

    #[tokio::test]
    async fn numbers_stay_as_written() {
        let fake = fake(&["its at 45000 at 1030, order 110300"]);
        assert_eq!(rewrite("It is 45,000 at 10:30, order 110300.", &fake).await.unwrap(), "its at 45,000 at 10:30, order 110300");
    }

    #[test]
    fn english_phrases_are_left_out_of_a_style_for_other_scripts() {
        let style = "Say \"hey\" and \u{201c}thanks a lot\u{201d}. Short.\n<example>see you</example>\n<example>مرحبا</example>";
        assert_eq!(without_latin_phrases(style), "Say  and . Short.\n\n<example>مرحبا</example>");
    }

    #[tokio::test]
    async fn a_nickname_the_text_doesnt_have_is_never_added() {
        let fake = fake(&["Hi Sam, bro,\nBro, can you send it, bro? Thanks buddy."]);
        assert_eq!(rewrite("Hi Sam,\nCan you send it? Thanks.", &fake).await.unwrap(), "Hi Sam,\nCan you send it? Thanks.");
        assert_eq!(mystyle::without_added_nicknames("ok bro", "okay bro, done"), "okay bro, done");
    }

    #[tokio::test]
    async fn their_own_writing_is_sent_as_the_example_with_addresses_hidden() {
        let fake = fake(&[]);
        let voice = Voice::Own("Hi, mail me at a@b.com. Cheers".into());
        pasted("See you Monday.", &voice, true, vec![], &fake).await.unwrap();
        pasted("أراك غدا", &voice, true, vec![], &fake).await.unwrap();
        let styles = fake.styles.lock().unwrap();
        assert_eq!(styles[0], ("<example>Hi, mail me at [email]. Cheers</example>".to_string(), true));
        // English writing isn't copied into Arabic text.
        assert_eq!(styles[1], (String::new(), false));
    }

    #[tokio::test]
    async fn lost_bullets_are_asked_for_again_but_not_refused() {
        let list = "- apples\n- pears\n- plums";
        let fake = fake(&["apples, pears, plums", "apples, pears, plums"]);
        assert_eq!(rewrite(list, &fake).await.unwrap(), "apples, pears, plums");
        assert_eq!(fake.seen.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn work_messages_are_spelled_properly_and_chats_left_alone() {
        let reply = "Cant make it, pls tell u.s. team im out. Thank u.";
        let at_work = pasted(reply, &Voice::Plain, true, vec![], &fake(&[])).await.unwrap();
        assert_eq!(at_work, "Can't make it, please tell u.s. team I'm out. Thank you.");
        assert_eq!(rewrite(reply, &fake(&[])).await.unwrap(), reply);
    }

    #[tokio::test]
    async fn a_changed_number_is_asked_again_and_then_refused() {
        let once = fake(&["Pay 600 by Friday.", "Pay 500 by Friday."]);
        assert_eq!(rewrite("Please pay 500 by Friday.", &once).await.unwrap(), "Pay 500 by Friday.");
        assert_eq!(once.seen.lock().unwrap().iter().map(|s| s.1).collect::<Vec<_>>(), [false, true]);

        let twice = fake(&["Pay 600 by Friday.", "Pay 600 by Friday."]);
        let error = rewrite("Please pay 500 by Friday.", &twice).await.unwrap_err().user_message();
        assert!(error.contains("500") && error.contains("wasn't used"), "{error}");
    }

    #[tokio::test]
    async fn a_dropped_not_and_a_cut_off_answer_are_refused() {
        let dropped = fake(&["Please send it today.", "Please send it today."]);
        assert!(rewrite("Please do not send it today.", &dropped).await.is_err());
        let long = "This is a sentence that says something. ".repeat(20);
        assert!(rewrite(&long, &fake(&["Short.", "Short."])).await.is_err());
    }

    #[tokio::test]
    async fn dropping_a_stock_phrase_is_not_dropping_a_not() {
        let fake = fake(&["Ask me if you have questions."]);
        let text = "Please don\u{2019}t hesitate to ask me, not only now, if you have questions.";
        assert_eq!(rewrite(text, &fake).await.unwrap(), "Ask me if you have questions.");
    }

    #[tokio::test]
    async fn unable_to_is_the_same_as_cant() {
        let fake = fake(&["I am unable to send it."]);
        assert_eq!(rewrite("I cant send it.", &fake).await.unwrap(), "I am unable to send it.");
    }

    #[tokio::test]
    async fn long_text_goes_in_pieces_and_keeps_its_gaps() {
        let paragraph = "A sentence about the plan. ".repeat(45);
        let text = format!("{}\n\n{}\n\n{}", paragraph.trim(), paragraph.trim(), paragraph.trim());
        let fake = fake(&[]);
        assert_eq!(rewrite(&text, &fake).await.unwrap(), text);
        let seen = fake.seen.lock().unwrap();
        assert_eq!(seen.len(), 3);
        assert!(seen.iter().all(|(piece, _)| piece.chars().count() <= PIECE_CHARS));
    }

    #[test]
    fn pieces_put_back_together_are_the_text() {
        for text in ["short", &"word ".repeat(900), &"x".repeat(4000), &"ഇത് ഒരു വാക്യം. ".repeat(200)] {
            let text = text.trim();
            let joined: String = pieces(text, PIECE_CHARS).iter().flat_map(|(piece, gap)| [*piece, *gap]).collect();
            assert_eq!(joined, text);
        }
    }

    #[tokio::test]
    async fn nothing_and_too_much_are_refused_before_the_ai() {
        let fake = fake(&[]);
        assert!(rewrite("  **  ", &fake).await.is_err());
        assert!(rewrite(&"a ".repeat(MAX_CHARS), &fake).await.is_err());
        assert!(fake.seen.lock().unwrap().is_empty());
    }
}
