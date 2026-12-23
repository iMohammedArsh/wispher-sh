use serde::{Serialize, Serializer};

/// Every failure names the stage it happened in, so the UI can say what went wrong
/// ("Paste failed: …") instead of a generic error.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Microphone: {0}")]
    Audio(String),
    #[error("Transcription: {0}")]
    Transcription(String),
    /// Speech-to-text was turned down: asking again straight away gets the same answer.
    #[error("Transcription: {0}")]
    Refused(String),
    #[error("AI polish: {0}")]
    Polish(String),
    #[error("Paste: {0}")]
    Delivery(String),
    #[error("Storage: {0}")]
    Storage(String),
    #[error("Settings: {0}")]
    Settings(String),
    #[error("Model: {0}")]
    Model(String),
    #[error("Permission: {0}")]
    Permission(String),
    #[error("{0}")]
    Other(String),
}

impl From<rusqlite::Error> for AppError {
    fn from(error: rusqlite::Error) -> Self {
        AppError::Storage(error.to_string())
    }
}

impl From<serde_json::Error> for AppError {
    fn from(error: serde_json::Error) -> Self {
        AppError::Storage(error.to_string())
    }
}

impl From<std::io::Error> for AppError {
    fn from(error: std::io::Error) -> Self {
        AppError::Other(error.to_string())
    }
}

impl AppError {
    /// What to tell the person. `Display` keeps the technical detail for logs and the
    /// diagnostic report; this turns the failures people actually hit into a sentence that
    /// says what to do. A message nothing here recognises is shown as it is, so a new error
    /// is never hidden.
    pub fn user_message(&self) -> String {
        let said = |text: &str| text.to_string();
        match self {
            AppError::Refused(why) => AppError::Transcription(why.clone()).user_message(),
            AppError::Audio(why) if why.contains("no microphone") => {
                said("Hams can't find a microphone. Plug one in, or choose another in Settings.")
            }
            // The second is how Windows says its microphone switch is off.
            AppError::Audio(why) if why.contains("no permission") || why.contains("0x80070005") => {
                said("Hams can't hear you yet. Allow the microphone for Hams in your system settings.")
            }
            AppError::Audio(why) if why.contains("took too long") => {
                said("The microphone didn't start. Try again in a moment.")
            }
            AppError::Audio(_) => said("The microphone stopped working. Check it is connected, then try again."),
            AppError::Transcription(why) if why.contains("wrong script") => said(
                "That came out in the wrong script, so Hams wrote nothing. This language needs your Hams speech server (or its language pack on this device).",
            ),
            AppError::Transcription(why) if why.contains("language server unavailable") => said(
                "Your speech server couldn't write this language right now: it may be asleep, or missing the Malayalam model. Check You → Setup check, then try again.",
            ),
            AppError::Transcription(why) if why.contains("language needs a model") => said(
                "This phone can't write Malayalam by itself yet. Set your speech server in You → Speech engine (the Mac must be on).",
            ),
            AppError::Transcription(why) if why.contains("Whisper failed") || why.contains("conformer") => {
                said("Hams couldn't turn that into text. Try again.")
            }
            AppError::Transcription(why) if why.contains("network client") => {
                said("Hams couldn't reach the speech server. Check your internet and try again.")
            }
            AppError::Polish(why) if why == "Hams cloud: sign in first" => {
                said("Sign in to use Hams cloud polish, or choose another provider in Settings → AI.")
            }
            AppError::Polish(why) if why == "Hams cloud: sign-in refused" => {
                said("Hams cloud didn't accept your sign-in. Sign out and sign in again.")
            }
            AppError::Polish(why) if why == "Hams cloud: could not reach it" => {
                said("Can't reach Hams cloud. Check your internet.")
            }
            // Written by Hams' server for a person (daily limit, switched off); never holds their words.
            AppError::Polish(why) if why.starts_with("Hams cloud: ") => said(why),
            AppError::Polish(why) if why.starts_with("Hams cloud polish writes") => said(why),
            AppError::Polish(why) if why.contains("no API key") => {
                said("AI polish needs a key. Add one in Settings → AI polish, or turn it off.")
            }
            AppError::Polish(why) if why.starts_with("401") || why.starts_with("403") => {
                said("Your AI provider refused the key. Check it in Settings → AI polish.")
            }
            AppError::Polish(why) if why.starts_with("429") => {
                said("Your AI provider says you've used too much for now. Try again in a minute.")
            }
            AppError::Polish(why) if why == "timed out" => said("The AI took too long to answer."),
            AppError::Polish(why) if why.contains("could not reach") => {
                said("Hams couldn't reach your AI provider. Check your internet connection.")
            }
            AppError::Model(why)
                if why.starts_with("download") || why.contains("stalled") || why.contains("ended early") =>
            {
                said("The download stopped. Check your internet and try again: it carries on where it left off.")
            }
            AppError::Model(why) if why.contains("lacks AVX2") => {
                said("This computer's processor is too old to turn speech into text itself. Choose Hams cloud in Settings → Speech.")
            }
            AppError::Model(why) if why.starts_with("could not load") || why.starts_with("could not prepare") => {
                said("Hams couldn't open the speech model. Download it again in Settings → Speech.")
            }
            AppError::Delivery(why) if why.contains("clipboard") || why.starts_with("could not copy") => {
                said("Hams couldn't copy that. Try again.")
            }
            AppError::Delivery(why) if why.contains("event") => {
                said("Hams couldn't type into that app. Check Accessibility in Settings → Health.")
            }
            AppError::Storage(_) => said("Hams couldn't save that. It's still on your screen; try again."),
            // Already written for a person.
            AppError::Permission(why) | AppError::Other(why) => why.clone(),
            other => other.to_string(),
        }
    }
}

/// Commands return errors to the webview as plain strings.
impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.user_message())
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_failures_say_what_to_do() {
        let cases = [
            (AppError::Audio("no microphone found".into()), "microphone"),
            (AppError::Audio("could not read microphone format: x".into()), "stopped working"),
            (AppError::Polish("401 Unauthorized: bad key".into()), "refused the key"),
            (AppError::Polish("no API key saved for this provider".into()), "needs a key"),
            (AppError::Polish("Hams cloud: sign in first".into()), "Sign in to use Hams cloud"),
            (AppError::Polish("Hams cloud: sign-in refused".into()), "Sign out and sign in"),
            (AppError::Polish("Hams cloud: could not reach it".into()), "Check your internet"),
            (AppError::Model("download interrupted: connection reset".into()), "carries on"),
            (AppError::Delivery("could not create a key event".into()), "Accessibility"),
            (AppError::Storage("database is locked".into()), "couldn't save"),
        ];
        for (error, expect) in cases {
            let said = error.user_message();
            assert!(said.contains(expect), "{error} became {said}");
            // The technical detail stays out of what people read.
            assert!(!said.contains("reset") && !said.contains("locked") && !said.contains("key event"), "{said}");
        }
    }

    #[test]
    fn an_unknown_failure_is_shown_not_hidden() {
        assert_eq!(AppError::Polish("offline".into()).user_message(), "AI polish: offline");
        assert_eq!(AppError::Transcription("Sign in to use Hams cloud.".into()).user_message(), "Transcription: Sign in to use Hams cloud.");
        assert_eq!(AppError::Permission("Allow it in Settings.".into()).user_message(), "Allow it in Settings.");
    }
}
