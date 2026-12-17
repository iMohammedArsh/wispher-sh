//! Did the AI's tidy-up keep the facts? A polish may reword, but a number or a "not" that
//! changes turns a message into a different one, and nobody rereads every word to catch it.
//! Both texts are read the same way, so "two thirty" and "2:30" are one number. Runs on
//! this computer, costs no AI call. English number words and negations; digits in any language.

use std::collections::HashSet;
use std::fmt;

/// What the AI got wrong. `Display` quotes the user's words, so it is for the screen only:
/// never log it.
#[derive(Debug, PartialEq, Eq)]
pub enum Slip {
    Changed(String, String),
    Dropped(String),
    Added(String),
    Moved,
    NotDropped,
    NotAdded,
}

impl fmt::Display for Slip {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Slip::Changed(said, written) => write!(f, "The AI changed {said} to {written}"),
            Slip::Dropped(said) => write!(f, "The AI dropped {said}"),
            Slip::Added(written) => write!(f, "The AI added {written}"),
            Slip::Moved => f.write_str("The AI moved your numbers around"),
            Slip::NotDropped => f.write_str("The AI dropped a \u{201c}not\u{201d} or \u{201c}no\u{201d}"),
            Slip::NotAdded => f.write_str("The AI added a \u{201c}not\u{201d} or \u{201c}no\u{201d}"),
        }
    }
}

/// Compare the plain transcript with the AI's reply. A `report` moves things under headings
/// and may say a "no" twice, so order and repeats aren't held against it.
pub fn check(spoken: &str, reply: &str, report: bool) -> Result<(), Slip> {
    let (mut said, wrote) = (tokens(spoken), tokens(reply));
    // "5.30" and "5:30" are one time, whichever of the two the AI picks.
    for token in said.iter_mut() {
        let other = if token.word.contains(':') { token.word.replace(':', ".") } else { token.word.replace('.', ":") };
        if other != token.word && wrote.iter().any(|t| t.word == other) {
            token.word = other;
        }
    }
    // A reply that shares few words with what was said is a translation: its number words
    // and "not"s can't be compared, but digits must still come through.
    let same_language = report || mostly_reused(&said, &wrote);
    let english = said.iter().any(|t| ENGLISH.contains(&t.word.as_str()));
    let (mut said_numbers, wrote_numbers) = (numbers(&said), numbers(&wrote));
    soften_corrected(&said, &mut said_numbers);

    let values = |list: &[Number]| list.iter().map(|n| n.value.clone()).collect::<HashSet<_>>();
    let (said_values, wrote_values) = (values(&said_numbers), values(&wrote_numbers));
    let missing = said_numbers.iter().find(|n| !n.soft && (same_language || n.digits) && !wrote_values.contains(&n.value));
    // Outside English, a number word turned into digits would look like an invented number.
    let added = wrote_numbers
        .iter()
        .find(|n| !n.soft && same_language && (english || missing.is_some()) && !said_values.contains(&n.value));
    match (missing, added) {
        (Some(said), Some(wrote)) => return Err(Slip::Changed(said.shown.clone(), wrote.shown.clone())),
        (Some(said), None) => return Err(Slip::Dropped(said.shown.clone())),
        (None, Some(wrote)) => return Err(Slip::Added(wrote.shown.clone())),
        (None, None) => {}
    }

    // "Move it from 4 to 5" must not come back as "from 5 to 4".
    if !report {
        let order = |list: &[Number], other: &[Number]| {
            let shared: HashSet<&str> = other.iter().filter(|n| !n.soft).map(|n| n.value.as_str()).collect();
            let mut order: Vec<String> =
                list.iter().filter(|n| !n.soft && shared.contains(n.value.as_str())).map(|n| n.value.clone()).collect();
            order.dedup();
            order
        };
        if order(&said_numbers, &wrote_numbers) != order(&wrote_numbers, &said_numbers) {
            return Err(Slip::Moved);
        }
    }

    if same_language {
        let (before, after) = (negations(&said), negations(&wrote));
        if after < before {
            return Err(Slip::NotDropped);
        }
        if after > before && (!report || before == 0) {
            return Err(Slip::NotAdded);
        }
    }
    Ok(())
}

