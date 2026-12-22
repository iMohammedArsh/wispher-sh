//! Against a real window on a real desktop: paste, selection, password box and clipboard. They
//! type and take the focus, so they only run when asked for, one at a time:
//!   cargo test -p hams desktop_ -- --ignored --test-threads=1

use std::sync::mpsc;
use std::time::Duration;

use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, GetForegroundWindow, GetWindowTextW, PeekMessageW, SendMessageW,
    SetForegroundWindow, TranslateMessage, ES_AUTOHSCROLL, ES_PASSWORD, MSG, PM_REMOVE, WS_CHILD, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

use super::*;
use crate::platform::clipboard;

const EM_SETSEL: u32 = 0x00B1;

/// A window holding one text box, like a real app's, with its message loop on its own thread.
struct TextBox {
    window: isize,
    field: isize,
    done: mpsc::Sender<()>,
}

impl TextBox {
    fn open(password: bool) -> Self {
        let (ready, window) = mpsc::channel();
        let (done, stop) = mpsc::channel::<()>();
        std::thread::spawn(move || unsafe {
            let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
            let (outer, class) = (wide("STATIC"), wide("EDIT"));
            let mut style = WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32;
            if password {
                style |= ES_PASSWORD as u32;
            }
            let window = CreateWindowExW(
                0,
                outer.as_ptr(),
                std::ptr::null(),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                50,
                50,
                520,
                160,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            let field = CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                style,
                10,
                10,
                480,
                40,
                window,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            SetForegroundWindow(window);
            SetFocus(field);
            ready.send((window as isize, field as isize)).unwrap();
            let mut message: MSG = std::mem::zeroed();
            while stop.try_recv().is_err() {
                while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        let (window, field) = window.recv().unwrap();
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(unsafe { GetForegroundWindow() } as isize, window, "this desktop doesn't let a test take the focus");
        Self { window, field, done }
    }

    fn target(&self) -> AppTarget {
        AppTarget { pid: i64::from(std::process::id()), window: self.window, ..AppTarget::default() }
    }

    fn text(&self) -> String {
        let mut buffer = [0u16; 512];
        let len = unsafe { GetWindowTextW(self.field as HWND, buffer.as_mut_ptr(), buffer.len() as i32) };
        String::from_utf16_lossy(&buffer[..len.max(0) as usize])
    }

    fn paste(&self, text: &str) {
        clipboard::set_private(text).unwrap();
        send_paste().unwrap();
        std::thread::sleep(Duration::from_millis(500));
    }

    fn select_all(&self) {
        unsafe { SendMessageW(self.field as HWND, EM_SETSEL, 0, -1) };
    }
}

impl Drop for TextBox {
    fn drop(&mut self) {
        let _ = self.done.send(());
    }
}

#[test]
#[ignore]
fn desktop_paste_arrives_and_replaces_the_selection() {
    let text_box = TextBox::open(false);
    text_box.paste("first words");
    assert_eq!(text_box.text(), "first words");
    text_box.select_all();
    text_box.paste("replaced");
    assert_eq!(text_box.text(), "replaced");
}

#[test]
#[ignore]
fn desktop_selected_text_and_field_text_are_read() {
    let text_box = TextBox::open(false);
    text_box.paste("read me");
    assert_eq!(field_text(&text_box.target()).as_deref(), Some("read me"), "{}", accessibility::describe_focus());
    text_box.select_all();
    // A classic text box offers its value but not its selection through UI Automation, so the
    // app copies it instead. That fallback is what has to work here.
    assert_eq!(selected_text_accessibility(), None, "{}", accessibility::describe_focus());
    send_copy().unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(clipboard::get_text().as_deref(), Some("read me"));
}

#[test]
#[ignore]
fn desktop_a_password_box_is_recognised_and_never_read() {
    let password = TextBox::open(true);
    assert!(secure_field(&password.target()));
    password.paste("secret");
    assert_eq!(field_text(&password.target()), None);
    drop(password);
    let plain = TextBox::open(false);
    assert!(!secure_field(&plain.target()));
}

#[test]
#[ignore]
fn desktop_the_clipboard_comes_back_in_every_format() {
    let copied = vec![(13u32, "kept\0".encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>()), (15, vec![1, 2, 3, 4])];
    clipboard::restore_now(clipboard::Snapshot::from_formats(copied.clone()));
    let before = clipboard::snapshot();
    clipboard::set_private("the words that were said").unwrap();
    assert_eq!(clipboard::get_text().as_deref(), Some("the words that were said"));
    clipboard::restore_now(before);
    let after = clipboard::snapshot().formats().expect("readable");
    for format in &copied {
        assert!(after.contains(format), "format {} is back, byte for byte", format.0);
    }
}
