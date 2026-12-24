//! The weekly wrap: what you said most, in which languages and styles, over the week that just
//! ended, shown until the next one closes. Pure counting over rows the store hands in; nothing
//! here touches the database, a log or the network, and the counts leave the device nowhere.

use std::collections::HashMap;
use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::settings::Settings;
use crate::stt::script;

/// One dictation, reduced to what counting needs. `day` is the local date `YYYY-MM-DD`.
#[derive(Debug, Clone)]
pub struct Row {
    pub day: String,
    pub text: String,
    pub style: String,
    pub words: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Counted {
    pub name: String,
    pub count: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LanguageUse {
    /// The language code. More than one when they share their letters (English and Malay),
    /// so the text can't tell them apart.
    pub codes: Vec<String>,
    /// Dictations in it.
    pub times: i64,
    /// The words said most in it, most first. Little words ("the", "and") are left out.
    pub words: Vec<String>,
}

/// The week that just ended, Saturday to Friday.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Wrap {
    /// First and last local date covered.
    pub from: String,
    pub to: String,
    pub words: i64,
    pub dictations: i64,
    /// Styles by times used, most first. The name is the style id; "mine" is My style,
    /// counting the keyboard's Mine button too.
    pub styles: Vec<Counted>,
    pub languages: Vec<LanguageUse>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Insights {
    /// Words written in the last seven days, today included.
    pub week_words: i64,
    /// One entry per day of those seven, oldest first (local date, words written).
    pub week_days: Vec<(String, i64)>,
    pub wrap: Wrap,
}

/// How many words are named for each language.
const TOP: usize = 6;

/// A word has to be said this often to be listed (one-offs are noise).
const MIN_WORD_COUNT: i64 = 2;

/// Small English words that would top every list. Other languages are not filtered, so
/// their little words can show; they are still the words you say most.
const LITTLE_WORDS: &[&str] = &[
    "the", "and", "for", "are", "but", "not", "you", "all", "any", "can", "had", "her", "was", "one", "our", "out",
    "has", "have", "him", "his", "how", "its", "may", "new", "now", "see", "she", "two", "who", "did", "get", "got",
    "that", "this", "with", "from", "they", "will", "would", "there", "their", "what", "about", "which", "when",
    "your", "were", "been", "than", "then", "them", "these", "those", "some", "just", "into", "also", "very", "like",
    "because", "could", "should", "here", "where", "while", "other", "more", "most", "only", "over", "such", "does",
    "don't", "didn't", "it's", "i'm", "i've", "i'll", "i'd", "isn't", "can't", "won't", "that's", "there's", "yeah",
    "okay", "before", "after", "going", "really", "thing", "things", "know", "think", "want", "need", "make", "time", "good", "well",
];

/// Words in a dictation, lowercased and without punctuation, little words and numbers dropped.
fn words_of(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’'))
        .map(|w| w.trim_matches(|c| c == '\'' || c == '’').replace('’', "'").to_lowercase())
        .filter(|w| {
            let chars = w.chars().count();
            let long_enough = if w.is_ascii() { chars >= 3 } else { chars >= 2 };
            long_enough && !w.chars().all(|c| c.is_ascii_digit()) && !LITTLE_WORDS.contains(&w.as_str())
        })
}

fn ranked(counts: HashMap<String, i64>) -> Vec<Counted> {
    let mut list: Vec<Counted> = counts.into_iter().map(|(name, count)| Counted { name, count }).collect();
    // Most used first; ties alphabetical so the list doesn't shuffle between refreshes.
    list.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    list
}

/// The languages this person says they speak, main one first; empty means any.
pub fn spoken(settings: &Settings) -> Vec<String> {
    let fixed = settings.language.trim();
    if !fixed.is_empty() && fixed != "auto" {
        return vec![fixed.to_string()];
    }
    settings.languages.iter().map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && l != "auto").collect()
}

/// Where the wrap's seven days sit in the last fourteen (oldest first, today last).
/// `weekday` is 0 for Sunday, as SQLite counts. A week closes on Friday night, so a new
/// wrap arrives on Saturday and stays until the next one.
pub fn wrap_window(weekday: usize) -> Range<usize> {
    let since_saturday = (weekday + 1) % 7;
    6 - since_saturday..13 - since_saturday
}

fn languages(rows: &[&Row], spoken: &[String]) -> Vec<LanguageUse> {
    let mut by: HashMap<Vec<String>, (i64, HashMap<String, i64>)> = HashMap::new();
    for row in rows {
        let codes = script::languages_of(&row.text, spoken);
        if codes.is_empty() {
            continue;
        }
        let (times, words) = by.entry(codes).or_default();
        *times += 1;
        for word in words_of(&row.text) {
            *words.entry(word).or_default() += 1;
        }
    }
    let mut list: Vec<LanguageUse> = by
        .into_iter()
        .map(|(codes, (times, words))| {
            let words = ranked(words).into_iter().filter(|w| w.count >= MIN_WORD_COUNT).take(TOP).map(|w| w.name).collect();
            LanguageUse { codes, times, words }
        })
        .collect();
    list.sort_by(|a, b| b.times.cmp(&a.times).then_with(|| a.codes.cmp(&b.codes)));
    list
}

/// `dates` are the last fourteen local dates, oldest first (the store takes them from
/// SQLite's own clock so the device's time zone applies). `uses` are (date, style id) for
/// styles used outside a dictation.
pub fn compute(rows: &[Row], uses: &[(String, String)], spoken: &[String], dates: &[String], weekday: usize) -> Insights {
    let words_on = |day: &String| rows.iter().filter(|r| &r.day == day).map(|r| r.words).sum::<i64>();
    let week_days: Vec<(String, i64)> = dates.iter().skip(7).map(|d| (d.clone(), words_on(d))).collect();
    let covered = dates.get(wrap_window(weekday)).unwrap_or_default();
    let in_wrap: Vec<&Row> = rows.iter().filter(|r| covered.contains(&r.day)).collect();
    let mut styles: HashMap<String, i64> = HashMap::new();
    for style in in_wrap.iter().map(|r| &r.style).chain(uses.iter().filter(|(d, _)| covered.contains(d)).map(|(_, s)| s)) {
        // An empty id is the default style written by an older version.
        let id = if style.is_empty() { "default" } else { style };
        *styles.entry(id.to_string()).or_default() += 1;
    }
    let wrap = Wrap {
        from: covered.first().cloned().unwrap_or_default(),
        to: covered.last().cloned().unwrap_or_default(),
        words: in_wrap.iter().map(|r| r.words).sum(),
        dictations: in_wrap.len() as i64,
        styles: ranked(styles),
        languages: languages(&in_wrap, spoken),
    };
    Insights { week_words: week_days.iter().map(|(_, w)| w).sum(), week_days, wrap }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUNDAY: usize = 0;
    const THURSDAY: usize = 4;
    const SATURDAY: usize = 6;

    fn row(day: &str, text: &str, style: &str) -> Row {
        Row { day: day.into(), text: text.into(), style: style.into(), words: text.split_whitespace().count() as i64 }
    }

    /// Sunday 13 December to Saturday 26 December 2026: today is the Saturday.
    fn fortnight() -> Vec<String> {
        (13..=26).map(|d| format!("2026-12-{d}")).collect()
    }

    fn codes(list: &[&str]) -> Vec<String> {
        list.iter().map(|c| c.to_string()).collect()
    }

    #[test]
    fn the_wrap_covers_saturday_to_friday_and_lasts_the_week() {
        assert_eq!(wrap_window(SATURDAY), 6..13);
        assert_eq!(wrap_window(SUNDAY), 5..12, "the same seven days, a day further back");
        assert_eq!(wrap_window(5), 0..7, "still the same ones on the Friday");
        let out = compute(&[], &[], &[], &fortnight(), SATURDAY);
        assert_eq!((out.wrap.from.as_str(), out.wrap.to.as_str()), ("2026-12-19", "2026-12-25"));
    }

    #[test]
    fn words_are_listed_under_the_language_they_were_said_in() {
        let rows = vec![
            row("2026-12-21", "The meeting is moved. Meeting notes are with Anna.", ""),
            row("2026-12-22", "Send the meeting notes to Anna, 12 times", "casual"),
            row("2026-12-22", "നാളെ ഓഫീസിൽ പോകും. നാളെ കാണാം.", ""),
        ];
        let out = compute(&rows, &[], &codes(&["en", "ml"]), &fortnight(), SATURDAY);
        let got: Vec<_> = out.wrap.languages.iter().map(|l| (l.codes.join("+"), l.times, l.words.clone())).collect();
        assert_eq!(got[0], ("en".to_string(), 2, codes(&["meeting", "anna", "notes"])), "little words, numbers and one-offs are left out");
        assert_eq!(got[1], ("ml".to_string(), 1, codes(&["നാളെ"])));
    }

    #[test]
    fn languages_that_share_letters_are_reported_together() {
        let rows = vec![row("2026-12-21", "saya akan datang esok", "")];
        let out = compute(&rows, &[], &codes(&["en", "ms"]), &fortnight(), SATURDAY);
        assert_eq!(out.wrap.languages[0].codes, codes(&["en", "ms"]));
    }

    #[test]
    fn styles_count_dictations_and_the_mine_button_alike() {
        let rows = vec![
            row("2026-12-21", "one two three", "mine"),
            row("2026-12-21", "four five six", "email"),
            row("2026-12-21", "seven eight", ""),
        ];
        let uses = vec![("2026-12-22".to_string(), "mine".to_string()), ("2026-12-26".to_string(), "mine".to_string())];
        let out = compute(&rows, &uses, &[], &fortnight(), SATURDAY);
        assert_eq!(out.wrap.styles[0], Counted { name: "mine".into(), count: 2 }, "today's use belongs to the next wrap");
        assert!(out.wrap.styles.contains(&Counted { name: "default".into(), count: 1 }));
        assert_eq!(out.wrap.dictations, 3);
        assert_eq!(out.wrap.words, 8);
    }

    #[test]
    fn this_week_so_far_is_counted_apart_from_the_wrap() {
        let rows = vec![row("2026-12-16", "old words here", ""), row("2026-12-24", "fresh words", "")];
        // Thursday 24: the last fourteen days end two days before the Saturday.
        let dates: Vec<String> = (11..=24).map(|d| format!("2026-12-{d}")).collect();
        let out = compute(&rows, &[], &[], &dates, THURSDAY);
        assert_eq!((out.wrap.from.as_str(), out.wrap.words), ("2026-12-12", 3));
        assert_eq!(out.week_words, 2);
        assert_eq!(out.week_days.len(), 7);
    }

    #[test]
    fn nothing_dictated_is_empty_not_an_error() {
        let out = compute(&[], &[], &[], &fortnight(), SATURDAY);
        assert_eq!(out.week_words, 0);
        assert!(out.wrap.languages.is_empty() && out.wrap.styles.is_empty());
    }
}
