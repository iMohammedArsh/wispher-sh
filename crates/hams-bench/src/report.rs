//! Tables, CSV and the comparison between two runs.

use crate::run::{ClipResult, Run};
use crate::stats;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default)]
pub struct Agg {
    pub clips: usize,
    pub words: u64,
    pub sub: u64,
    pub del: u64,
    pub ins: u64,
    pub chars: u64,
    pub char_errors: u64,
    pub no_speech: usize,
    pub errors: usize,
    pub ms: u64,
    pub audio_ms: u64,
}

impl Agg {
    pub fn of<'a>(clips: impl IntoIterator<Item = &'a ClipResult>) -> Agg {
        let mut a = Agg::default();
        for c in clips {
            a.clips += 1;
            a.words += c.words.ref_len as u64;
            a.sub += c.words.sub as u64;
            a.del += c.words.del as u64;
            a.ins += c.words.ins as u64;
            a.chars += c.chars.ref_len as u64;
            a.char_errors += c.chars.errors() as u64;
            a.no_speech += c.no_speech as usize;
            a.errors += c.error.is_some() as usize;
            a.ms += c.ms;
            a.audio_ms += c.audio_ms;
        }
        a
    }
    /// Corpus-level WER: all errors over all reference words (not a mean of per-clip
    /// rates, which lets one short clip outweigh a long one).
    pub fn wer(&self) -> f64 {
        ratio(self.sub + self.del + self.ins, self.words)
    }
    pub fn cer(&self) -> f64 {
        ratio(self.char_errors, self.chars)
    }
    /// Seconds of processing per second of audio. Below 1 is faster than real time.
    pub fn rtf(&self) -> f64 {
        ratio(self.ms, self.audio_ms)
    }
}

fn ratio(n: u64, d: u64) -> f64 {
    if d == 0 { 0.0 } else { n as f64 / d as f64 }
}

pub struct Row {
    pub dimension: String,
    pub value: String,
    pub agg: Agg,
    pub wer_ci: (f64, f64),
}

/// The breakdowns worth reading: overall, then by language, condition and each
/// `key:value` tag. A dimension with only one value isn't repeated.
pub fn rows(run: &Run) -> Vec<Row> {
    let mut dimensions: Vec<(String, BTreeMap<String, Vec<&ClipResult>>)> = vec![("all".into(), BTreeMap::from([("all".to_string(), run.clips.iter().collect())]))];
    let mut add = |name: &str, key: &dyn Fn(&ClipResult) -> Vec<String>| {
        let mut groups: BTreeMap<String, Vec<&ClipResult>> = BTreeMap::new();
        for clip in &run.clips {
            for value in key(clip) {
                groups.entry(value).or_default().push(clip);
            }
        }
        if groups.len() > 1 {
            dimensions.push((name.to_string(), groups));
        }
    };
    add("lang", &|c| vec![c.lang.clone()]);
    add("condition", &|c| vec![c.condition.clone()]);
    let keys: std::collections::BTreeSet<String> = run.clips.iter().flat_map(|c| &c.tags).map(|t| t.split_once(':').map_or("tag", |(k, _)| k).to_string()).collect();
    for key in keys {
        let name = key.clone();
        add(&name, &|c: &ClipResult| {
            c.tags.iter().filter_map(|t| match t.split_once(':') {
                Some((k, v)) if k == key => Some(v.to_string()),
                None if key == "tag" => Some(t.clone()),
                _ => None,
            }).collect()
        });
    }
    let mut out = Vec::new();
    for (dimension, groups) in dimensions {
        for (value, clips) in groups {
            let ci = stats::ratio_interval(&stats::cluster(clips.iter().map(|c| (c.id.as_str(), c.words.errors() as f64, c.words.ref_len as f64))));
            out.push(Row { dimension: dimension.clone(), value, agg: Agg::of(clips.iter().copied()), wer_ci: ci });
        }
    }
    out
}

fn pct(x: f64) -> String {
    format!("{:.1}%", x * 100.0)
}

