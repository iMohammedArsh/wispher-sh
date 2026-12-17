//! Times as figures with a colon: "at four thirty" and "at 4.30" → "at 4:30", "nine pm" →
//! "9 pm". Numbers are everywhere, so only what reads clearly as a time changes: after "at",
//! "by", "until" and the like, or before "am", "pm" or "o'clock". English only.

use std::sync::LazyLock;

use regex::Regex;

const UNIT: &str = "one|two|three|four|five|six|seven|eight|nine";
const TEEN: &str = "ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen";

/// An hour, then either minutes (with "am" or "pm" perhaps) or "am", "pm" or "o'clock".
static SPOKEN: LazyLock<Regex> = LazyLock::new(|| {
    let hour = format!("{TEEN}|{UNIT}");
    let minute = format!("(?:oh|o)[ -](?:{UNIT})|{TEEN}|(?:twenty|thirty|forty|fifty)(?:[ -](?:{UNIT}))?");
    let half = r"[ap]\.m\.|(?:am|pm|o['\u{2019}]clock)\b";
    Regex::new(&format!(r"(?i)\b(?P<hour>{hour})(?:[ -](?P<minute>{minute})\b(?:[ ]+(?P<half>{half}))?|[ ]+(?P<only>{half}))"))
        .expect("a valid pattern")
});

/// The speech model's own way of writing a time: "4.30", "14.25 p.m.".
static DOTTED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?P<hour>2[0-3]|1[0-9]|0?[1-9])\.(?P<minute>[0-5][0-9])(?P<half>[ ]?(?:[ap]\.m\.|(?:am|pm)\b))?")
        .expect("a valid pattern")
});

/// A time just written, which "to four thirty" or "and 5.15" carries on from.
static AFTER_A_TIME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)[0-9]:[0-9]{2}(?:[ ]?[ap]\.?m\.?)?[ ]*(?:to|and|or|-|\x{2013})[ ]*$").expect("a valid pattern")
});

/// A time usually follows one of these.
const BEFORE: [&str; 9] = ["at", "by", "until", "till", "before", "after", "around", "since", "from"];

/// "Since nineteen fifty" is a year, so the hours above twelve need a clearer one.
const BEFORE_LATE_HOUR: [&str; 5] = ["at", "by", "until", "till", "around"];

/// "Sold at two fifty" is a price and "voltage at 1.05" a reading.
const NOT_A_TIME: [&str; 20] = [
    "price", "priced", "sold", "sell", "selling", "cost", "costs", "rate", "bought", "reading", "voltage", "current", "load",
    "pressure", "temperature", "level", "frequency", "stood", "version", "ratio",
];

/// What follows a quantity, never a time.
const QUANTITY: [&str; 71] = [
    "a.m", "kv", "kilovolts", "volts", "volt", "v", "amps", "amp", "mw", "mva", "mvar", "kw", "hz", "hertz", "degrees", "degree",
    "percent", "per", "dollars", "rupees", "pounds", "euros", "each", "people", "persons", "units", "pieces", "times", "minute",
    "minutes", "hour", "hours", "day", "days", "week", "weeks", "month", "months", "year", "years", "inch", "inches", "feet", "foot",
    "meters", "metres", "km", "kilometers", "kg", "grams", "litres", "liters", "litre", "liter", "psi", "bar", "rpm", "ohms",
    "miles", "mph", "hundred", "thousand", "lakh", "crore", "million", "billion", "cm", "mm", "gb", "mb", "seconds",
];

fn value(word: &str) -> u32 {
    const SMALL: [&str; 20] = [
        "oh", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen",
        "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen",
    ];
    word.split([' ', '-'])
        .map(|w| {
            let w = w.to_ascii_lowercase();
            match w.as_str() {
                "twenty" => 20,
                "thirty" => 30,
                "forty" => 40,
                "fifty" => 50,
                _ => SMALL.iter().position(|s| *s == w).unwrap_or(0) as u32,
            }
        })
        .sum()
}

/// The words of the current sentence before `end`, nearest first.
fn words_before(text: &str, end: usize) -> impl Iterator<Item = String> + '_ {
    let sentence = text[..end].rsplit(['.', '!', '?', '\n']).next().unwrap_or_default();
    sentence.split_whitespace().rev().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase())
}

/// Whether what follows makes this a count or a measure: "four twenty-litre cans".
fn is_quantity(after: &str) -> bool {
    if after.starts_with(['-', '%']) {
        return true;
    }
    let next = after.trim_start_matches(' ');
    let word: String = next.chars().take_while(|c| c.is_alphanumeric() || *c == '-').collect::<String>().to_lowercase();
    let first = word.split('-').next().unwrap_or_default();
    QUANTITY.contains(&first) || value(first) > 0 || first.starts_with(|c: char| c.is_ascii_digit())
}

/// Whether the words so far rule a price or a reading out.
fn follows_a_measure(text: &str, start: usize) -> bool {
    words_before(text, start).take(4).any(|w| NOT_A_TIME.contains(&w.as_str()))
}

pub(super) fn apply(text: &str) -> String {
    colons(&figures(text))
}

