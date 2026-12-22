//! UI Automation: whether the focused field is a password box, the selected text, and the text of
//! the field Hams pasted into. Every question runs on its own thread with a deadline, so an app
//! that has stopped answering can't stall a dictation.

use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern, IUIAutomationValuePattern,
    UIA_TextPatternId, UIA_ValuePatternId,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowLongPtrW, GetWindowThreadProcessId, ES_PASSWORD,
    GUITHREADINFO, GWL_STYLE,
};

use super::AppTarget;

type Job = Box<dyn FnOnce(&IUIAutomation) + Send>;

struct Worker {
    jobs: Sender<Job>,
    /// When the job being run now started.
    busy_since: Arc<Mutex<Option<Instant>>>,
}

static WORKER: Mutex<Option<Worker>> = Mutex::new(None);

/// A job running this long is stuck on an app that stopped answering.
const STUCK: Duration = Duration::from_secs(3);

/// Largest field Hams will read back for learning (characters), as on macOS.
const MAX_FIELD_CHARS: usize = 20_000;

/// Short: this runs between pressing the shortcut and opening the mic.
const SECURE_DEADLINE: Duration = Duration::from_millis(250);
const READ_DEADLINE: Duration = Duration::from_millis(1_000);

fn spawn_worker() -> Option<Worker> {
    let (jobs, incoming) = mpsc::channel::<Job>();
    let busy_since = Arc::new(Mutex::new(None));
    let busy = Arc::clone(&busy_since);
    std::thread::Builder::new()
        .name("hams-accessibility".into())
        .spawn(move || {
            // SAFETY: COM is initialised once on this thread, which only ever runs these jobs.
            let automation: windows::core::Result<IUIAutomation> = unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
            };
            match automation {
                Ok(automation) => {
                    for job in incoming.iter() {
                        *busy.lock() = Some(Instant::now());
                        job(&automation);
                        *busy.lock() = None;
                    }
                }
                Err(error) => tracing::warn!("UI Automation is unavailable: {error}"),
            }
        })
        .ok()?;
    Some(Worker { jobs, busy_since })
}

/// Start the thread ahead of the first dictation: its first start can take longer than the
/// password check is willing to wait.
pub fn warm_up() {
    let mut worker = WORKER.lock();
    if worker.is_none() {
        *worker = spawn_worker();
    }
}

/// Run `job` on the accessibility thread. `None` when it gave no answer in time.
fn ask<T: Send + 'static>(deadline: Duration, job: impl FnOnce(&IUIAutomation) -> Option<T> + Send + 'static) -> Option<T> {
    let (answer, result) = mpsc::channel();
    let job: Job = Box::new(move |automation| {
        let _ = answer.send(job(automation));
    });
    {
        let mut worker = WORKER.lock();
        // A stuck thread is left behind and replaced; a merely slow one is kept.
        if worker.as_ref().is_some_and(|w| w.busy_since.lock().is_some_and(|since| since.elapsed() > STUCK)) {
            *worker = None;
        }
        if worker.is_none() {
            *worker = spawn_worker();
        }
        if worker.as_ref()?.jobs.send(job).is_err() {
            *worker = None;
            return None;
        }
    }
    result.recv_timeout(deadline).ok().flatten()
}

fn focused(automation: &IUIAutomation) -> Option<IUIAutomationElement> {
    unsafe { automation.GetFocusedElement() }.ok()
}

fn is_password(element: &IUIAutomationElement) -> bool {
    unsafe { element.CurrentIsPassword() }.is_ok_and(|yes| yes.as_bool())
}

/// A classic Windows password box, which answers without UI Automation.
fn native_password_box() -> bool {
    // SAFETY: plain queries about another window; every pointer is to a local of the right size.
    unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut());
        let mut info: GUITHREADINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
        if thread == 0 || GetGUIThreadInfo(thread, &mut info) == 0 || info.hwndFocus.is_null() {
            return false;
        }
        let mut class = [0u16; 64];
        let len = GetClassNameW(info.hwndFocus, class.as_mut_ptr(), class.len() as i32);
        let class = String::from_utf16_lossy(&class[..len.max(0) as usize]).to_ascii_lowercase();
        // ES_PASSWORD means something else on other kinds of control.
        class.contains("edit") && GetWindowLongPtrW(info.hwndFocus, GWL_STYLE) as u32 & ES_PASSWORD as u32 != 0
    }
}

/// Whether the focused field is a password field. False when the app doesn't say.
pub fn secure_field(_target: &AppTarget) -> bool {
    native_password_box() || ask(SECURE_DEADLINE, |a| Some(is_password(&focused(a)?))).unwrap_or(false)
}

/// The text of the focused field in the target window. Password fields are never read.
pub fn field_text(target: &AppTarget) -> Option<String> {
    let window = target.window;
    ask(READ_DEADLINE, move |automation| {
        if unsafe { GetForegroundWindow() } as isize != window {
            return None;
        }
        let element = focused(automation)?;
        if is_password(&element) {
            return None;
        }
        let value = unsafe { element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
            .and_then(|pattern| unsafe { pattern.CurrentValue() })
            .or_else(|_| {
                // Multi-line editors offer their text as a document instead.
                let pattern = unsafe { element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) }?;
                unsafe { pattern.DocumentRange()?.GetText(MAX_FIELD_CHARS as i32 + 1) }
            })
            .ok()?
            .to_string();
        (value.chars().count() <= MAX_FIELD_CHARS).then_some(value)
    })
}

/// The focused field's selected text. `None` when the app doesn't offer it, so the caller can
/// fall back to Ctrl+C.
pub fn selected_text() -> Option<String> {
    ask(READ_DEADLINE, |automation| {
        let element = focused(automation)?;
        if is_password(&element) {
            return None;
        }
        // SAFETY: COM calls on interfaces this thread just received.
        unsafe {
            let pattern = element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).ok()?;
            let ranges = pattern.GetSelection().ok()?;
            let mut text = String::new();
            for index in 0..ranges.Length().ok()? {
                text.push_str(&ranges.GetElement(index).ok()?.GetText(-1).ok()?.to_string());
            }
            (!text.is_empty()).then_some(text)
        }
    })
}

/// What UI Automation says has the focus, for a failing desktop test.
#[cfg(test)]
pub(super) fn describe_focus() -> String {
    ask(Duration::from_secs(5), |automation| {
        let element = match unsafe { automation.GetFocusedElement() } {
            Ok(element) => element,
            Err(error) => return Some(format!("no focused element: {error}")),
        };
        // SAFETY: COM calls on an element this thread just received.
        unsafe {
            Some(format!(
                "class {:?}, control type {:?}, value pattern {:?}, text pattern {:?}",
                element.CurrentClassName().map(|c| c.to_string()),
                element.CurrentControlType(),
                element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).map(|_| ()),
                element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).map(|_| ()),
            ))
        }
    })
    .unwrap_or_else(|| "UI Automation gave no answer in 5 s".into())
}
