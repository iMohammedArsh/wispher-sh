//! Global shortcuts through a low-level keyboard hook (WH_KEYBOARD_LL) on its
//! own message-loop thread. The hook only matches and sends a message, so it
//! returns well within Windows' hook timeout.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use parking_lot::Mutex;
use tokio::sync::mpsc::UnboundedSender;
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, SetTimer, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx,
    HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    WM_TIMER,
};

use crate::error::{AppError, AppResult};
use crate::input::{HotkeyAction, Key, KeyId, Matcher, ModKey};

struct HookContext {
    matcher: Arc<Mutex<Matcher>>,
    recording: Arc<AtomicBool>,
    actions: UnboundedSender<HotkeyAction>,
}

static CONTEXT: OnceLock<HookContext> = OnceLock::new();

/// Windows removes a hook that once answered too slowly, without telling the program, so it is
/// put back this often. That also recovers after sleep and the lock screen.
const REINSTALL_EVERY: Duration = Duration::from_secs(30);

/// Whether the hook was installed the last time it was tried.
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// Whether a thread is running the hook, so a retry doesn't start a second one.
static RUNNING: AtomicBool = AtomicBool::new(false);

pub fn hotkey_mode() -> crate::platform::HotkeyMode {
    if ACTIVE.load(Ordering::Acquire) {
        crate::platform::HotkeyMode::Active
    } else {
        crate::platform::HotkeyMode::Off
    }
}

unsafe fn install_hook() -> HHOOK {
    SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), GetModuleHandleW(std::ptr::null()), 0)
}

pub fn start_hotkeys(
    matcher: Arc<Mutex<Matcher>>,
    recording: Arc<AtomicBool>,
    actions: UnboundedSender<HotkeyAction>,
) -> AppResult<()> {
    super::accessibility::warm_up();
    // The same matcher and channel on every retry, so the first ones stay.
    let _ = CONTEXT.set(HookContext { matcher, recording, actions });
    if RUNNING.swap(true, Ordering::AcqRel) {
        return Ok(());
    }
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<AppResult<()>>();
    std::thread::Builder::new()
        .name("hams-hotkeys".into())
        .spawn(move || unsafe {
            let mut hook = install_hook();
            if hook.is_null() {
                RUNNING.store(false, Ordering::Release);
                let _ = ready_tx.send(Err(AppError::Other("Windows refused to register the keyboard shortcut hook.".into())));
                return;
            }
            ACTIVE.store(true, Ordering::Release);
            tracing::info!("Keyboard shortcuts active");
            let _ = ready_tx.send(Ok(()));
            SetTimer(std::ptr::null_mut(), 0, REINSTALL_EVERY.as_millis() as u32, None);
            let mut message: MSG = std::mem::zeroed();
            while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                if message.message == WM_TIMER {
                    // The new one first, so no key press falls between the two.
                    let fresh = install_hook();
                    ACTIVE.store(!fresh.is_null(), Ordering::Release);
                    if !fresh.is_null() {
                        UnhookWindowsHookEx(hook);
                        hook = fresh;
                    }
                }
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            ACTIVE.store(false, Ordering::Release);
            RUNNING.store(false, Ordering::Release);
        })
        .map_err(|e| {
            RUNNING.store(false, Ordering::Release);
            AppError::Other(e.to_string())
        })?;
    ready_rx
        .recv_timeout(Duration::from_secs(3))
        .map_err(|_| AppError::Other("the keyboard listener didn't start".into()))?
}

const MODIFIER_KEYS: [(ModKey, u32); 8] = [
    (ModKey::LeftShift, 0xA0),
    (ModKey::RightShift, 0xA1),
    (ModKey::LeftCtrl, 0xA2),
    (ModKey::RightCtrl, 0xA3),
    (ModKey::LeftAlt, 0xA4),
    (ModKey::RightAlt, 0xA5),
    (ModKey::LeftMeta, 0x5B),
    (ModKey::RightMeta, 0x5C),
];

fn still_down(modifier: ModKey) -> bool {
    MODIFIER_KEYS
        .iter()
        .any(|&(key, vk)| key == modifier && unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000 != 0)
}

/// Releasing Alt or Win on its own opens the menu bar / Start menu. Tapping an
/// unassigned key first ("menu mask", the same trick AutoHotkey uses) prevents it.
fn mask_menu_key() {
    const VK_UNASSIGNED: u16 = 0xE8;
    let make = |up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: VK_UNASSIGNED, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 },
        },
    };
    let inputs = [make(false), make(true)];
    unsafe { SendInput(2, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code < 0 {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }
    let info = &*(lparam as *const KBDLLHOOKSTRUCT);
    // Ignore our own synthetic keystrokes (paste, menu mask).
    if info.flags & LLKHF_INJECTED != 0 {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }
    let down = match wparam as u32 {
        WM_KEYDOWN | WM_SYSKEYDOWN => true,
        WM_KEYUP | WM_SYSKEYUP => false,
        _ => return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam),
    };
    let Some(context) = CONTEXT.get() else {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    };
    let key = key_id(info.vkCode);
    let mut matcher = context.matcher.lock();
    // A key released on the lock screen or an admin prompt never reaches this hook.
    if let KeyId::Mod(current) = key {
        if let Some(action) = matcher.sync_held(current, still_down) {
            let _ = context.actions.send(action);
        }
    }
    let result = matcher.handle(key, down, context.recording.load(Ordering::Acquire));
    drop(matcher);
    if let Some(action) = result.action {
        if let (HotkeyAction::Released(_) | HotkeyAction::Captured(_), KeyId::Mod(ModKey::LeftAlt | ModKey::RightAlt | ModKey::LeftMeta | ModKey::RightMeta)) =
            (action, key)
        {
            mask_menu_key();
        }
        let _ = context.actions.send(action);
    }
    if result.swallow {
        1
    } else {
        CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
    }
}

fn key_id(vk: u32) -> KeyId {
    if let Some(&(modifier, _)) = MODIFIER_KEYS.iter().find(|(_, code)| *code == vk) {
        return KeyId::Mod(modifier);
    }
    match vk {
        0x20 => KeyId::Key(Key::Space),
        0x1B => KeyId::Escape,
        0x30..=0x39 | 0x41..=0x5A => KeyId::Key(Key::Char(char::from(vk as u8))),
        0x70..=0x87 => KeyId::Key(Key::F((vk - 0x70 + 1) as u8)),
        _ => KeyId::Other,
    }
}
