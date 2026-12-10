//! What you use most: the words, styles and apps behind the dictations, for this week and
//! for all time. Pure counting over rows the store hands in; nothing here touches the
//! database, a log or the network, and the counts leave the phone nowhere.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// One dictation, reduced to what counting needs. `day` is the local date `YYYY-MM-DD`
/// and `hour` the local hour 0–23.
#[derive(Debug, Clone)]
pub struct Row {
    pub day: String,
    pub hour: u8,
    pub text: String,
    pub style: String,
    pub app: String,
    pub words: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Counted {
    pub name: String,
    pub count: i64,
}

/// Everything counted over one stretch of time.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Period {
    pub words: i64,
    pub dictations: i64,
    pub active_days: i64,
    /// Words you said most, longest-used first. Little words ("the", "and") are left out.
    pub top_words: Vec<Counted>,
    /// Styles by number of dictations. The name is the style id; empty is "no style".
    pub top_styles: Vec<Counted>,
    pub top_apps: Vec<Counted>,
    /// Local hour (0–23) with the most dictations, if there are any.
    pub busiest_hour: Option<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Insights {
    /// The last seven days, today included.
    pub week: Period,
    /// The seven days before that, for "up 12% on last week".
    pub previous_week_words: i64,
    /// One entry per day of the last seven, oldest first (local date, words written).
    pub week_days: Vec<(String, i64)>,
    pub all_time: Period,
}

/// How many entries each ranking keeps.
const TOP: usize = 10;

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
    "okay", "going", "really", "thing", "things", "know", "think", "want", "need", "make", "time", "good", "well",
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

fn ranked(counts: HashMap<String, i64>, min: i64) -> Vec<Counted> {
    let mut list: Vec<Counted> =
        counts.into_iter().filter(|(_, n)| *n >= min).map(|(name, count)| Counted { name, count }).collect();
    // Most used first; ties alphabetical so the list doesn't shuffle between refreshes.
    list.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    list.truncate(TOP);
    list
}

fn period(rows: &[&Row]) -> Period {
    let mut words: HashMap<String, i64> = HashMap::new();
    let mut styles: HashMap<String, i64> = HashMap::new();
    let mut apps: HashMap<String, i64> = HashMap::new();
    let mut hours = [0i64; 24];
    let mut days: Vec<&str> = Vec::new();
    let mut total_words = 0;
    for row in rows {
        total_words += row.words;
        for word in words_of(&row.text) {
            *words.entry(word).or_default() += 1;
        }
        *styles.entry(row.style.clone()).or_default() += 1;
        if !row.app.is_empty() {
            *apps.entry(row.app.clone()).or_default() += 1;
        }
        hours[usize::from(row.hour.min(23))] += 1;
        if !days.contains(&row.day.as_str()) {
            days.push(&row.day);
        }
    }
    let busiest_hour = hours
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(&a.0)))
        .filter(|(_, n)| **n > 0)
        .map(|(h, _)| h as u8);
    Period {
        words: total_words,
        dictations: rows.len() as i64,
        active_days: days.len() as i64,
        top_words: ranked(words, MIN_WORD_COUNT),
        top_styles: ranked(styles, 1),
        top_apps: ranked(apps, 1),
        busiest_hour,
    }
}

