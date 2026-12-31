//! The AI step: rewriting an old dictation, and reusing what was polished during a recording.

use crate::error::{AppError, AppResult};
use crate::llm::styles::{self, Style};
use crate::llm::{self, Polisher};
use crate::settings::Settings;
use crate::store::{self};
use crate::text;
use super::*;

/// A History item rewritten in another style.
#[derive(Debug, Clone, PartialEq)]
pub struct Restyled {
    pub text: String,
    /// False when the AI is off (or the style skips it), so only local rules ran.
    pub polished: bool,
}

/// Rewrite an old dictation in `style`, starting from what Whisper heard so
/// earlier styling doesn't compound. Same pipeline as a live dictation, minus
/// snippets and smart skip: the user asked for this one explicitly.
pub async fn restyle(
    source: &str,
    style: Style,
    settings: &Settings,
    dictionary: &[store::DictionaryEntry],
    polisher: &dyn Polisher,
) -> AppResult<Restyled> {
    let options = text::Options { voice_commands: settings.voice_commands, remove_fillers: settings.remove_fillers };
    let cleaned = text::clean(source, &options);
    if cleaned.is_empty() {
        return Err(AppError::Other("there's no text to rewrite".into()));
    }
    let resolved = styles::configure(style, &settings.style_overrides);
    let polished = polisher.enabled() && resolved.polish;
    let text = if polished {
        let reply = polisher
            .run(llm::Request {
                task: style.task(cleaned.clone()),
                style_prompt: resolved.prompt,
                vocabulary: text::vocabulary(dictionary),
            })
            .await?;
        llm::prompts::vet_polish(&cleaned, &reply).map_err(|why| AppError::Polish(why.into()))?;
        llm::facts::check(&cleaned, &reply, style.is_report())
            .map_err(|slip| AppError::Polish(format!("{slip}, so the rewrite wasn't used")))?;
        match style {
            Style::Mine => crate::mystyle::without_added_nicknames(&cleaned, &reply),
            _ => reply,
        }
    } else {
        cleaned
    };
    Ok(Restyled { text: style.finish(&text::apply_replacements(&text, dictionary)), polished })
}

/// How a spoken correction of the sentence before tends to start.
pub(crate) const CORRECTIONS: &[&str] = &["no", "not", "sorry", "actually", "i mean", "or", "rather", "wait", "scratch", "correction", "instead", "make that"];

/// Words that turn what came before into a list, which only a polish of the whole text can do.
pub(crate) const LIST_CUES: &[&str] = &["secondly", "number two", "point two", "next point"];

/// What the AI still has to do when the finished sentences were polished while the person
/// talked: (the polished start, the words after it). `None` means polish the whole text again,
/// because what came later may change what came before.
pub(crate) fn reusable<'a>(refined: &Refined, cleaned: &'a str, options: &text::Options) -> Option<(String, &'a str)> {
    if refined.source.is_empty() {
        return None;
    }
    let start = text::clean(&refined.source, options);
    // A cut in the middle of a sentence was polished as if it ended there.
    if !start.ends_with(['.', '?', '!', '…', '。', '？', '！', '؟']) {
        return None;
    }
    let rest = cleaned.strip_prefix(start.as_str())?.trim();
    let listed = refined.polished.lines().any(|line| {
        let line = line.trim_start();
        line.starts_with("- ") || line.starts_with("• ") || line.starts_with("1.")
    });
    let lower = rest.to_lowercase();
    let corrects = CORRECTIONS
        .iter()
        .any(|cue| lower.strip_prefix(cue).is_some_and(|after| !after.starts_with(char::is_alphanumeric)));
    if listed || corrects || LIST_CUES.iter().any(|cue| lower.contains(cue)) {
        return None;
    }
    Some((refined.polished.clone(), rest))
}

/// The dictation polished by sending only what was said after the last background polish.
/// `Ok(None)`: it can't be done that way, or the joined text didn't pass the checks.
pub(crate) async fn polish_rest(
    polisher: &dyn Polisher,
    reuse: (String, &str),
    cleaned: &str,
    request: llm::Request,
    style: Style,
    min_words: i64,
) -> AppResult<Option<String>> {
    let (start, rest) = reuse;
    let end = if rest.is_empty() || store::word_count(rest) < min_words {
        rest.to_string()
    } else {
        let reply = polisher.run(llm::Request { task: style.task(rest.to_string()), ..request }).await?;
        if llm::prompts::vet_polish(rest, &reply).is_err() {
            return Ok(None);
        }
        reply.trim().to_string()
    };
    let joined = format!("{start} {end}").trim().to_string();
    let fine = llm::prompts::vet_polish(cleaned, &joined).is_ok() && llm::facts::check(cleaned, &joined, style.is_report()).is_ok();
    Ok(fine.then_some(joined))
}
