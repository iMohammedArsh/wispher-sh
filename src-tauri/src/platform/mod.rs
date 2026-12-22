//! OS integration behind small, testable seams. Each OS implements the same
//! functions; everything above this module is platform-neutral.

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use parking_lot::Mutex;
use serde::Serialize;
use tokio::sync::mpsc::UnboundedSender;

use crate::error::AppResult;
use crate::input::{HotkeyAction, Matcher};
use crate::settings::DeliveryMode;

mod clipboard;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "macos")]
use macos as native;
#[cfg(target_os = "windows")]
use windows as native;
#[cfg(target_os = "windows")]
pub use windows::{make_window_non_activating, open_in_system, reveal, show_window_no_activate};

pub use hams_core::desktop::{AppTarget, Delivered, Desktop};

#[cfg(target_os = "macos")]
pub use macos::{system_audio_supported, SystemTap};

/// Recording what the computer plays is only built for macOS so far.
#[cfg(not(target_os = "macos"))]
pub fn system_audio_supported() -> bool {
    false
}

#[cfg(not(target_os = "macos"))]
pub struct SystemTap;

#[cfg(not(target_os = "macos"))]
impl SystemTap {
    pub fn start(_: impl Fn(&[f32], u32) + Send + Sync + 'static) -> Option<Self> {
        None
    }
}

pub struct NativeDesktop;

impl Desktop for NativeDesktop {
    fn frontmost(&self) -> Option<AppTarget> {
        native::frontmost()
    }

    fn deliver(&self, text: &str, target: Option<&AppTarget>, mode: DeliveryMode) -> AppResult<Delivered> {
        if mode == DeliveryMode::CopyOnly {
            clipboard::set_text(text)?;
            return Ok(Delivered::Copied);
        }
        if !native::can_send_keys() {
            clipboard::set_text(text)?;
            return Err(crate::error::AppError::Permission(
                "Hams needs Accessibility permission to paste. The text is on your clipboard.".into(),
            ));
        }
        #[cfg(target_os = "windows")]
        if target.is_some_and(native::refuses_input) {
            clipboard::set_text(text)?;
            return Err(crate::error::AppError::Permission(
                "That app runs as administrator, so Windows won't let Hams type into it. The text is on your clipboard: press Ctrl+V."
                    .into(),
            ));
        }
        let saved = (mode == DeliveryMode::PasteRestore).then(clipboard::snapshot);
        clipboard::set_private(text)?;
        if let Some(target) = target {
            native::focus(target);
        }
        native::send_paste()?;
        if let Some(saved) = saved {
            clipboard::restore_later(saved, text.to_string());
        }
        Ok(Delivered::Pasted)
    }

    fn copy(&self, text: &str) -> AppResult<()> {
        clipboard::set_text(text)
    }

    fn selected_text(&self, target: Option<&AppTarget>, allow_copy_fallback: bool) -> Option<String> {
        if let Some(text) = native::selected_text_accessibility() {
            return Some(text).filter(|t| !t.trim().is_empty());
        }
        if !allow_copy_fallback || !native::can_send_keys() {
            return None;
        }
        // Fallback: copy the selection, read it, and put the clipboard back.
        let saved = clipboard::snapshot();
        let marker = format!("hams-selection-probe-{}", crate::store::now_ms());
        clipboard::set_private(&marker).ok()?;
        if let Some(target) = target {
            native::focus(target);
        }
        native::send_copy().ok()?;
        let mut selection = None;
        for _ in 0..12 {
            std::thread::sleep(std::time::Duration::from_millis(25));
            match clipboard::get_text() {
                Some(text) if text != marker => {
                    selection = Some(text);
                    break;
                }
                _ => {}
            }
        }
        clipboard::restore_now(saved);
        selection.filter(|t| !t.trim().is_empty())
    }

    fn field_text(&self, target: &AppTarget) -> Option<String> {
        native::field_text(target)
    }

    fn secure_field(&self, target: Option<&AppTarget>) -> bool {
        // Hams' own windows are copy-only anyway, and asking about ourselves
        // through Accessibility can stall.
        target.is_some_and(|t| t.pid != i64::from(std::process::id()) && native::secure_field(t))
    }
}

/// Start the global keyboard listener. `matcher` can be updated later (new
/// shortcuts from Settings) without restarting the listener.
pub fn start_hotkeys(
    matcher: Arc<Mutex<Matcher>>,
    recording: Arc<AtomicBool>,
    actions: UnboundedSender<HotkeyAction>,
) -> AppResult<()> {
    native::start_hotkeys(matcher, recording, actions)
}

/// How the global shortcut listener is running right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(specta::Type))]
pub enum HotkeyMode {
    /// No listener (it failed to start).
    Off,
    /// Sees the shortcut but can't swallow it, so the shortcut key also reaches
    /// the focused app. macOS falls back to this without Accessibility.
    ListenOnly,
    Active,
}

/// Microphone permission as the OS reports it, without opening the mic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(specta::Type))]
pub enum MicPermission {
    Granted,
    Denied,
    /// macOS hasn't asked yet; the prompt appears on request.
    Undetermined,
    /// This OS doesn't tell us (Windows has a global privacy switch, not a prompt).
    Unknown,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(specta::Type))]
pub struct Permissions {
    /// Needed for the global shortcut, paste, and reading selected text.
    pub accessibility: bool,
    pub microphone: MicPermission,
    pub hotkeys: HotkeyMode,
    /// Whether this OS has permission prompts at all.
    pub applicable: bool,
    /// Whether call audio can be recorded for meetings (macOS 14.2 or later).
    /// macOS has no way to ask whether the user allowed it.
    pub system_audio: bool,
}

pub fn permissions() -> Permissions {
    Permissions {
        accessibility: native::can_send_keys(),
        microphone: native::microphone_status(),
        hotkeys: native::hotkey_mode(),
        applicable: cfg!(target_os = "macos"),
        system_audio: system_audio_supported(),
    }
}

pub use native::hotkey_mode;

/// Show the OS microphone prompt (macOS), so it appears in setup instead of
/// during the first dictation. Returns immediately; poll `permissions()`.
pub fn request_microphone() {
    native::request_microphone()
}

/// Open a web page in the user's browser.
pub fn open_url(url: &str) {
    native::open_url(url)
}

/// Open the OS settings page for a permission ("accessibility" or "microphone").
pub fn open_permission_settings(kind: &str) {
    native::open_permission_settings(kind)
}

/// Ask the OS to show its permission prompt (macOS Accessibility).
pub fn request_accessibility() -> bool {
    native::request_accessibility()
}
