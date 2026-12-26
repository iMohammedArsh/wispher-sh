//! The real `Ui`: Tauri events for the webviews plus overlay window control.

use std::sync::Arc;

use parking_lot::Mutex;
use tauri::{AppHandle, Emitter};

use crate::controller::{Kind, Phase, Status, Ui};
use crate::overlay;
use crate::settings::SettingsStore;
use crate::sounds::Cues;

pub struct TauriUi {
    app: AppHandle,
    last: Mutex<Status>,
    settings: Arc<SettingsStore>,
    cues: Cues,
}

impl TauriUi {
    pub fn new(app: AppHandle, settings: Arc<SettingsStore>) -> Self {
        Self { app, last: Mutex::new(Status::default()), settings, cues: Cues::default() }
    }

    pub fn last(&self) -> Status {
        self.last.lock().clone()
    }

    fn recording_note(&self) -> bool {
        let last = self.last.lock();
        last.kind == Kind::Note && last.phase == Phase::Recording
    }
}

impl Ui for TauriUi {
    fn offers_undo(&self) -> bool {
        true
    }

    fn status(&self, status: &Status) {
        *self.last.lock() = status.clone();
        // Not for notes: a meeting recording would hear its own sounds.
        let listening = status.phase == Phase::Recording && status.kind != Kind::Note;
        self.cues.follow(listening, self.settings.get().sounds);
        let _ = self.app.emit("status", status);
        overlay::present(&self.app, status);
    }

    fn level(&self, level: f32) {
        let _ = self.app.emit_to(overlay::LABEL, "level", level);
        // The Notes screen shows a meter while a note records.
        if self.recording_note() {
            let _ = self.app.emit_to("main", "level", level);
        }
    }

    fn system_level(&self, level: f32) {
        let _ = self.app.emit_to("main", "system-level", level);
    }

    fn sign_in_needed(&self) {
        crate::show_main(&self.app);
    }

    fn partial(&self, text: &str) {
        let first_words = {
            let last = self.last.lock();
            !text.is_empty() && last.phase == Phase::Recording && !last.preview
        };
        // Not while holding the lock: sizing a window waits for the main thread.
        if first_words {
            overlay::grow(&self.app);
        }
        let _ = self.app.emit_to(overlay::LABEL, "partial", text);
    }

    fn note_progress(&self, text: &str) {
        let _ = self.app.emit_to("main", "note-progress", text);
    }

    fn data_changed(&self) {
        let _ = self.app.emit("data-changed", ());
    }
}
