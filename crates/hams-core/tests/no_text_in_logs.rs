//! What people say must never reach a log: not the apps', not the speech server's.
//! This reads the source and refuses a log line that is given dictated text. Log a
//! length instead: `{} chars`, `text.chars().count()`.

use std::path::{Path, PathBuf};

/// What the code calls dictated or typed text.
const TEXT: &[&str] = &["raw", "text", "cleaned", "written", "transcript", "final_text", "selection", "spoken", "partial", "heard", "words", "kept", "reply", "polished"];

const LOGS: &[&str] = &["tracing::trace!", "tracing::debug!", "tracing::info!", "tracing::warn!", "tracing::error!", "log::trace!", "log::debug!", "log::info!", "log::warn!", "log::error!", "eprintln!"];

/// The macro call starting at `source`, up to its closing bracket.
fn call(source: &str) -> &str {
    let (mut depth, mut quoted, mut escaped) = (0, false, false);
    for (at, c) in source.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => {
                depth -= 1;
                if depth == 0 {
                    return &source[..=at];
                }
            }
            _ => {}
        }
    }
    source
}

fn gives_text(call: &str) -> bool {
    TEXT.iter().any(|name| {
        // `{name}`, `{name:?}`, or the variable itself as an argument.
        let interpolated = call.contains(&format!("{{{name}}}")) || call.contains(&format!("{{{name}:"));
        let argument = [", ", ", &", "= ", "= %", "= ?", ", %", ", ?"].iter().any(|before| {
            [")", ",", ".clone()", ".trim()"].iter().any(|after| call.contains(&format!("{before}{name}{after}")))
        });
        interpolated || argument
    })
}

fn sources(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("a source folder").flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, into);
        } else if path.extension().is_some_and(|e| e == "rs") {
            into.push(path);
        }
    }
}

#[test]
fn the_check_itself_works() {
    for bad in [r#"tracing::info!("dropped {raw:?}")"#, r#"tracing::warn!("x {}", text)"#, r#"log::info!(heard = %transcript, "x")"#, r#"tracing::debug!("dropped {words:?}")"#] {
        assert!(gives_text(call(bad)), "{bad}");
    }
    for fine in [r#"tracing::info!("dropped {} chars", raw.chars().count())"#, r#"tracing::warn!("The text wasn't saved: {error}")"#] {
        assert!(!gives_text(call(fine)), "{fine}");
    }
}

#[test]
fn no_log_line_is_given_what_someone_said() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for dir in ["crates/hams-core/src", "crates/hams-server/src", "crates/hams-mobile/src", "src-tauri/src"] {
        sources(&root.join(dir), &mut files);
    }
    assert!(files.len() > 40, "found the sources");
    let mut bad = Vec::new();
    for file in files {
        let source = std::fs::read_to_string(&file).expect("readable source");
        for log in LOGS {
            for (at, _) in source.match_indices(log) {
                if gives_text(call(&source[at..])) {
                    bad.push(format!("{}:{}", file.display(), source[..at].lines().count()));
                }
            }
        }
    }
    assert!(bad.is_empty(), "dictated text must not be logged:\n{}", bad.join("\n"));
}
