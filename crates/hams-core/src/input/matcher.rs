use std::collections::HashSet;

use super::{Binding, HotkeyAction, Key, KeyId, ModKey, Mods, Shortcut};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MatchResult {
    pub action: Option<HotkeyAction>,
    /// The platform layer should stop this event from reaching the focused app.
    pub swallow: bool,
}

impl MatchResult {
    fn pass() -> Self {
        Self::default()
    }
    fn act(action: HotkeyAction, swallow: bool) -> Self {
        Self { action: Some(action), swallow }
    }
    fn swallow() -> Self {
        Self { action: None, swallow: true }
    }
}

/// Turns raw key events into hotkey actions. Pure state machine: no OS calls,
/// no timing. Timing (tap vs hold, double-tap) lives in the controller.
#[derive(Debug, Default)]
pub struct Matcher {
    bindings: Vec<(Binding, Shortcut)>,
    held: HashSet<ModKey>,
    active: Option<(Binding, Shortcut)>,
    swallowing_escape: bool,
    listening: Listening,
    /// A key the recorder swallowed: its repeats and its release are swallowed too.
    swallowed_key: Option<KeyId>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Listening {
    /// Shortcuts act.
    #[default]
    Shortcuts,
    /// The next key or combination is being recorded. Holds the lone modifier
    /// that becomes the shortcut if it is released without anything else.
    Capture(Option<ModKey>),
    /// Only reports when the dictation shortcut is held.
    Probe,
}

impl Matcher {
    pub fn new(bindings: Vec<(Binding, Shortcut)>) -> Self {
        Self { bindings, ..Self::default() }
    }

    pub fn set_bindings(&mut self, bindings: Vec<(Binding, Shortcut)>) {
        self.bindings = bindings;
        self.active = None;
    }

    /// Record the next shortcut: no binding acts until it is read or cancelled.
    pub fn begin_capture(&mut self) {
        self.listening = Listening::Capture(None);
        self.active = None;
    }

    /// Report presses of the dictation shortcut instead of dictating.
    pub fn begin_probe(&mut self) {
        self.listening = Listening::Probe;
        self.active = None;
    }

    pub fn end_capture(&mut self) {
        self.listening = Listening::Shortcuts;
        self.active = None;
    }

    /// Forget modifiers the system says are no longer down. A key-up that never
    /// arrived (secure input, sleep) would otherwise stop single-key shortcuts
    /// from firing. `current` is the key of the event being handled.
    pub fn sync_held(&mut self, current: ModKey, still_down: impl Fn(ModKey) -> bool) -> Option<HotkeyAction> {
        self.held.retain(|&m| m == current || still_down(m));
        match self.active {
            Some((binding, Shortcut::Solo(m))) if !self.held.contains(&m) && m != current => {
                self.active = None;
                Some(HotkeyAction::Released(binding))
            }
            _ => None,
        }
    }

    fn current_mods(&self) -> Mods {
        let has = |a: ModKey, b: ModKey| self.held.contains(&a) || self.held.contains(&b);
        Mods {
            ctrl: has(ModKey::LeftCtrl, ModKey::RightCtrl),
            alt: has(ModKey::LeftAlt, ModKey::RightAlt),
            shift: has(ModKey::LeftShift, ModKey::RightShift),
            meta: has(ModKey::LeftMeta, ModKey::RightMeta),
        }
    }

    /// Interrupt a held single-modifier shortcut (the user is typing a combo).
    fn interrupt_solo(&mut self) -> Option<HotkeyAction> {
        match self.active {
            Some((binding, Shortcut::Solo(_))) => {
                self.active = None;
                Some(HotkeyAction::Interrupted(binding))
            }
            _ => None,
        }
    }

    pub fn handle(&mut self, key: KeyId, down: bool, recording: bool) -> MatchResult {
        if self.swallowed_key == Some(key) {
            if !down {
                self.swallowed_key = None;
            }
            return MatchResult::swallow();
        }
        match self.listening {
            Listening::Shortcuts => self.match_shortcuts(key, down, recording),
            Listening::Capture(candidate) => self.capture(candidate, key, down),
            Listening::Probe => {
                let mut result = self.match_shortcuts(key, down, recording);
                result.action = match result.action {
                    Some(HotkeyAction::Pressed(Binding::Dictate)) => Some(HotkeyAction::Probe(true)),
                    Some(HotkeyAction::Released(Binding::Dictate) | HotkeyAction::Interrupted(Binding::Dictate)) => {
                        Some(HotkeyAction::Probe(false))
                    }
                    _ => None,
                };
                result
            }
        }
    }

