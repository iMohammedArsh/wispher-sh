//! What an engine heard, word by word, and the session shape for engines that listen while
//! the person talks.

use std::sync::Arc;

use super::{SttRequest, Transcriber};
use crate::error::AppResult;

#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    /// As it stands in the transcript, punctuation included.
    pub text: String,
    /// The engine's own probability for its least certain part of the word, 0 to 1.
    /// `None` is "it didn't say", which is never to be read as "sure".
    pub confidence: Option<f32>,
    /// When it was said, from the start of the audio, where the engine knows.
    pub start_ms: Option<u32>,
    pub end_ms: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Transcript {
    pub text: String,
    /// One for each space-separated word of `text`, in order.
    pub words: Vec<Word>,
}

impl Transcript {
    /// Text from an engine that says nothing about its words.
    pub fn unknown(text: String) -> Self {
        Self::aligned(text, &[])
    }

    /// `text` after clean-up, with what was `heard` about each word that is still in it.
    /// Clean-up only removes words, so they are matched in order.
    pub fn aligned(text: String, heard: &[Word]) -> Self {
        let mut from = 0;
        let words = text
            .split_whitespace()
            .map(|word| match heard[from..].iter().position(|h| same(&h.text, word)) {
                Some(at) => {
                    let found = &heard[from + at];
                    from += at + 1;
                    Word { text: word.to_string(), ..found.clone() }
                }
                None => Word { text: word.to_string(), confidence: None, start_ms: None, end_ms: None },
            })
            .collect();
        Self { text, words }
    }

    /// Add what was heard next, `offset_ms` after the start of this one.
    pub fn append(&mut self, next: Transcript, offset_ms: u32) {
        if next.text.is_empty() {
            return;
        }
        if !self.text.is_empty() {
            self.text.push(' ');
        }
        self.text.push_str(&next.text);
        self.words.extend(next.words.into_iter().map(|w| Word {
            start_ms: w.start_ms.map(|at| at + offset_ms),
            end_ms: w.end_ms.map(|at| at + offset_ms),
            ..w
        }));
    }
}

fn same(a: &str, b: &str) -> bool {
    let bare = |s: &str| s.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    bare(a) == bare(b)
}

/// One recording, heard as it arrives. A streaming model will answer `partial` while the
/// person talks; [`Buffered`] is how an engine that needs the whole audio fits the same shape.
pub trait SpeechSession: Send {
    /// 16 kHz mono.
    fn push(&mut self, samples: &[f32]);
    /// What has been heard so far, from engines that can tell before the end.
    fn partial(&mut self) -> Option<Transcript> {
        None
    }
    fn finish(self: Box<Self>) -> AppResult<Transcript>;
}

/// Keeps the audio and transcribes it all at the end.
pub struct Buffered {
    stt: Arc<dyn Transcriber>,
    request: SttRequest,
    samples: Vec<f32>,
}

impl Buffered {
    pub fn new(stt: Arc<dyn Transcriber>, request: SttRequest) -> Self {
        Self { stt, request, samples: Vec::new() }
    }
}

impl SpeechSession for Buffered {
    fn push(&mut self, samples: &[f32]) {
        self.samples.extend_from_slice(samples);
    }

    fn finish(self: Box<Self>) -> AppResult<Transcript> {
        self.stt.transcribe_detailed(&self.samples, &self.request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(text: &str, confidence: f32, at: u32) -> Word {
        Word { text: text.into(), confidence: Some(confidence), start_ms: Some(at), end_ms: Some(at + 100) }
    }

    #[test]
    fn what_was_heard_stays_with_its_word_through_clean_up() {
        let words = [heard("Open", 0.9, 0), heard("[noise]", 0.1, 100), heard("breaker", 0.4, 200), heard("two.", 0.8, 300)];
        let cleaned = Transcript::aligned("Open Breaker two. now".into(), &words);
        let confidence: Vec<_> = cleaned.words.iter().map(|w| w.confidence).collect();
        assert_eq!(confidence, [Some(0.9), Some(0.4), Some(0.8), None]);
        assert_eq!(cleaned.words[1].text, "Breaker");
    }

    #[test]
    fn a_later_piece_is_timed_from_the_start() {
        let mut all = Transcript::aligned("one".into(), &[heard("one", 1.0, 50)]);
        all.append(Transcript::unknown(String::new()), 1_000);
        all.append(Transcript::aligned("two".into(), &[heard("two", 1.0, 50)]), 2_000);
        assert_eq!(all.text, "one two");
        assert_eq!(all.words[1].start_ms, Some(2_050));
    }

    #[test]
    fn a_buffered_session_hands_over_all_the_audio_at_the_end() {
        struct Length;
        impl Transcriber for Length {
            fn transcribe(&self, samples: &[f32], _: &SttRequest) -> AppResult<String> {
                Ok(format!("{}", samples.len()))
            }
        }
        let mut session: Box<dyn SpeechSession> = Box::new(Buffered::new(Arc::new(Length), SttRequest::default()));
        session.push(&[0.0; 160]);
        session.push(&[0.0; 40]);
        assert_eq!(session.partial(), None);
        let done = session.finish().unwrap();
        assert_eq!(done.text, "200");
        assert_eq!(done.words[0].confidence, None, "an engine that doesn't say is never sure");
    }
}