pub fn print_summary(run: &Run) {
    let m = &run.meta;
    println!("\nengine {}   pipeline {}   language {}   corpus {}   @ {}", m.engine, m.pipeline, m.language_mode, m.corpus, m.git_rev);
    println!("{:<10} {:<22} {:>5} {:>6} {:>7} {:>15} {:>7} {:>5} {:>5} {:>5} {:>6} {:>5}", "by", "", "clips", "words", "WER", "95% interval", "CER", "sub", "del", "ins", "silent", "RTF");
    let mut last = String::new();
    for r in rows(run) {
        if r.dimension != last && !last.is_empty() {
            println!();
        }
        let label = if r.dimension == last { String::new() } else { r.dimension.clone() };
        last = r.dimension.clone();
        let a = &r.agg;
        let flags = [(a.errors > 0).then(|| format!("{} errors", a.errors))].into_iter().flatten().collect::<Vec<_>>().join(", ");
        println!(
            "{:<10} {:<22} {:>5} {:>6} {:>7} {:>15} {:>7} {:>5} {:>5} {:>5} {:>6} {:>5.2} {}",
            label,
            trunc(&r.value, 22),
            a.clips,
            a.words,
            pct(a.wer()),
            format!("[{}–{}]", pct(r.wer_ci.0), pct(r.wer_ci.1)),
            pct(a.cer()),
            a.sub,
            a.del,
            a.ins,
            a.no_speech,
            a.rtf(),
            flags
        );
    }
    println!("\nWER = (substitutions + deletions + insertions) / reference words over the whole corpus. RTF = processing time / audio time.");
    let waits = waits(&run.clips);
    if let Some((median, worst)) = waits {
        let pieces: u32 = run.clips.iter().map(|c| c.pieces).sum();
        let work: u64 = run.clips.iter().map(|c| c.work_ms).sum();
        println!("Wait after release: median {median} ms, 90th percentile {worst} ms. {pieces} pieces, {:.1} s of processing.", work as f64 / 1000.0);
    }
}

/// Median and 90th percentile of what the user waits for after letting go.
fn waits(clips: &[ClipResult]) -> Option<(u64, u64)> {
    let mut ms: Vec<u64> = clips.iter().map(|c| c.ms).collect();
    ms.sort_unstable();
    (!ms.is_empty()).then(|| (ms[ms.len() / 2], ms[(ms.len() * 9 / 10).min(ms.len() - 1)]))
}

fn trunc(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { format!("{}…", s.chars().take(n - 1).collect::<String>()) }
}

pub fn csv(run: &Run) -> String {
    let mut out = String::from("engine,pipeline,dimension,value,clips,words,wer,wer_lo,wer_hi,cer,sub,del,ins,no_speech,errors,rtf\n");
    for r in rows(run) {
        let a = &r.agg;
        out.push_str(&format!(
            "{},{},{},{},{},{},{:.4},{:.4},{:.4},{:.4},{},{},{},{},{},{:.3}\n",
            quote(&run.meta.engine), run.meta.pipeline, r.dimension, quote(&r.value), a.clips, a.words, a.wer(), r.wer_ci.0, r.wer_ci.1, a.cer(), a.sub, a.del, a.ins, a.no_speech, a.errors, a.rtf()
        ));
    }
    out
}

fn quote(s: &str) -> String {
    if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
}

/// WER difference B − A on the clips both runs have, with a paired bootstrap interval.
pub struct Delta {
    pub a: f64,
    pub b: f64,
    pub points: f64,
    pub interval: (f64, f64),
    pub better: usize,
    pub worse: usize,
    pub clips: usize,
}

impl Delta {
    /// "better", "worse" or "no clear difference": clear only when the interval excludes 0.
    pub fn verdict(&self) -> &'static str {
        if self.interval.1 < 0.0 { "better" } else if self.interval.0 > 0.0 { "worse" } else { "no clear difference" }
    }
}

fn delta(pairs: &[(&ClipResult, &ClipResult)]) -> Delta {
    let a = Agg::of(pairs.iter().map(|p| p.0));
    let b = Agg::of(pairs.iter().map(|p| p.1));
    let groups = stats::cluster(pairs.iter().map(|(x, y)| (x.id.as_str(), y.words.errors() as f64 - x.words.errors() as f64, x.words.ref_len as f64)));
    let (lo, hi) = stats::ratio_interval(&groups);
    Delta {
        a: a.wer(),
        b: b.wer(),
        points: (b.wer() - a.wer()) * 100.0,
        interval: (lo * 100.0, hi * 100.0),
        better: pairs.iter().filter(|(x, y)| y.words.errors() < x.words.errors()).count(),
        worse: pairs.iter().filter(|(x, y)| y.words.errors() > x.words.errors()).count(),
        clips: pairs.len(),
    }
}