    fn capture(&mut self, candidate: Option<ModKey>, key: KeyId, down: bool) -> MatchResult {
        // Modifiers are never swallowed, so apps can't be left thinking one is stuck.
        if let KeyId::Mod(m) = key {
            if down {
                self.held.insert(m);
                // Only a right-hand modifier or Fn can be a shortcut by itself.
                let solo = matches!(
                    m,
                    ModKey::RightAlt | ModKey::RightCtrl | ModKey::RightMeta | ModKey::RightShift | ModKey::Fn
                );
                self.listening = Listening::Capture((self.held.len() == 1 && solo).then_some(m));
            } else {
                self.held.remove(&m);
                if candidate == Some(m) {
                    return self.captured(HotkeyAction::Captured(Shortcut::Solo(m)), false);
                }
                self.listening = Listening::Capture(None);
            }
            return MatchResult::pass();
        }
        if !down {
            return MatchResult::pass();
        }
        self.listening = Listening::Capture(None);
        self.swallowed_key = Some(key);
        match key {
            KeyId::Escape => self.captured(HotkeyAction::CaptureCancelled, true),
            KeyId::Key(k) => {
                let mods = self.current_mods();
                if mods.is_empty() && !matches!(k, Key::F(_)) {
                    return MatchResult::swallow();
                }
                self.captured(HotkeyAction::Captured(Shortcut::Combo { mods, key: k }), true)
            }
            _ => MatchResult::swallow(),
        }
    }

    fn captured(&mut self, action: HotkeyAction, swallow: bool) -> MatchResult {
        self.listening = Listening::Shortcuts;
        MatchResult::act(action, swallow)
    }

    fn match_shortcuts(&mut self, key: KeyId, down: bool, recording: bool) -> MatchResult {
        match key {
            KeyId::Mod(m) => self.handle_modifier(m, down),
            KeyId::Key(k) => self.handle_key(k, down),
            KeyId::Escape => {
                if down {
                    if recording {
                        self.active = None;
                        self.swallowing_escape = true;
                        return MatchResult::act(HotkeyAction::Escape, true);
                    }
                    if let Some(action) = self.interrupt_solo() {
                        return MatchResult::act(action, false);
                    }
                    MatchResult::pass()
                } else if std::mem::take(&mut self.swallowing_escape) {
                    MatchResult::swallow()
                } else {
                    MatchResult::pass()
                }
            }
            KeyId::Other => match (down, self.interrupt_solo()) {
                (true, Some(action)) => MatchResult::act(action, false),
                _ => MatchResult::pass(),
            },
        }
    }

    fn handle_modifier(&mut self, m: ModKey, down: bool) -> MatchResult {
        if down {
            self.held.insert(m);
            match self.active {
                None => {
                    let alone = self.held.len() == 1;
                    let hit = self
                        .bindings
                        .iter()
                        .find(|(_, s)| *s == Shortcut::Solo(m))
                        .copied();
                    if let (true, Some((binding, shortcut))) = (alone, hit) {
                        self.active = Some((binding, shortcut));
                        return MatchResult::act(HotkeyAction::Pressed(binding), false);
                    }
                }
                Some((_, Shortcut::Solo(active))) if active != m => {
                    if let Some(action) = self.interrupt_solo() {
                        return MatchResult::act(action, false);
                    }
                }
                _ => {}
            }
            MatchResult::pass()
        } else {
            self.held.remove(&m);
            if let Some((binding, Shortcut::Solo(active))) = self.active {
                if active == m {
                    self.active = None;
                    return MatchResult::act(HotkeyAction::Released(binding), false);
                }
            }
            MatchResult::pass()
        }
    }