/// `week_dates` are the last seven local dates, oldest first (the store computes them
/// with SQLite's own clock so the phone's time zone applies); `previous_dates` the seven before.
pub fn compute(rows: &[Row], week_dates: &[String], previous_dates: &[String]) -> Insights {
    let this_week: Vec<&Row> = rows.iter().filter(|r| week_dates.contains(&r.day)).collect();
    let previous_week_words: i64 = rows.iter().filter(|r| previous_dates.contains(&r.day)).map(|r| r.words).sum();
    let week_days = week_dates
        .iter()
        .map(|d| (d.clone(), rows.iter().filter(|r| &r.day == d).map(|r| r.words).sum()))
        .collect();
    let everything: Vec<&Row> = rows.iter().collect();
    Insights { week: period(&this_week), previous_week_words, week_days, all_time: period(&everything) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(day: &str, hour: u8, text: &str, style: &str, app: &str) -> Row {
        Row {
            day: day.into(),
            hour,
            text: text.into(),
            style: style.into(),
            app: app.into(),
            words: text.split_whitespace().count() as i64,
        }
    }

    fn dates(days: &[&str]) -> Vec<String> {
        days.iter().map(|d| d.to_string()).collect()
    }

    #[test]
    fn counts_the_words_you_say_most_without_the_little_ones() {
        let rows = vec![
            row("2026-12-09", 9, "The meeting is moved. Meeting notes are with Anna.", "", "Mail"),
            row("2026-12-09", 9, "Send the meeting notes to Anna", "casual", "Mail"),
            row("2026-12-09", 21, "Anna called, 12 times", "casual", ""),
        ];
        let all = compute(&rows, &dates(&["2026-12-09"]), &[]);
        let top: Vec<_> = all.week.top_words.iter().map(|w| (w.name.as_str(), w.count)).collect();
        assert_eq!(top, vec![("anna", 3), ("meeting", 3), ("notes", 2)], "little words, numbers and one-offs are left out");
    }

    #[test]
    fn counts_styles_apps_days_and_the_busiest_hour() {
        let rows = vec![
            row("2026-12-08", 9, "one two three", "casual", "Mail"),
            row("2026-12-09", 9, "four five six", "casual", "Mail"),
            row("2026-12-09", 21, "seven eight nine ten", "formal", "Notes"),
        ];
        let out = compute(&rows, &dates(&["2026-12-08", "2026-12-09"]), &[]);
        assert_eq!(out.week.words, 10);
        assert_eq!(out.week.dictations, 3);
        assert_eq!(out.week.active_days, 2);
        assert_eq!(out.week.top_styles[0], Counted { name: "casual".into(), count: 2 });
        assert_eq!(out.week.top_apps[0], Counted { name: "Mail".into(), count: 2 });
        assert_eq!(out.week.busiest_hour, Some(9));
        assert_eq!(out.week_days, vec![("2026-12-08".to_string(), 3), ("2026-12-09".to_string(), 7)]);
    }

    #[test]
    fn this_week_and_all_time_are_separate_and_last_week_is_a_total() {
        let rows = vec![
            row("2026-12-01", 8, "old old old words here", "", ""),
            row("2026-12-09", 8, "fresh fresh words", "", ""),
        ];
        let out = compute(&rows, &dates(&["2026-12-09"]), &dates(&["2026-12-01"]));
        assert_eq!(out.week.words, 3);
        assert_eq!(out.previous_week_words, 5);
        assert_eq!(out.all_time.words, 8);
        assert_eq!(out.week.top_words[0].name, "fresh");
        assert_eq!(out.all_time.top_words[0].name, "old");
    }

    #[test]
    fn nothing_dictated_is_empty_not_an_error() {
        let out = compute(&[], &dates(&["2026-12-09"]), &[]);
        assert_eq!(out.week.words, 0);
        assert!(out.week.top_words.is_empty());
        assert_eq!(out.week.busiest_hour, None);
        assert_eq!(out.week_days, vec![("2026-12-09".to_string(), 0)]);
    }

    #[test]
    fn other_scripts_count_by_their_own_letters_and_apostrophes_do_not_split() {
        let rows = vec![row("2026-12-09", 8, "നാളെ ഓഫീസിൽ പോകും. നാളെ കാണാം. don’t forget, DON'T forget", "", "")];
        let out = compute(&rows, &dates(&["2026-12-09"]), &[]);
        let names: Vec<_> = out.week.top_words.iter().map(|w| w.name.as_str()).collect();
        assert!(names.contains(&"നാളെ"), "{names:?}");
        assert!(names.contains(&"forget"), "{names:?}");
        assert!(!names.contains(&"don't"), "little contractions are dropped");
    }
}
