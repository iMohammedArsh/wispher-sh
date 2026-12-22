//! Save and restore everything on the Windows clipboard, so a paste doesn't cost the person the
//! picture or files they had copied.

use arboard::SetExtWindows;
use windows_sys::Win32::Foundation::{GlobalFree, HWND};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE};

use crate::error::{AppError, AppResult};

/// Each format on the clipboard, as (format number, bytes).
pub type Saved = Vec<(u32, Vec<u8>)>;

/// More than this isn't held in memory just to paste a sentence.
const MAX_SAVED_BYTES: usize = 256 * 1024 * 1024;

/// Formats whose handle isn't a block of memory, so it can't be copied. A copied picture also
/// comes as a device-independent bitmap (CF_DIB), which is saved.
fn is_handle_format(format: u32) -> bool {
    // CF_BITMAP, CF_METAFILEPICT, CF_PALETTE, CF_ENHMETAFILE, CF_OWNERDISPLAY and their display
    // forms, then the ranges reserved for private handles and GDI objects.
    matches!(format, 2 | 3 | 9 | 14 | 0x80 | 0x82 | 0x83 | 0x8E | 0x200..=0x3FF)
}

/// The clipboard, open and owned by a window of our own: without an owner, putting data back fails.
struct Open(HWND);

impl Open {
    fn new() -> Option<Self> {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        // SAFETY: a message-only window of a built-in class; destroyed in `drop`.
        unsafe {
            let window = CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            if window.is_null() {
                return None;
            }
            // Another program may hold the clipboard for a moment.
            for _ in 0..10 {
                if OpenClipboard(window) != 0 {
                    return Some(Self(window));
                }
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            DestroyWindow(window);
            None
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: `new` opened the clipboard with this window.
        unsafe {
            CloseClipboard();
            DestroyWindow(self.0);
        }
    }
}

pub fn save() -> Option<Saved> {
    let _open = Open::new()?;
    let mut saved = Saved::new();
    let (mut size, mut offered) = (0usize, false);
    let mut format = 0;
    loop {
        // SAFETY: the clipboard is open; each handle is only read, and unlocked before moving on.
        unsafe {
            format = EnumClipboardFormats(format);
            if format == 0 {
                break;
            }
            offered = true;
            if is_handle_format(format) {
                continue;
            }
            let handle = GetClipboardData(format);
            if handle.is_null() {
                continue;
            }
            let len = GlobalSize(handle);
            let data = GlobalLock(handle) as *const u8;
            if data.is_null() {
                continue;
            }
            size = size.saturating_add(len);
            if size > MAX_SAVED_BYTES {
                GlobalUnlock(handle);
                return None;
            }
            saved.push((format, std::slice::from_raw_parts(data, len).to_vec()));
            GlobalUnlock(handle);
        }
    }
    // Something was there and none of it could be read: say so, so it isn't cleared later.
    (!offered || !saved.is_empty()).then_some(saved)
}

pub fn restore(saved: Option<Saved>) {
    // What couldn't be saved is not cleared.
    let Some(saved) = saved else { return };
    let Some(_open) = Open::new() else { return };
    // SAFETY: the clipboard is open and ours; a block is freed only if Windows didn't take it.
    unsafe {
        EmptyClipboard();
        for (format, bytes) in saved {
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
            if memory.is_null() {
                continue;
            }
            let data = GlobalLock(memory) as *mut u8;
            if data.is_null() {
                GlobalFree(memory);
                continue;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len());
            GlobalUnlock(memory);
            if SetClipboardData(format, memory).is_null() {
                GlobalFree(memory);
            }
        }
    }
}

pub fn set_private(text: &str) -> AppResult<()> {
    super::clipboard()?
        .set()
        .exclude_from_history()
        .exclude_from_cloud()
        .text(text.to_string())
        .map_err(|e| AppError::Delivery(format!("could not copy: {e}")))
}
