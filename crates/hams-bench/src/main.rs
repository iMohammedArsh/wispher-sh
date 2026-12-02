//! hams-bench: measure speech-to-text accuracy and speed, and compare models.
//!
//!   hams-bench run     --corpus DIR --engine whisper:small [options]
//!   hams-bench report  RESULTS.json
//!   hams-bench compare A.json B.json [--fail-on-regression] [--tolerance POINTS]
//!   hams-bench corpus  DIR            (check a corpus without running a model)
//!
//! See `hams-bench help`, and crates/hams-bench/README.md.

mod conditions;
mod corpus;
mod engine;
mod metrics;
mod report;
mod run;
mod stats;
mod wav;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const HELP: &str = "\
hams-bench: measure speech-to-text accuracy and speed, and compare models.

USAGE
  hams-bench run --corpus DIR --engine SPEC [options]
  hams-bench report RESULTS.json
  hams-bench compare A.json B.json [--fail-on-regression] [--tolerance POINTS]
  hams-bench corpus DIR [--lang CODE]

run OPTIONS
  --corpus DIR        folder with manifest.jsonl, or name.wav + name.txt pairs
  --engine SPEC       whisper:<model id> | https://<server> | cmd:<command with {wav} {lang} {id}> | oracle | silence
  --lang CODE         language of clips that don't say (default en)
  --detect            ignore clip languages; let the engine detect (with --languages ml,en to restrict)
  --languages LIST    comma-separated allowed languages for --detect
  --pipeline dsp|raw  dsp (default): Hams' audio clean-up first, like a real dictation; raw: the model alone
  --pieces SPEC       transcribe in pieces cut at pauses, replayed as a live recording:
                      default, or first_s,min_s,pause_ms[,max_s] (30,30,60000 is the plain 30 s chunks)
  --conditions SPEC   clean (default), -30dB, fan, office, -30dB+fan, quiet-matrix; comma-separated
  --tag key:value     only clips with this tag (repeatable)
  --only-lang CODE    only clips in this language
  --limit N           at most N clips
  --out FILE          results JSON (default bench-results/<engine>-<pipeline>-<time>.json)
  --csv FILE          also write the summary tables as CSV
  --verbose           print every clip that went wrong

compare: matches clips by id and condition; prints B − A with a 95% bootstrap interval.
  --fail-on-regression  exit 1 if B is clearly worse than A overall (interval above 0)
  --tolerance POINTS    ... and worse by more than this many WER points (default 0)
";

struct Args {
    flags: HashMap<String, Vec<String>>,
    positional: Vec<String>,
}

impl Args {
    fn parse(raw: &[String], boolean: &[&str]) -> Result<Args, String> {
        let (mut flags, mut positional) = (HashMap::new(), Vec::new());
        let mut it = raw.iter();
        while let Some(arg) = it.next() {
            if let Some(name) = arg.strip_prefix("--") {
                let value = if boolean.contains(&name) { "true".to_string() } else { it.next().cloned().ok_or(format!("--{name} needs a value"))? };
                flags.entry(name.to_string()).or_insert_with(Vec::new).push(value);
            } else {
                positional.push(arg.clone());
            }
        }
        Ok(Args { flags, positional })
    }
    fn get(&self, name: &str) -> Option<&str> {
        self.flags.get(name).and_then(|v| v.last()).map(String::as_str)
    }
    fn all(&self, name: &str) -> Vec<String> {
        self.flags.get(name).cloned().unwrap_or_default()
    }
    fn has(&self, name: &str) -> bool {
        self.flags.contains_key(name)
    }
}

fn load_run(path: &str) -> Result<run::Run, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("{path}: not a hams-bench results file ({e})"))
}

fn piece_rules(spec: &str) -> Result<hams_core::audio::dsp::PieceRules, String> {
    let default = hams_core::audio::dsp::PieceRules::default();
    if spec == "default" {
        return Ok(default);
    }
    let bad = || format!("--pieces {spec}: expected default or first_s,min_s,pause_ms[,max_s]");
    let numbers: Vec<f32> = spec.split(',').map(|n| n.trim().parse().map_err(|_| bad())).collect::<Result<_, _>>()?;
    match numbers[..] {
        [first_min_s, min_s, pause_ms] => Ok(hams_core::audio::dsp::PieceRules { first_min_s, min_s, pause_ms: pause_ms as u32, ..default }),
        [first_min_s, min_s, pause_ms, max_s] => Ok(hams_core::audio::dsp::PieceRules { first_min_s, min_s, pause_ms: pause_ms as u32, max_s: max_s as u32 }),
        _ => Err(bad()),
    }
}