struct Token {
    /// Lowercase, without surrounding punctuation.
    word: String,
    /// As written, without surrounding punctuation.
    shown: String,
    /// Punctuation or a line break follows, so a number can't run on into the next word.
    ends: bool,
    /// "1." or "2)" at the start of a line.
    list_marker: bool,
}

fn tokens(text: &str) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::new();
    for line in text.lines() {
        let start = out.len();
        for chunk in line.split_whitespace() {
            let chunk = chunk.replace('\u{2019}', "'");
            let first = out.len() == start;
            // "twenty-five" is one number, and so is "98470-12345"; "2-3" and "4–5" are two.
            let short = |p: &str| (1..=2).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit());
            let range = chunk.contains(['\u{2013}', '\u{2014}'])
                || chunk.trim_end_matches(|c: char| !c.is_alphanumeric()).split_once('-').is_some_and(|(a, b)| short(a) && short(b));
            for part in chunk.split(['-', '\u{2013}', '\u{2014}']) {
                let shown = part.trim_matches(|c: char| !c.is_alphanumeric()).to_string();
                let tail = &part[part.trim_end_matches(|c: char| !c.is_alphanumeric()).len()..];
                let ends = range || tail.contains(['.', ',', ';', ':', '!', '?', ')']);
                let list_marker = first
                    && (1..=2).contains(&shown.len())
                    && shown.bytes().all(|b| b.is_ascii_digit())
                    && tail.starts_with(['.', ')']);
                if shown.is_empty() {
                    continue;
                }
                out.push(Token { word: shown.to_lowercase(), shown, ends, list_marker });
            }
        }
        // A bullet or heading on the next line never joins this one.
        if let Some(last) = out[start..].last_mut() {
            last.ends = true;
        }
    }
    out
}

#[derive(Clone, Copy)]
enum Word {
    /// Below 100.
    Small(u64),
    Hundred,
    Times(u64),
    Ordinal(u64),
}

fn number_word(word: &str) -> Option<Word> {
    const UNITS: [&str; 20] = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen",
        "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen",
    ];
    const TENS: [&str; 8] = ["twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    const ORDINALS: [&str; 19] = [
        "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth", "eleventh", "twelfth",
        "thirteenth", "fourteenth", "fifteenth", "sixteenth", "seventeenth", "eighteenth", "nineteenth",
    ];
    let at = |list: &[&str]| list.iter().position(|w| *w == word).map(|i| i as u64);
    match word {
        "hundred" => Some(Word::Hundred),
        "thousand" => Some(Word::Times(1_000)),
        "lakh" | "lakhs" => Some(Word::Times(100_000)),
        "million" => Some(Word::Times(1_000_000)),
        "crore" | "crores" => Some(Word::Times(10_000_000)),
        "billion" => Some(Word::Times(1_000_000_000)),
        "twentieth" => Some(Word::Ordinal(20)),
        "thirtieth" => Some(Word::Ordinal(30)),
        _ => at(&UNITS)
            .map(Word::Small)
            .or_else(|| at(&TENS).map(|i| Word::Small(20 + i * 10)))
            .or_else(|| at(&ORDINALS).map(|i| Word::Ordinal(i + 1))),
    }
}

/// The digits of a token like "2:30", "15,000", "SF6" or "3.5", with ":00" left off.
fn digits(word: &str) -> Option<String> {
    let chars: Vec<char> = word.chars().collect();
    let digit = |i: usize| chars.get(i).is_some_and(char::is_ascii_digit);
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == ':' && chars.get(i + 1) == Some(&'0') && chars.get(i + 2) == Some(&'0') && !digit(i + 3) {
            i += 3;
            continue;
        }
        if chars[i].is_ascii_digit() || (chars[i] == '.' && i > 0 && digit(i - 1) && digit(i + 1)) {
            out.push(chars[i]);
        }
        i += 1;
    }
    (!out.is_empty()).then_some(out)
}