/// "At 4.30" → "at 4:30".
fn colons(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for found in DOTTED.captures_iter(text) {
        let whole = found.get(0).expect("match");
        out.push_str(&text[last..whole.start()]);
        last = whole.start();

        // Not a piece of "$4.30", "2.10.5" or "1,4.30".
        let joined = AFTER_A_TIME.is_match(&out);
        let alone = text[..whole.start()].chars().next_back().is_none_or(|c| c.is_whitespace() || c == '(' || joined);
        let after = &text[whole.end()..];
        let mut next = after.chars();
        let longer = match next.next() {
            Some('.' | ',' | ':') => next.next().is_some_and(|c| c.is_ascii_digit()),
            Some(c) => c.is_ascii_digit(),
            None => false,
        };
        if !alone || longer {
            continue;
        }
        let hour: u32 = found["hour"].parse().unwrap_or_default();
        let half = found.name("half").map_or("", |m| m.as_str());
        if half.is_empty() {
            let before = words_before(text, whole.start()).next().unwrap_or_default();
            let cues: &[&str] = if hour > 12 { &BEFORE_LATE_HOUR } else { &BEFORE };
            let soon = ["tomorrow", "today", "tonight"].iter().any(|d| after.trim_start().to_lowercase().starts_with(d));
            let cued = cues.contains(&before.as_str()) || joined || soon;
            // A range's second half starts with its "-", which is_quantity would take for "4-inch".
            let counted = !after.starts_with(['-', '\u{2013}']) && is_quantity(after);
            if !cued || counted || follows_a_measure(text, whole.start()) {
                continue;
            }
        }
        out.push_str(&format!("{}:{}{half}", &found["hour"], &found["minute"]));
        last = whole.end();
    }
    out.push_str(&text[last..]);
    out
}

/// "At four thirty" → "at 4:30".
fn figures(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for found in SPOKEN.captures_iter(text) {
        let whole = found.get(0).expect("match");
        let hour = value(&found["hour"]);
        let minute = found.name("minute").map(|m| value(m.as_str()));
        let half = found.name("half").or_else(|| found.name("only")).map(|m| m.as_str());

        let before = words_before(text, whole.start()).next().unwrap_or_default();
        let cues: &[&str] = if hour > 12 { &BEFORE_LATE_HOUR } else { &BEFORE };
        // So that "from two thirty to three thirty" gets both.
        out.push_str(&text[last..whole.start()]);
        last = whole.start();
        let cued = cues.contains(&before.as_str()) || AFTER_A_TIME.is_match(&out);
        let is_time = match (minute, half) {
            // "which one am I" is not a time; "four pm" and "at nine am" are.
            (None, Some(half)) => hour <= 12 && (!half.eq_ignore_ascii_case("am") || cued),
            (Some(_), Some(_)) => true,
            (Some(_), None) => cued && !is_quantity(&text[whole.end()..]) && !follows_a_measure(text, whole.start()),
            (None, None) => false,
        };
        if !is_time {
            continue;
        }
        match minute {
            Some(minute) => out.push_str(&format!("{hour}:{minute:02}")),
            None => out.push_str(&hour.to_string()),
        }
        if let Some(half) = half {
            out.push(' ');
            out.push_str(half);
        }
        last = whole.end();
    }
    out.push_str(&text[last..]);
    out
}

#[cfg(test)]
mod tests {
    use super::apply;

    #[track_caller]
    fn becomes(spoken: &str, written: &str) {
        assert_eq!(apply(spoken), written);
    }

    #[track_caller]
    fn stays(spoken: &str) {
        assert_eq!(apply(spoken), spoken);
    }

    #[test]
    fn a_spoken_time_is_written_in_figures() {
        becomes("I'm at four thirty tomorrow.", "I'm at 4:30 tomorrow.");
        becomes("Come by nine oh five", "Come by 9:05");
        becomes("Feeder three tripped at two ten, earth fault", "Feeder three tripped at 2:10, earth fault");
        becomes("from two thirty to three forty five", "from 2:30 to 3:45");
        becomes("closed again at fourteen twenty-five.", "closed again at 14:25.");
        becomes("Call me at four pm", "Call me at 4 pm");
        becomes("four thirty p.m. works", "4:30 p.m. works");
        becomes("It is ten o'clock", "It is 10 o'clock");
        becomes("At Eleven Fifteen", "At 11:15");
    }

    #[test]
    fn a_time_written_with_a_dot_gets_a_colon() {
        becomes("I am at 4.30 tomorrow.", "I am at 4:30 tomorrow.");
        becomes("tripped at 2.10 and closed again at 14.25.", "tripped at 2:10 and closed again at 14:25.");
        becomes("Come by 9.05.", "Come by 9:05.");
        becomes("I will come 4.30 tomorrow.", "I will come 4:30 tomorrow.");
        becomes("Call me 4.30 p.m.", "Call me 4:30 p.m.");
        becomes("open from 9.00 to 17.30", "open from 9:00 to 17:30");
        becomes("from 4.30-5.30", "from 4:30-5:30");
        becomes("from four thirty to 5.15", "from 4:30 to 5:15");
    }

    #[test]
    fn a_decimal_is_not_a_time() {
        stays("pi is 3.14");
        stays("it is 4.30 metres long");
        stays("it costs $4.30");
        stays("priced at 4.30");
        stays("the voltage at 1.05 is fine");
        stays("at 1.05 per unit");
        stays("at 11.00 kV");
        stays("at 2.25 million");
        stays("we are at version 2.10");
        stays("at 2.10.5");
        stays("at 0.50");
        stays("at 4.75");
        stays("since 19.50");
    }

    #[test]
    fn other_numbers_are_left_as_said() {
        stays("I need four twenty-litre cans");
        stays("We had one twenty minute break");
        stays("the line runs at one thirty two kV");
        stays("load is at two fifty amps");
        stays("they sold them at two fifty");
        stays("priced at two fifty");
        stays("since nineteen fifty");
        stays("after two thirty minute calls");
        stays("at nine eight four");
        stays("look at one of them");
        stays("which one am I looking for");
        stays("four thirty people came");
        stays("at four, thirty people left");
        stays("at twenty five percent");
        stays("");
    }
}
