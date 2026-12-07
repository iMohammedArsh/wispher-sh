//! Notes and meeting notes: what was asked for at the start, the AI summary
//! (in parts for a long recording) and the project it suggests.

use serde::{Deserialize, Serialize};

use crate::error::AppResult;
use crate::llm::{self, Polisher, SummaryOf, Task};
use crate::store;

/// kv key: the options of the last note, reused by the tray and the shortcut.
pub const OPTIONS_KEY: &str = "note_options";

/// What the user chose when starting a note.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct NoteOptions {
    pub project_id: Option<i64>,
    /// A meeting gets a summary with decisions, action items and open questions.
    pub meeting: bool,
    /// Also record what the computer plays (the other people on a call).
    pub system_audio: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// Empty when the model gave none.
    pub title: String,
    pub body: String,
    /// An existing project's name, a new name, or empty.
    pub project: String,
}

/// Title and key points for a transcript. A transcript longer than the model can
/// read at once is summarised in parts, and the parts are then merged.
///
/// `projects` is `Some` when a project should be suggested.
pub async fn summarize(
    polisher: &dyn Polisher,
    transcript: &str,
    meeting: bool,
    projects: Option<&[String]>,
    vocabulary: &[String],
) -> AppResult<Summary> {
    let limit = polisher.context_words().max(200);
    let mut text = transcript.to_string();
    let mut of = SummaryOf::Recording;
    // Each round shrinks the text a lot; the bound only guards against a model that doesn't.
    for _ in 0..3 {
        if store::word_count(&text) as usize <= limit {
            break;
        }
        let mut parts = Vec::new();
        for section in sections(&text, limit) {
            parts.push(run(polisher, section, SummaryOf::Section, meeting, None, vocabulary).await?);
        }
        text = parts.join("\n\n");
        of = SummaryOf::Sections;
    }
    let reply = run(polisher, text, of, meeting, projects, vocabulary).await?;
    Ok(parse(&reply, projects))
}

async fn run(
    polisher: &dyn Polisher,
    transcript: String,
    of: SummaryOf,
    meeting: bool,
    projects: Option<&[String]>,
    vocabulary: &[String],
) -> AppResult<String> {
    let request = llm::Request {
        task: Task::Summarize { transcript, of, meeting, projects: projects.map(<[String]>::to_vec) },
        style_prompt: String::new(),
        vocabulary: vocabulary.to_vec(),
    };
    polisher.run(request).await
}