struct Number {
    /// Digits only, without leading zeros: "two ten", "2:10" and "02:10" are all "210".
    value: String,
    shown: String,
    /// May be reworded away: an ordinal, a lone "one", a list number, or something the
    /// speaker corrected.
    soft: bool,
    /// Heard as digits, so it must survive even a translation.
    digits: bool,
    /// The last token it came from.
    end: usize,
}

/// A number being put together from several words.
#[derive(Default)]
struct Run {
    parts: String,
    total: u64,
    current: Option<u64>,
    /// The next small word adds on if it is below this ("twenty five", "three hundred and five").
    room: u64,
}

impl Run {
    fn flush(&mut self) {
        if self.current.is_some() || self.total > 0 {
            self.parts.push_str(&(self.total.saturating_add(self.current.unwrap_or(0))).to_string());
        }
        (self.total, self.current, self.room) = (0, None, 0);
    }

    fn small(&mut self, value: u64) {
        match self.current {
            Some(current) if value < self.room => self.current = Some(current + value),
            // "two ten": the first number is finished.
            Some(_) => {
                self.flush();
                self.current = Some(value);
            }
            None => self.current = Some(value),
        }
        self.room = if value >= 20 && value.is_multiple_of(10) { 10 } else { 0 };
    }
}

fn numbers(tokens: &[Token]) -> Vec<Number> {
    let is_number = |t: &Token| number_word(&t.word).is_some() || digits(&t.word).is_some();
    let mut out = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if !is_number(&tokens[i]) {
            i += 1;
            continue;
        }
        let start = i;
        let (mut run, mut spoken_digits, mut words) = (Run::default(), false, 0);
        // Whether the last word so far is "fifth" and the like.
        let mut ordinal;
        loop {
            let token = &tokens[i];
            ordinal = false;
            words += 1;
            match number_word(&token.word) {
                Some(Word::Small(v)) => run.small(v),
                Some(Word::Ordinal(v)) => {
                    run.small(v);
                    ordinal = true;
                }
                Some(Word::Hundred) => {
                    run.current = Some(run.current.unwrap_or(1).saturating_mul(100));
                    run.room = 100;
                }
                Some(Word::Times(times)) => {
                    run.total = run.total.saturating_add(run.current.take().unwrap_or(1).saturating_mul(times));
                    run.room = 0;
                }
                None if token.word == "oh" => run.small(0),
                None if token.word == "and" => words -= 1,
                None => {
                    let value = digits(&token.word).unwrap_or_default();
                    spoken_digits = true;
                    run.flush();
                    let multiplied = !token.ends
                        && tokens.get(i + 1).is_some_and(|t| matches!(number_word(&t.word), Some(Word::Hundred | Word::Times(_))));
                    match value.parse() {
                        Ok(number) if multiplied => run.current = Some(number),
                        _ => run.parts.push_str(&value),
                    }
                }
            }
            if tokens[i].ends || tokens[i].list_marker {
                break;
            }
            let Some(next) = tokens.get(i + 1) else { break };
            let joins = is_number(next)
                // "two oh five" and "three hundred and five".
                || (matches!(next.word.as_str(), "oh" | "and")
                    && !next.ends
                    && (next.word == "oh" || run.room == 100 || (run.current.is_none() && run.total > 0))
                    && tokens.get(i + 2).is_some_and(is_number));
            if !joins {
                break;
            }
            i += 1;
        }
        run.flush();
        let shown: String = tokens[start..=i].iter().map(|t| t.shown.as_str()).collect::<Vec<_>>().join(" ");
        let value = run.parts.trim_start_matches('0');
        let lone_one = words == 1 && tokens[start].word == "one";
        out.push(Number {
            value: if value.is_empty() || value.starts_with('.') { format!("0{value}") } else { value.to_string() },
            shown: shown.chars().take(24).collect(),
            soft: ordinal || lone_one || tokens[start].list_marker,
            digits: spoken_digits,
            end: i,
        });
        i += 1;
    }
    out
}