    fn handle_key(&mut self, k: Key, down: bool) -> MatchResult {
        if down {
            if let Some(action) = self.interrupt_solo() {
                return MatchResult::act(action, false);
            }
            if let Some((_, Shortcut::Combo { key, .. })) = self.active {
                // Auto-repeat of the held shortcut key.
                return if key == k { MatchResult::swallow() } else { MatchResult::pass() };
            }
            let mods = self.current_mods();
            let hit = self
                .bindings
                .iter()
                .find(|(_, s)| *s == Shortcut::Combo { mods, key: k })
                .copied();
            match hit {
                Some((binding, shortcut)) => {
                    self.active = Some((binding, shortcut));
                    MatchResult::act(HotkeyAction::Pressed(binding), true)
                }
                None => MatchResult::pass(),
            }
        } else {
            match self.active {
                Some((binding, Shortcut::Combo { key, .. })) if key == k => {
                    self.active = None;
                    MatchResult::act(HotkeyAction::Released(binding), true)
                }
                _ => MatchResult::pass(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use HotkeyAction::*;

    fn matcher() -> Matcher {
        Matcher::new(vec![
            (Binding::Dictate, Shortcut::parse("Meta+Shift+Space").unwrap()),
            (Binding::Command, Shortcut::parse("RightAlt").unwrap()),
            (Binding::PasteLast, Shortcut::parse("F13").unwrap()),
        ])
    }

    fn press(m: &mut Matcher, key: KeyId, down: bool) -> MatchResult {
        m.handle(key, down, false)
    }

    #[test]
    fn combo_press_repeat_release() {
        let mut m = matcher();
        press(&mut m, KeyId::Mod(ModKey::LeftMeta), true);
        press(&mut m, KeyId::Mod(ModKey::RightShift), true);
        assert_eq!(press(&mut m, KeyId::Key(Key::Space), true), MatchResult::act(Pressed(Binding::Dictate), true));
        assert_eq!(press(&mut m, KeyId::Key(Key::Space), true), MatchResult::swallow());
        // Releasing modifiers first does not end the hold; the key release does.
        press(&mut m, KeyId::Mod(ModKey::LeftMeta), false);
        assert_eq!(press(&mut m, KeyId::Key(Key::Space), false), MatchResult::act(Released(Binding::Dictate), true));
    }

    #[test]
    fn wrong_modifiers_do_not_match() {
        let mut m = matcher();
        press(&mut m, KeyId::Mod(ModKey::LeftMeta), true);
        assert_eq!(press(&mut m, KeyId::Key(Key::Space), true), MatchResult::pass());
        press(&mut m, KeyId::Mod(ModKey::LeftShift), true);
        press(&mut m, KeyId::Mod(ModKey::LeftAlt), true);
        assert_eq!(press(&mut m, KeyId::Key(Key::Space), true), MatchResult::pass());
    }

    #[test]
    fn solo_modifier_hold_and_release() {
        let mut m = matcher();
        assert_eq!(press(&mut m, KeyId::Mod(ModKey::RightAlt), true).action, Some(Pressed(Binding::Command)));
        assert_eq!(press(&mut m, KeyId::Mod(ModKey::RightAlt), false).action, Some(Released(Binding::Command)));
        // Left Alt is not Right Alt.
        assert_eq!(press(&mut m, KeyId::Mod(ModKey::LeftAlt), true).action, None);
    }

    #[test]
    fn typing_while_solo_held_interrupts() {
        let mut m = matcher();
        press(&mut m, KeyId::Mod(ModKey::RightAlt), true);
        let result = press(&mut m, KeyId::Other, true);
        assert_eq!(result, MatchResult::act(Interrupted(Binding::Command), false));
        assert_eq!(press(&mut m, KeyId::Mod(ModKey::RightAlt), false).action, None);
    }

    #[test]
    fn solo_does_not_fire_when_other_modifiers_are_held() {
        let mut m = matcher();
        press(&mut m, KeyId::Mod(ModKey::LeftMeta), true);
        assert_eq!(press(&mut m, KeyId::Mod(ModKey::RightAlt), true).action, None);
    }

    #[test]
    fn escape_cancels_only_while_recording() {
        let mut m = matcher();
        assert_eq!(m.handle(KeyId::Escape, true, false), MatchResult::pass());
        assert_eq!(m.handle(KeyId::Escape, true, true), MatchResult::act(Escape, true));
        assert_eq!(m.handle(KeyId::Escape, false, true), MatchResult::swallow());
        assert_eq!(m.handle(KeyId::Escape, false, true), MatchResult::pass());
    }

    #[test]
    fn capture_reads_a_single_right_hand_key() {
        let mut m = matcher();
        m.begin_capture();
        assert_eq!(press(&mut m, KeyId::Mod(ModKey::RightAlt), true), MatchResult::pass());
        assert_eq!(
            press(&mut m, KeyId::Mod(ModKey::RightAlt), false).action,
            Some(Captured(Shortcut::Solo(ModKey::RightAlt)))
        );
        // Back to normal afterwards.
        assert_eq!(press(&mut m, KeyId::Mod(ModKey::RightAlt), true).action, Some(Pressed(Binding::Command)));
    }

    #[test]
    fn capture_reads_a_combination_and_swallows_its_key() {
        let mut m = matcher();
        m.begin_capture();
        // A left-hand modifier alone is not a shortcut: keep waiting.
        press(&mut m, KeyId::Mod(ModKey::LeftMeta), true);
        assert_eq!(press(&mut m, KeyId::Mod(ModKey::LeftMeta), false), MatchResult::pass());
        press(&mut m, KeyId::Mod(ModKey::LeftMeta), true);
        press(&mut m, KeyId::Mod(ModKey::LeftShift), true);
        let result = press(&mut m, KeyId::Key(Key::Char('D')), true);
        assert!(result.swallow);
        assert_eq!(result.action, Some(Captured(Shortcut::parse("Meta+Shift+D").unwrap())));
        assert_eq!(press(&mut m, KeyId::Key(Key::Char('D')), true), MatchResult::swallow());
        assert_eq!(press(&mut m, KeyId::Key(Key::Char('D')), false), MatchResult::swallow());
        assert_eq!(press(&mut m, KeyId::Key(Key::Char('D')), false), MatchResult::pass());
    }

    #[test]
    fn capture_ignores_a_plain_letter_and_escape_cancels() {
        let mut m = matcher();
        m.begin_capture();
        assert_eq!(press(&mut m, KeyId::Key(Key::Char('A')), true), MatchResult::swallow());
        press(&mut m, KeyId::Key(Key::Char('A')), false);
        assert_eq!(press(&mut m, KeyId::Escape, true), MatchResult::act(CaptureCancelled, true));
        assert_eq!(press(&mut m, KeyId::Escape, false), MatchResult::swallow());
    }

    #[test]
    fn probe_reports_the_dictation_key_without_dictating() {
        let mut m = Matcher::new(vec![(Binding::Dictate, Shortcut::Solo(ModKey::RightAlt))]);
        m.begin_probe();
        assert_eq!(press(&mut m, KeyId::Mod(ModKey::RightAlt), true).action, Some(Probe(true)));
        assert_eq!(press(&mut m, KeyId::Mod(ModKey::RightAlt), false).action, Some(Probe(false)));
        m.end_capture();
        assert_eq!(press(&mut m, KeyId::Mod(ModKey::RightAlt), true).action, Some(Pressed(Binding::Dictate)));
    }

    #[test]
    fn a_lost_key_up_does_not_disable_single_keys() {
        let mut m = matcher();
        press(&mut m, KeyId::Mod(ModKey::LeftMeta), true); // its key-up never arrives
        assert_eq!(m.sync_held(ModKey::RightAlt, |_| false), None);
        assert_eq!(press(&mut m, KeyId::Mod(ModKey::RightAlt), true).action, Some(Pressed(Binding::Command)));
        // The held shortcut key itself went missing: report the release.
        assert_eq!(m.sync_held(ModKey::LeftShift, |_| false), Some(Released(Binding::Command)));
    }

    #[test]
    fn function_key_alone() {
        let mut m = matcher();
        assert_eq!(press(&mut m, KeyId::Key(Key::F(13)), true).action, Some(Pressed(Binding::PasteLast)));
        assert_eq!(press(&mut m, KeyId::Key(Key::F(13)), false).action, Some(Released(Binding::PasteLast)));
    }
}