fn command_run(args: &Args) -> Result<ExitCode, String> {
    let dir = args.get("corpus").ok_or("--corpus is required")?;
    let spec = args.get("engine").ok_or("--engine is required (e.g. whisper:small)")?;
    let lang = args.get("lang").unwrap_or("en");
    let pipeline = run::Pipeline::parse(args.get("pipeline").unwrap_or("dsp"))?;
    let conditions = conditions::parse(args.get("conditions").unwrap_or("clean"))?;
    let limit = args.get("limit").map(|n| n.parse::<usize>().map_err(|_| "--limit must be a number".to_string())).transpose()?;

    let clips = corpus::filter(corpus::load(Path::new(dir), lang)?, &args.all("tag"), args.get("only-lang"), limit);
    if clips.is_empty() {
        return Err("no clips left after --tag / --only-lang / --limit".into());
    }
    let engine = engine::parse(spec)?;
    let options = run::Options {
        pipeline,
        conditions,
        detect: args.has("detect"),
        languages: args.get("languages").map(|l| l.split(',').map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect()).unwrap_or_default(),
        verbose: args.has("verbose"),
        pieces: args.get("pieces").map(piece_rules).transpose()?,
    };
    eprintln!("{} clips × {} condition(s) with {} ({} pipeline)", clips.len(), options.conditions.len(), engine.label(), pipeline.name());
    let result = run::run(&*engine, &clips, dir, &options)?;

    let out = args.get("out").map(PathBuf::from).unwrap_or_else(|| {
        let slug: String = engine.label().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).take(40).collect();
        PathBuf::from(format!("bench-results/{slug}-{}-{}.json", pipeline.name(), result.meta.unix_time))
    });
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(&out, serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?).map_err(|e| format!("{}: {e}", out.display()))?;
    report::print_summary(&result);
    if let Some(path) = args.get("csv") {
        std::fs::write(path, report::csv(&result)).map_err(|e| format!("{path}: {e}"))?;
        println!("CSV:     {path}");
    }
    println!("Results: {}", out.display());
    Ok(ExitCode::SUCCESS)
}

fn command_report(args: &Args) -> Result<ExitCode, String> {
    let path = args.positional.first().ok_or("usage: hams-bench report RESULTS.json")?;
    let result = load_run(path)?;
    report::print_summary(&result);
    if let Some(csv) = args.get("csv") {
        std::fs::write(csv, report::csv(&result)).map_err(|e| format!("{csv}: {e}"))?;
    }
    Ok(ExitCode::SUCCESS)
}

fn command_compare(args: &Args) -> Result<ExitCode, String> {
    let [a, b] = args.positional.as_slice() else { return Err("usage: hams-bench compare A.json B.json".into()) };
    let (a, b) = (load_run(a)?, load_run(b)?);
    let comparison = report::compare(&a, &b);
    if comparison.overall.clips == 0 {
        return Err("the two runs have no clip in common (matched by id and condition)".into());
    }
    report::print_comparison(&a, &b, &comparison);
    let tolerance = args.get("tolerance").map(|t| t.parse::<f64>().map_err(|_| "--tolerance must be a number".to_string())).transpose()?.unwrap_or(0.0);
    if args.has("fail-on-regression") && report::regressed(&comparison, tolerance) {
        println!("\nREGRESSION: B is worse than A by {:+.1} points (more than {tolerance}).", comparison.overall.points);
        return Ok(ExitCode::from(1));
    }
    Ok(ExitCode::SUCCESS)
}

fn command_corpus(args: &Args) -> Result<ExitCode, String> {
    let dir = args.positional.first().ok_or("usage: hams-bench corpus DIR")?;
    let clips = corpus::load(Path::new(dir), args.get("lang").unwrap_or("en"))?;
    let (mut seconds, mut words, mut problems) = (0.0, 0usize, 0usize);
    let mut by_lang: std::collections::BTreeMap<&str, usize> = Default::default();
    for clip in &clips {
        *by_lang.entry(clip.lang.as_str()).or_default() += 1;
        words += metrics::words(&clip.text).len();
        match wav::read(&clip.audio) {
            Ok((samples, rate)) => seconds += samples.len() as f64 / rate.max(1) as f64,
            Err(e) => {
                problems += 1;
                println!("problem: {e}");
            }
        }
        if metrics::words(&clip.text).is_empty() {
            problems += 1;
            println!("problem: {} has an empty reference", clip.id);
        }
    }
    println!("{} clips, {:.1} minutes of audio, {} reference words", clips.len(), seconds / 60.0, words);
    for (lang, n) in by_lang {
        println!("  {lang}: {n} clips");
    }
    if words < 1_000 {
        println!("note: under 1,000 reference words, differences of a few WER points are noise (see the intervals in a run).");
    }
    Ok(if problems == 0 { ExitCode::SUCCESS } else { ExitCode::from(1) })
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let Some((command, rest)) = raw.split_first() else {
        print!("{HELP}");
        return ExitCode::SUCCESS;
    };
    let result = Args::parse(rest, &["detect", "verbose", "fail-on-regression"]).and_then(|args| match command.as_str() {
        "run" => command_run(&args),
        "report" => command_report(&args),
        "compare" => command_compare(&args),
        "corpus" => command_corpus(&args),
        "help" | "--help" | "-h" => {
            print!("{HELP}");
            Ok(ExitCode::SUCCESS)
        }
        other => Err(format!("unknown command \"{other}\"; try `hams-bench help`")),
    });
    result.unwrap_or_else(|error| {
        eprintln!("error: {error}");
        ExitCode::from(2)
    })
}