/// "At 4, no, 5": the 4 was taken back, so the AI is right to leave it out.
fn soften_corrected(tokens: &[Token], numbers: &mut [Number]) {
    for (i, token) in tokens.iter().enumerate() {
        let next = tokens.get(i + 1).map(|t| t.word.as_str());
        let corrects = match token.word.as_str() {
            "no" => token.ends || matches!(next, Some("wait" | "sorry")),
            "sorry" | "actually" | "wait" | "correction" | "rather" => true,
            "i" => next == Some("mean"),
            "make" => next == Some("that"),
            _ => false,
        };
        if !corrects {
            continue;
        }
        if let Some(number) = numbers.iter_mut().rev().find(|n| n.end < i && i - n.end <= 4) {
            number.soft = true;
        }
    }
}

fn negations(tokens: &[Token]) -> usize {
    tokens
        .iter()
        .enumerate()
        .filter(|(i, t)| match t.word.as_str() {
            // "No, Friday." takes something back; "no fault" says something.
            "no" => !t.ends && !matches!(tokens.get(i + 1).map(|t| t.word.as_str()), Some("no" | "wait" | "sorry")),
            "not" | "never" | "cannot" | "nor" | "without" | "nothing" | "none" | "nobody" | "nowhere" | "neither" | "dont"
            | "doesnt" | "didnt" | "isnt" | "arent" | "wasnt" | "werent" | "cant" | "couldnt" | "wont" | "wouldnt"
            | "shouldnt" | "havent" | "hasnt" => true,
            word => word.ends_with("n't"),
        })
        .count()
}

const ENGLISH: [&str; 22] = [
    "the", "is", "are", "to", "and", "you", "it", "we", "i", "of", "not", "for", "at", "my", "this", "that", "was", "be", "have",
    "with", "don't", "can't",
];

