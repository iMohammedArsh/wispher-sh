//! Clipboard helpers with save/restore so pasting doesn't destroy what the user
//! had copied, and a private copy for text that is only passing through.
//!
//! On macOS everything on the clipboard is saved (images and files too). On
//! Windows only text can be put back.

use std::time::Duration;

use crate::error::{AppError, AppResult};

/// What was on the clipboard; `None` when it couldn't be read.
pub struct Snapshot(Option<system::Saved>);

fn clipboard() -> AppResult<arboard::Clipboard> {
    arboard::Clipboard::new().map_err(|e| AppError::Delivery(format!("clipboard unavailable: {e}")))
}

/// A copy the user asked for.
pub fn set_text(text: &str) -> AppResult<()> {
    clipboard()?
        .set_text(text.to_string())
        .map_err(|e| AppError::Delivery(format!("could not copy: {e}")))
}

/// Text on its way into another app: clipboard history apps are asked to skip
/// it, and it isn't sent to your other devices.
pub fn set_private(text: &str) -> AppResult<()> {
    system::set_private(text)
}

pub fn get_text() -> Option<String> {
    clipboard().ok()?.get_text().ok()
}

pub fn snapshot() -> Snapshot {
    Snapshot(system::save())
}

pub fn restore_now(snapshot: Snapshot) {
    system::restore(snapshot.0)
}

/// Restore after the target app has had time to read the pasted text, but only
/// if the clipboard still holds our transcript (the user may have copied since).
pub fn restore_later(snapshot: Snapshot, pasted: String) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(450));
        if get_text().as_deref() == Some(pasted.as_str()) {
            restore_now(snapshot);
        }
    });
}

#[cfg(target_os = "macos")]
mod system {
    use objc2::rc::autoreleasepool;
    use objc2::runtime::ProtocolObject;
    use objc2_app_kit::{NSPasteboard, NSPasteboardContentsOptions, NSPasteboardItem, NSPasteboardWriting};
    use objc2_foundation::{NSArray, NSData, NSString};

    use crate::error::{AppError, AppResult};

    /// Each item on the clipboard, as (type, bytes).
    pub type Saved = Vec<Vec<(String, Vec<u8>)>>;

    /// More than this isn't held in memory just to paste a sentence.
    const MAX_SAVED_BYTES: usize = 256 * 1024 * 1024;
    const TEXT: &str = "public.utf8-plain-text";
    /// The convention clipboard history apps follow (nspasteboard.org).
    pub(super) const CONCEALED: &str = "org.nspasteboard.ConcealedType";

    pub fn save() -> Option<Saved> {
        autoreleasepool(|_| save_from(&NSPasteboard::generalPasteboard()))
    }

    pub fn restore(saved: Option<Saved>) {
        // What couldn't be saved is not cleared.
        if let Some(saved) = saved {
            autoreleasepool(|_| restore_to(&NSPasteboard::generalPasteboard(), &saved));
        }
    }

    pub fn set_private(text: &str) -> AppResult<()> {
        autoreleasepool(|_| write_private(&NSPasteboard::generalPasteboard(), text))
            .then_some(())
            .ok_or_else(|| AppError::Delivery("could not copy".into()))
    }

    pub(super) fn save_from(board: &NSPasteboard) -> Option<Saved> {
        let mut saved = Saved::new();
        let mut size = 0;
        for item in board.pasteboardItems()?.iter() {
            let types = item.types();
            let mut kept = Vec::new();
            for kind in types.iter() {
                // An app that promised data and quit can't deliver it any more.
                let Some(data) = item.dataForType(&kind) else { continue };
                size += data.len();
                if size > MAX_SAVED_BYTES {
                    return None;
                }
                kept.push((kind.to_string(), data.to_vec()));
            }
            if kept.is_empty() && types.len() > 0 {
                return None;
            }
            saved.push(kept);
        }
        Some(saved)
    }

    pub(super) fn restore_to(board: &NSPasteboard, saved: &Saved) {
        board.clearContents();
        let items: Vec<_> = saved
            .iter()
            .map(|types| {
                let item = NSPasteboardItem::new();
                for (kind, bytes) in types {
                    item.setData_forType(&NSData::with_bytes(bytes), &NSString::from_str(kind));
                }
                ProtocolObject::<dyn NSPasteboardWriting>::from_retained(item)
            })
            .collect();
        if !items.is_empty() {
            board.writeObjects(&NSArray::from_retained_slice(&items));
        }
    }

    pub(super) fn write_private(board: &NSPasteboard, text: &str) -> bool {
        board.prepareForNewContentsWithOptions(NSPasteboardContentsOptions::CurrentHostOnly);
        let written = board.setString_forType(&NSString::from_str(text), &NSString::from_str(TEXT));
        board.setString_forType(&NSString::from_str(""), &NSString::from_str(CONCEALED));
        written
    }
}

#[cfg(target_os = "windows")]
mod system {
    use arboard::SetExtWindows;

    use crate::error::{AppError, AppResult};

    pub type Saved = Option<String>;

    pub fn save() -> Option<Saved> {
        Some(super::get_text())
    }

    pub fn restore(saved: Option<Saved>) {
        if let (Some(saved), Ok(mut board)) = (saved, super::clipboard()) {
            let _ = match saved {
                Some(text) => board.set_text(text),
                None => board.clear(),
            };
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
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    // A pasteboard of the test's own: the user's clipboard isn't touched.
    use objc2_app_kit::NSPasteboard;

    use super::system::{restore_to, save_from, write_private, Saved, CONCEALED};

    fn kinds(saved: &Saved) -> Vec<&str> {
        saved.iter().flatten().map(|(kind, _)| kind.as_str()).collect()
    }

    #[test]
    fn images_and_files_survive_a_paste() {
        let board = NSPasteboard::pasteboardWithUniqueName();
        let copied: Saved = vec![
            vec![("public.png".into(), vec![0x89, b'P', b'N', b'G', 0, 1, 2, 255])],
            vec![("public.file-url".into(), b"file:///tmp/report.pdf".to_vec())],
        ];
        restore_to(&board, &copied);
        let saved = save_from(&board).expect("readable");

        assert!(write_private(&board, "the words that were said"));
        let during = save_from(&board).unwrap();
        assert!(kinds(&during).contains(&CONCEALED), "{:?}", kinds(&during));
        assert!(during.iter().flatten().any(|(_, bytes)| bytes == b"the words that were said"));

        restore_to(&board, &saved);
        let after = save_from(&board).unwrap();
        for (item, original) in copied.iter().enumerate() {
            for entry in original {
                assert!(after[item].contains(entry), "{} is back, byte for byte", entry.0);
            }
        }
        assert!(!kinds(&after).contains(&CONCEALED));
    }

    #[test]
    fn an_empty_clipboard_is_left_empty() {
        let board = NSPasteboard::pasteboardWithUniqueName();
        board.clearContents();
        let saved = save_from(&board).expect("readable");
        write_private(&board, "words");
        restore_to(&board, &saved);
        assert!(save_from(&board).unwrap().is_empty());
    }
}