pub struct Comparison {
    pub overall: Delta,
    pub groups: Vec<(String, String, Delta)>,
    pub unmatched: usize,
}

pub fn compare(a: &Run, b: &Run) -> Comparison {
    let key = |c: &ClipResult| format!("{}|{}", c.id, c.condition);
    let in_b: BTreeMap<String, &ClipResult> = b.clips.iter().map(|c| (key(c), c)).collect();
    let pairs: Vec<(&ClipResult, &ClipResult)> = a.clips.iter().filter_map(|x| in_b.get(&key(x)).map(|y| (x, *y))).collect();
    let unmatched = a.clips.len() + b.clips.len() - 2 * pairs.len();
    let mut groups = Vec::new();
    for (dimension, of) in [("lang", (|c: &ClipResult| c.lang.clone()) as fn(&ClipResult) -> String), ("condition", |c| c.condition.clone())] {
        let mut by: BTreeMap<String, Vec<(&ClipResult, &ClipResult)>> = BTreeMap::new();
        for p in &pairs {
            by.entry(of(p.0)).or_default().push(*p);
        }
        if by.len() > 1 {
            for (value, group) in by {
                groups.push((dimension.to_string(), value, delta(&group)));
            }
        }
    }
    Comparison { overall: delta(&pairs), groups, unmatched }
}

pub fn print_comparison(a: &Run, b: &Run, c: &Comparison) {
    println!("\nA  {}  ({}, {}, @ {})\nB  {}  ({}, {}, @ {})", a.meta.engine, a.meta.pipeline, a.meta.language_mode, a.meta.git_rev, b.meta.engine, b.meta.pipeline, b.meta.language_mode, b.meta.git_rev);
    if a.meta.pipeline != b.meta.pipeline || a.meta.language_mode != b.meta.language_mode {
        println!("note: the two runs used different pipeline or language settings");
    }
    if c.unmatched > 0 {
        println!("note: {} results had no match in the other run and were skipped", c.unmatched);
    }
    println!("\n{:<10} {:<22} {:>5} {:>7} {:>7} {:>9} {:>17}  {:>9}  verdict", "by", "", "clips", "A WER", "B WER", "B − A", "95% interval", "B wins/A");
    let line = |dimension: &str, value: &str, d: &Delta| {
        println!(
            "{:<10} {:<22} {:>5} {:>7} {:>7} {:>+8.1}pt {:>17}  {:>4}/{:<4}  {}",
            dimension, trunc(value, 22), d.clips, pct(d.a), pct(d.b), d.points, format!("[{:+.1}, {:+.1}]", d.interval.0, d.interval.1), d.better, d.worse, d.verdict()
        );
    };
    line("all", "all", &c.overall);
    for (dimension, value, d) in &c.groups {
        line(dimension, value, d);
    }
    println!("\nNegative B − A means B has fewer errors. \"wins/A\" counts clips where B or A made fewer errors. A difference is only called when its interval excludes 0.");
}