fn mostly_reused(said: &[Token], wrote: &[Token]) -> bool {
    let heard: HashSet<&str> = said.iter().map(|t| t.word.as_str()).collect();
    let words: Vec<&str> = wrote.iter().map(|t| t.word.as_str()).filter(|w| !w.contains(|c: char| c.is_ascii_digit())).collect();
    let reused = words.iter().filter(|w| heard.contains(*w)).count();
    reused * 100 >= words.len() * 35
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn kept(spoken: &str, reply: &str) {
        assert_eq!(check(spoken, reply, false), Ok(()), "{spoken} → {reply}");
    }

    #[track_caller]
    fn caught(spoken: &str, reply: &str, slip: Slip) {
        assert_eq!(check(spoken, reply, false), Err(slip), "{spoken} → {reply}");
    }

    fn changed(said: &str, written: &str) -> Slip {
        Slip::Changed(said.into(), written.into())
    }

    #[test]
    fn a_number_written_differently_is_the_same_number() {
        kept("meet me at two thirty", "Meet me at 2:30.");
        kept("it tripped at two oh five", "It tripped at 02:05.");
        kept("we sold twenty five of them", "We sold 25 of them.");
        kept("it is three hundred and five volts", "It is 305 volts.");
        kept("send fifteen thousand to the vendor", "Send 15,000 to the vendor.");
        kept("the budget is 5 lakh", "The budget is 5 lakh.");
        kept("the budget is five lakh", "The budget is 500000.");
        kept("the year is twenty twenty six", "The year is 2026.");
        kept("call me at four o'clock", "Call me at 4:00.");
        kept("see you on the twenty fifth", "See you on the 25th.");
        kept("the SF six level is low", "The SF6 level is low.");
        kept("it costs five dollars", "It costs $5.");
        kept("we need 2 to 3 days", "We need 2–3 days.");
        kept("we need 2 to 3 days", "We need 2-3 days.");
        kept("call 98470 12345", "Call 98470-12345.");
        kept("come at 5.30", "Come at 5:30.");
        kept("come at 5:30", "Come at 5.30.");
        kept("one of the pumps is running", "1 of the pumps is running.");
        kept("first check the oil second check the fan", "1. Check the oil\n2. Check the fan");
        kept("number one buy milk number two buy eggs", "1. Buy milk\n2. Buy eggs");
    }

    #[test]
    fn a_self_correction_may_be_resolved() {
        kept("meet at 4, no, 5", "Meet at 5.");
        kept("meet at four no wait five", "Meet at 5.");
        kept("send 20, sorry, send 30 units", "Send 30 units.");
        kept("the meeting is at 2, actually make that 3", "The meeting is at 3.");
    }

    #[test]
    fn a_changed_number_is_caught() {
        caught("I can come at 4:30", "I can come at 5:30.", changed("4:30", "5:30"));
        caught("send fifteen boxes to the site", "Send 50 boxes to the site.", changed("fifteen", "50"));
        caught("the reading is 3.5 amps", "The reading is 35 amps.", changed("3.5", "35"));
        // A lone "one" may be reworded away, but a number in its place is still new.
        caught("call me at one", "Call me at two.", Slip::Added("two".into()));
        caught("feeder 3 and feeder 4 tripped", "Feeder 3 tripped.", Slip::Dropped("4".into()));
        caught("the breaker tripped", "The breaker tripped at 2:10.", Slip::Added("2:10".into()));
        caught("move it from 4 to 5", "Move it from 5 to 4.", Slip::Moved);
        caught("meet at 4, no, 5", "Meet at 6.", changed("5", "6"));
    }

    #[test]
    fn a_lost_or_invented_not_is_caught() {
        caught("I can't come on Friday", "I can come on Friday.", Slip::NotDropped);
        caught("do not open the isolator", "Open the isolator.", Slip::NotDropped);
        caught("there is no fault on the line", "There is a fault on the line.", Slip::NotDropped);
        caught("you should restart it", "You shouldn't restart it.", Slip::NotAdded);
    }

    #[test]
    fn contractions_and_interjections_are_not_slips() {
        kept("I do not think it is ready", "I don't think it is ready.");
        kept("we cannot ship it", "We can't ship it.");
        kept("I dont know", "I don't know.");
        kept("no, I think Friday is fine", "I think Friday is fine.");
    }

    #[test]
    fn other_languages_and_translations_are_left_alone_but_keep_their_digits() {
        kept("നാളെ 5 മണിക്ക് വരാം", "നാളെ 5 മണിക്ക് വരാം.");
        kept("je ne viens pas à quatre heures", "Je ne viens pas à 4 heures.");
        // Asked to translate: the words change, the figures may not.
        kept("I will not be there at five", "Je ne serai pas là à cinq heures.");
        caught("നാളെ 5 മണിക്ക് വരാം", "I'll come tomorrow at 6.", Slip::Dropped("5".into()));
    }

    #[test]
    fn a_report_may_move_things_under_headings() {
        let spoken = "permit 12 is still open, feeder 3 tripped at 2:10, no damage found";
        let report = "Alarms and events\n- 02:10: Feeder 3 tripped\n- No damage found\n\nPermits\n- Permit 12 is still open";
        assert_eq!(check(spoken, report, true), Ok(()));
        assert_eq!(check(spoken, &report.replace("02:10", "02:40"), true), Err(changed("2:10", "02:40")));
        assert_eq!(check(spoken, &report.replace("No damage", "Damage"), true), Err(Slip::NotDropped));
    }

    #[test]
    fn odd_input_does_not_panic() {
        for text in ["", "   \n\n", "and oh and", "hundred hundred hundred thousand crore billion billion", "999999999999999999999999 billion", ":00 . - – 0.0"] {
            let _ = check(text, text, false);
            let _ = check(text, "", true);
        }
        let big = "crore ".repeat(10_000);
        let _ = check(&big, &big, false);
    }
}