/// Split into pieces of at most `limit` words, at paragraph breaks where possible.
fn sections(text: &str, limit: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut words = 0;
    for paragraph in text.split("\n\n") {
        let all: Vec<&str> = paragraph.split_whitespace().collect();
        for piece in all.chunks(limit) {
            if words + piece.len() > limit && !current.is_empty() {
                out.push(std::mem::take(&mut current));
                words = 0;
            }
            if !current.is_empty() {
                current.push_str("\n\n");
            }
            current.push_str(&piece.join(" "));
            words += piece.len();
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// Take the "Project:" line out of the reply, then split off the title.
fn parse(reply: &str, projects: Option<&[String]>) -> Summary {
    let mut suggested = String::new();
    let body: Vec<&str> = reply
        .lines()
        .filter(|line| {
            let plain = line.trim().trim_start_matches(['-', '*', '#', ' ']);
            match plain.get(..8) {
                Some(head) if head.eq_ignore_ascii_case("project:") => {
                    suggested = plain[8..].trim().trim_matches(['"', '*', '.', ' ']).to_string();
                    false
                }
                _ => true,
            }
        })
        .collect();
    let (title, body) = llm::prompts::split_summary(&body.join("\n"));
    let project = match projects {
        Some(known) if !suggested.is_empty() && !suggested.eq_ignore_ascii_case("none") && suggested.chars().count() <= 40 => {
            known.iter().find(|name| name.to_lowercase() == suggested.to_lowercase()).cloned().unwrap_or(suggested)
        }
        _ => String::new(),
    };
    Summary { title, body, project }
}

/// A short title from the start of the transcript, for notes without an AI summary.
pub fn fallback_title(transcript: &str) -> String {
    let words: Vec<&str> = transcript.split_whitespace().collect();
    let title = words.iter().take(7).copied().collect::<Vec<_>>().join(" ");
    let title = title.trim_end_matches(|c: char| c.is_ascii_punctuation());
    if words.len() > 7 { format!("{title}…") } else { title.to_string() }
}

/// What stands in the transcript for a stretch that couldn't be transcribed, so
/// nothing goes missing without saying so.
pub fn is_lost_marker(text: &str) -> bool {
    text.starts_with("[Couldn't transcribe ") && text.ends_with(']')
}

pub fn lost_marker(at_ms: u64, length_ms: u64) -> String {
    let clock = |ms: u64| format!("{}:{:02}", ms / 60_000, ms / 1000 % 60);
    format!("[Couldn't transcribe {} of audio at {}]", clock(length_ms), clock(at_ms))
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::future::BoxFuture;
    use parking_lot::Mutex;

    /// Answers every request with the same shape and remembers what it was asked.
    struct Fake {
        limit: usize,
        asked: Mutex<Vec<(SummaryOf, usize)>>,
        last_reply: String,
    }

    impl Polisher for Fake {
        fn enabled(&self) -> bool {
            true
        }
        fn context_words(&self) -> usize {
            self.limit
        }
        fn run(&self, request: llm::Request) -> BoxFuture<'static, AppResult<String>> {
            let Task::Summarize { transcript, of, .. } = request.task else { panic!("not a summary") };
            self.asked.lock().push((of, store::word_count(&transcript) as usize));
            let reply = if of == SummaryOf::Section { "- a point from one part".into() } else { self.last_reply.clone() };
            Box::pin(async move { Ok(reply) })
        }
    }

    fn fake(limit: usize, reply: &str) -> Fake {
        Fake { limit, asked: Mutex::new(Vec::new()), last_reply: reply.into() }
    }

    #[tokio::test]
    async fn a_long_recording_is_summarised_in_parts() {
        let polisher = fake(300, "Weekly sync\n\n- All of it\nProject: launch");
        let transcript = vec!["word ".repeat(200); 5].join("\n\n");
        let projects = vec!["Launch".to_string()];
        let summary = summarize(&polisher, &transcript, true, Some(&projects), &[]).await.unwrap();
        let asked = polisher.asked.lock();
        assert_eq!(asked.len(), 6, "five parts and one merge: {asked:?}");
        assert!(asked[..5].iter().all(|(of, words)| *of == SummaryOf::Section && *words <= 300));
        assert_eq!(asked[5].0, SummaryOf::Sections);
        assert_eq!(summary, Summary { title: "Weekly sync".into(), body: "- All of it".into(), project: "Launch".into() });
    }

    #[test]
    fn the_project_line_is_read_and_removed() {
        let known = vec!["Launch".to_string()];
        let new = parse("Title\n\n- Point\n**Project:** Hiring**", Some(&known));
        assert_eq!((new.body.as_str(), new.project.as_str()), ("- Point", "Hiring"));
        assert_eq!(parse("Title\n\n- Point\nProject: none", Some(&known)).project, "");
        // Not asked for: whatever the model says is ignored.
        assert_eq!(parse("Title\n\n- Point\nProject: Launch", None).project, "");
    }

    #[test]
    fn a_reply_that_starts_with_a_heading_has_no_title() {
        let summary = parse("Overview\nWe met.\nDecisions\n- Ship", None);
        assert_eq!(summary.title, "");
        assert!(summary.body.starts_with("Overview"));
    }

    #[test]
    fn a_lost_stretch_says_where_and_how_long() {
        assert_eq!(lost_marker(750_000, 30_000), "[Couldn't transcribe 0:30 of audio at 12:30]");
    }
}
