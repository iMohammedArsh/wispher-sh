//! Notes and meeting notes: what was asked for at the start, the AI summary
//! (in parts for a long recording) and the project it suggests.

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::llm::{self, Polisher, SummaryOf, Task};
use crate::store;

/// kv key: the options of the last note, reused by the tray and the shortcut.
pub const OPTIONS_KEY: &str = "note_options";

/// What the user chose when starting a note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct NoteOptions {
    pub project_id: Option<i64>,
    /// A meeting gets a summary with decisions, action items and open questions.
    pub meeting: bool,
    /// Also record what the computer plays (the other people on a call).
    pub system_audio: bool,
    /// Label who said what in a meeting, where the voice models are on this device.
    pub voices: bool,
}

impl Default for NoteOptions {
    fn default() -> Self {
        Self { project_id: None, meeting: false, system_audio: false, voices: true }
    }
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
    let chars = polisher.context_chars();
    let mut text = transcript.to_string();
    let mut of = SummaryOf::Recording;
    // Each round shrinks the text a lot; the bound only guards against a model that doesn't.
    for _ in 0..3 {
        if store::word_count(&text) as usize <= limit && text.chars().count() <= chars {
            break;
        }
        let mut parts = Vec::new();
        for section in sections(&text, limit, chars) {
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

/// Split into pieces of at most `limit` words and about `max_chars` characters, at
/// paragraph breaks where possible.
fn sections(text: &str, limit: usize, max_chars: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    let (mut words, mut chars) = (0, 0);
    for paragraph in text.split("\n\n") {
        let all: Vec<&str> = paragraph.split_whitespace().collect();
        let mut rest = all.as_slice();
        while !rest.is_empty() {
            // As many words as fit a section of their own; a single over-long word still goes.
            let (mut take, mut size) = (0, 0);
            while take < rest.len().min(limit) {
                let next = size + rest[take].chars().count() + usize::from(take > 0);
                if take > 0 && next > max_chars {
                    break;
                }
                (take, size) = (take + 1, next);
            }
            let piece = &rest[..take];
            rest = &rest[take..];
            if !current.is_empty() && (words + take > limit || chars + 2 + size > max_chars) {
                out.push(std::mem::take(&mut current));
                (words, chars) = (0, 0);
            }
            if !current.is_empty() {
                current.push_str("\n\n");
                chars += 2;
            }
            current.push_str(&piece.join(" "));
            words += take;
            chars += size;
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// Small models write a heading as a bullet ("- Action items:"), which the screens would read
/// as one more point, and "- None." under a section with nothing in it.
fn tidy(line: &str) -> Option<&str> {
    let plain = line.trim().trim_start_matches(['-', '•', '*', '#', ' ']).trim_end_matches(['*', ' ']);
    let bare = plain.trim_end_matches([':', '.']);
    if bare.eq_ignore_ascii_case("none") {
        return None;
    }
    let heading = ["overview", "key points", "decisions", "action items", "open questions"].iter().any(|h| bare.eq_ignore_ascii_case(h));
    Some(if heading { plain.trim_end_matches(':') } else { line })
}

/// "- Owner: Sara, task: send it, by: Friday" as the screens read a to-do: "- Sara: send it, by
/// Friday". They only know a speaker who starts the line.
fn owner_first(line: &str) -> String {
    let Some(rest) = line.trim().strip_prefix("- Owner: ") else { return line.to_string() };
    match rest.split_once(", ") {
        Some((owner, task)) => format!("- {owner}: {}", task.strip_prefix("task: ").unwrap_or(task).replace(", by: ", ", by ")),
        None => format!("- {rest}"),
    }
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
    // A small model can get stuck saying one point over and over. The same point may still
    // stand under two headings.
    let mut said = std::collections::HashSet::new();
    let body: Vec<String> = body
        .into_iter()
        .filter_map(tidy)
        .filter(|line| {
            let line = line.trim();
            if !line.starts_with("- ") {
                said.clear();
                return true;
            }
            said.insert(line.to_lowercase())
        })
        .map(owner_first)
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

/// A paragraph of one person's talk is at most about this long before another starts.
const TURN_CHARS: usize = 600;

/// A meeting's pieces as one text with who said each, and the labels used. Pieces in a
/// row by one voice share a paragraph, "Voice 1: …"; a piece with no voice (a stretch
/// that couldn't be transcribed) stands alone. `voice` counts from 0.
pub fn labelled(pieces: &[(Option<usize>, &str)]) -> (String, Vec<String>) {
    let name = |voice: usize| format!("Voice {}", voice + 1);
    let mut paragraphs: Vec<(Option<usize>, String)> = Vec::new();
    for &(voice, text) in pieces {
        match paragraphs.last_mut() {
            Some((last, paragraph))
                if voice.is_some() && *last == voice && !(paragraph.chars().count() >= TURN_CHARS && paragraph.ends_with(['.', '?', '!'])) =>
            {
                paragraph.push(' ');
                paragraph.push_str(text);
            }
            _ => paragraphs.push((voice, text.to_string())),
        }
    }
    let mut used: Vec<usize> = paragraphs.iter().filter_map(|(v, _)| *v).collect();
    used.sort_unstable();
    used.dedup();
    let text: Vec<String> = paragraphs
        .into_iter()
        .map(|(voice, paragraph)| match voice {
            Some(voice) => format!("{}: {paragraph}", name(voice)),
            None => paragraph,
        })
        .collect();
    (text.join("\n\n"), used.into_iter().map(name).collect())
}

/// The label a paragraph starts with, if it is one of the meeting's, and what was said.
fn split_label<'a>(paragraph: &'a str, speakers: &[String]) -> Option<(&'a str, &'a str)> {
    speakers.iter().find_map(|s| {
        let said = paragraph.strip_prefix(s.as_str())?.strip_prefix(": ")?;
        Some((&paragraph[..s.len()], said))
    })
}

/// Only what was said.
pub fn without_labels(transcript: &str, speakers: &[String]) -> String {
    if speakers.is_empty() {
        return transcript.to_string();
    }
    transcript.split("\n\n").map(|p| split_label(p, speakers).map_or(p, |(_, said)| said)).collect::<Vec<_>>().join("\n\n")
}

/// Words said (the labels aren't words anyone spoke).
pub fn words(transcript: &str, speakers: &[String]) -> i64 {
    store::word_count(&without_labels(transcript, speakers))
}

/// A note with one voice renamed.
pub struct Renamed {
    pub transcript: String,
    pub summary: String,
    pub speakers: Vec<String>,
}

const NAME_CHARS: usize = 40;

pub fn rename_speaker(note: &store::Note, from: &str, to: &str) -> AppResult<Renamed> {
    let to = to.trim();
    if to.is_empty() || to.chars().count() > NAME_CHARS || to.contains(':') || to.chars().any(char::is_control) {
        return Err(AppError::Other(format!("A name needs 1 to {NAME_CHARS} characters, and no colon.")));
    }
    if !note.speakers.iter().any(|s| s == from) {
        return Err(AppError::Other("That voice isn't in this meeting.".into()));
    }
    let transcript = note
        .transcript
        .split("\n\n")
        .map(|p| match split_label(p, &note.speakers) {
            Some((label, said)) if label == from => format!("{to}: {said}"),
            _ => p.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    let mut speakers: Vec<String> = Vec::new();
    for speaker in note.speakers.iter().map(|s| if s == from { to } else { s.as_str() }) {
        if !speakers.iter().any(|s| s == speaker) {
            speakers.push(speaker.to_string());
        }
    }
    Ok(Renamed { transcript, summary: replace_name(&note.summary, from, to), speakers })
}

/// `from` replaced where it stands as a name of its own: "Voice 1" is not in "Voice 10".
fn replace_name(text: &str, from: &str, to: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for (at, found) in text.match_indices(from) {
        let before = text[..at].chars().next_back();
        let after = text[at + found.len()..].chars().next();
        if before.is_none_or(|c| !c.is_alphanumeric()) && after.is_none_or(|c| !c.is_alphanumeric()) {
            out.push_str(&text[done..at]);
            out.push_str(to);
            done = at + found.len();
        }
    }
    out.push_str(&text[done..]);
    out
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

    #[test]
    fn a_to_do_starts_with_who_will_do_it() {
        let reply = "Sync\n\nAction items\n- Owner: Sara, task: send it, by: Friday\n- Owner: Ravi, fix it, by Thursday\n- Ravi: test it";
        assert_eq!(parse(reply, None).body, "Action items\n- Sara: send it, by Friday\n- Ravi: fix it, by Thursday\n- Ravi: test it");
    }

    #[test]
    fn a_point_repeated_under_one_heading_is_kept_once() {
        let reply = "Sync\n\nKey points\n- Ship Monday\n- Ship Monday\n- ship monday\nDecisions\n- Ship Monday";
        assert_eq!(parse(reply, None).body, "Key points\n- Ship Monday\nDecisions\n- Ship Monday");
    }

    #[test]
    fn headings_written_as_bullets_are_headings_again() {
        let reply = "Weekly sync\n\n- Overview:\n- We met.\n**Action items:**\n- Ravi: fix it\n- Open questions:\n- None.";
        let summary = parse(reply, None);
        assert_eq!(summary.title, "Weekly sync");
        assert_eq!(summary.body, "Overview\n- We met.\nAction items\n- Ravi: fix it\nOpen questions");
    }

    #[test]
    fn a_section_stays_under_the_character_limit_however_long_the_words() {
        // 40 words of 20 characters: 20 words fit by count, but only 9 by size.
        let word = "a".repeat(20);
        let text = [word.as_str(); 40].join(" ");
        let parts = sections(&text, 20, 200);
        assert!(parts.iter().all(|p| p.chars().count() <= 200), "{:?}", parts.iter().map(|p| p.len()).collect::<Vec<_>>());
        assert_eq!(parts.iter().map(|p| p.split_whitespace().count()).sum::<usize>(), 40);
        assert_eq!(sections(&text, 20, usize::MAX).len(), 2);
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

    fn meeting(transcript: &str, summary: &str, speakers: &[&str]) -> store::Note {
        store::Note {
            id: 1,
            created_at: 0,
            duration_ms: 0,
            title: String::new(),
            transcript: transcript.into(),
            summary: summary.into(),
            words: 0,
            project_id: None,
            kind: "meeting".into(),
            suggested_project: String::new(),
            audio_sources: "mic".into(),
            speakers: speakers.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn a_meeting_reads_as_who_said_what() {
        let (text, speakers) = labelled(&[(Some(0), "Can we ship?"), (Some(0), "On Friday."), (Some(1), "Not yet."), (None, "[lost]"), (Some(0), "Monday.")]);
        assert_eq!(text, "Voice 1: Can we ship? On Friday.\n\nVoice 2: Not yet.\n\n[lost]\n\nVoice 1: Monday.");
        assert_eq!(speakers, ["Voice 1", "Voice 2"]);
        assert_eq!(words(&text, &speakers), 9);
        assert_eq!(without_labels("Note: keep this", &speakers), "Note: keep this");
    }

    #[test]
    fn naming_a_voice_changes_its_lines_and_the_summary() {
        let note = meeting(
            "Voice 1: ship it\n\nVoice 2: no\n\nVoice 1: fine",
            "- Voice 1: send the build\n- Voice 10 and Voice 1's notes",
            &["Voice 1", "Voice 2"],
        );
        let named = rename_speaker(&note, "Voice 1", " Ravi ").unwrap();
        assert_eq!(named.transcript, "Ravi: ship it\n\nVoice 2: no\n\nRavi: fine");
        assert_eq!(named.summary, "- Ravi: send the build\n- Voice 10 and Ravi's notes");
        assert_eq!(named.speakers, ["Ravi", "Voice 2"]);
        // One person taken for two: naming the second as the first joins them.
        let joined = rename_speaker(&note, "Voice 2", "Voice 1").unwrap();
        assert_eq!(joined.speakers, ["Voice 1"]);
        assert!(rename_speaker(&note, "Voice 1", "a: b").is_err());
        assert!(rename_speaker(&note, "Voice 1", "  ").is_err());
        assert!(rename_speaker(&note, "Voice 3", "Sam").is_err());
    }

    #[test]
    fn a_lost_stretch_says_where_and_how_long() {
        assert_eq!(lost_marker(750_000, 30_000), "[Couldn't transcribe 0:30 of audio at 12:30]");
    }
}