/// True when B is clearly worse than A by more than `tolerance` points overall.
pub fn regressed(c: &Comparison, tolerance: f64) -> bool {
    c.overall.points > tolerance && c.overall.interval.0 > 0.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::{score, Ops};
    use crate::run::Meta;

    fn clip(id: &str, condition: &str, lang: &str, reference: &str, hypothesis: &str) -> ClipResult {
        let (words, chars) = score(reference, hypothesis);
        ClipResult { work_ms: 0, pieces: 1, id: id.into(), lang: lang.into(), tags: vec!["accent:in".into()], condition: condition.into(), reference: reference.into(), hypothesis: hypothesis.into(), words, chars, ms: 500, audio_ms: 2_000, no_speech: false, error: None }
    }

    fn run(engine: &str, clips: Vec<ClipResult>) -> Run {
        Run { meta: Meta { engine: engine.into(), pipeline: "dsp".into(), language_mode: "clip".into(), conditions: vec![], corpus: "t".into(), git_rev: "x".into(), unix_time: 0, version: "0".into() }, clips }
    }

    #[test]
    fn wer_is_over_the_whole_corpus_not_a_mean_of_clips() {
        // One long clip with 1 error in 99 words and one 1-word clip that is wrong:
        // corpus WER is 2/100, the mean of the clip rates would be 50.5%.
        let long = "w ".repeat(98) + "x";
        let a = run("a", vec![clip("l", "clean", "en", &long, &long.replace("x", "y")), clip("s", "clean", "en", "hi", "yo")]);
        let all = &rows(&a)[0];
        assert_eq!(all.agg.words, 100);
        assert!((all.agg.wer() - 0.02).abs() < 1e-9);
    }

    #[test]
    fn breakdowns_by_language_condition_and_tag() {
        let mut second = clip("2", "-30dB", "ml", "a b", "a c");
        second.tags = vec!["accent:regional".into()];
        let a = run("a", vec![clip("1", "clean", "en", "a b", "a b"), second]);
        let table = rows(&a);
        let find = |d: &str, v: &str| table.iter().find(|r| r.dimension == d && r.value == v).unwrap_or_else(|| panic!("no {d} {v}"));
        assert_eq!(find("lang", "ml").agg.wer(), 0.5);
        assert_eq!(find("condition", "clean").agg.wer(), 0.0);
        assert_eq!(find("accent", "in").agg.clips, 1);
        assert_eq!(find("accent", "regional").agg.wer(), 0.5);
    }

    #[test]
    fn a_single_valued_dimension_is_not_repeated() {
        let a = run("a", vec![clip("1", "clean", "en", "a", "a"), clip("2", "clean", "en", "b", "b")]);
        assert!(rows(&a).iter().all(|r| r.dimension != "lang" && r.dimension != "condition"));
    }

    #[test]
    fn csv_has_a_header_and_one_row_per_table_row() {
        let a = run("whisper:small", vec![clip("1", "clean", "en", "a b", "a b")]);
        let text = csv(&a);
        assert!(text.starts_with("engine,pipeline,dimension"));
        assert_eq!(text.lines().count(), 1 + rows(&a).len());
        assert_eq!(quote("a,b"), "\"a,b\"");
    }

    fn many(engine: &str, wrong_every: usize) -> Run {
        run(engine, (0..60).map(|i| clip(&format!("c{i}"), "clean", "en", "one two three four five", if i % wrong_every == 0 { "one two tree four five" } else { "one two three four five" })).collect())
    }

    #[test]
    fn a_clear_improvement_is_called_better_and_does_not_fail_the_gate() {
        let (a, b) = (many("a", 2), many("b", 20));
        let c = compare(&a, &b);
        assert!(c.overall.points < 0.0);
        assert_eq!(c.overall.verdict(), "better");
        assert!(!regressed(&c, 0.0));
        assert!(c.overall.better > c.overall.worse);
    }

    #[test]
    fn a_clear_regression_fails_the_gate_unless_within_tolerance() {
        let (a, b) = (many("a", 20), many("b", 2));
        let c = compare(&a, &b);
        assert_eq!(c.overall.verdict(), "worse");
        assert!(regressed(&c, 0.0));
        assert!(!regressed(&c, 50.0));
    }

    #[test]
    fn identical_runs_show_no_difference() {
        let c = compare(&many("a", 3), &many("b", 3));
        assert_eq!(c.overall.points, 0.0);
        assert_eq!(c.overall.verdict(), "no clear difference");
        assert!(!regressed(&c, 0.0));
    }

    #[test]
    fn a_tiny_corpus_cannot_claim_a_difference() {
        let a = run("a", (0..3).map(|i| clip(&format!("c{i}"), "clean", "en", "one two three four five", "one two three four five")).collect());
        let b = run("b", vec![clip("c0", "clean", "en", "one two three four five", "one two three four six"), clip("c1", "clean", "en", "one two three four five", "one two three four five"), clip("c2", "clean", "en", "one two three four five", "one two three four five")]);
        assert_eq!(compare(&a, &b).overall.verdict(), "no clear difference");
    }

    #[test]
    fn results_without_a_match_are_counted_and_skipped() {
        let a = run("a", vec![clip("1", "clean", "en", "a", "a"), clip("2", "clean", "en", "a", "a")]);
        let b = run("b", vec![clip("1", "clean", "en", "a", "a"), clip("9", "clean", "en", "a", "a")]);
        let c = compare(&a, &b);
        assert_eq!((c.overall.clips, c.unmatched), (1, 2));
    }

    #[test]
    fn ops_default_is_empty() {
        assert_eq!(Ops::default().errors(), 0);
    }
}
