# Windows

State on 2026-12-22: the code compiles and unit tests pass on GitHub's Windows machines. **Nobody has
used Hams on a real Windows PC yet.** No public release before the checklist below has passed.

## How it works

- `src-tauri/src/platform/windows/`: keyboard hook (`hotkeys.rs`), paste, focus, microphone privacy
  switch (`mod.rs`), UI Automation for password boxes, selected text and field read-back
  (`accessibility.rs`), clipboard save and restore of every memory-backed format (`clipboard.rs`).
- The hook is reinstalled every 30 s: Windows removes a slow one without saying.
- Windows silently drops keys sent to an app running as administrator, so `refuses_input` checks
  first and leaves the text copied.
- Speech: `cmake/windows-cpu.cmake` (set in `.cargo/config.toml`) builds whisper.cpp for AVX2 on any
  build machine; `WhisperEngine` checks the processor before loading. Don't use `SOURCE_DATE_EPOCH`
  for this: it turns AVX2 off. The same file restores `/O2`, which the `cmake` crate drops on
  Visual Studio builds (a sentence took 82 s on CI without it). After editing it, `cargo clean`.
- Models are in `%LOCALAPPDATA%\com.wusla.hams\models`; the program is in `%LOCALAPPDATA%\Hams`.

## Testing

CI jobs: `windows` (quick), `windows-desktop` (`desktop_` tests against a real window),
`windows-speech` (Windows' own voice through Whisper), `windows-installer` (build, install, start,
screenshot, uninstall; the artifact is the unsigned test build).

To type-check the Windows module on a Mac: a throwaway crate that pulls in `platform/windows/` with
`#[path]` and runs `cargo check --target x86_64-pc-windows-msvc`. The whole workspace can't be
cross-checked (whisper, SQLite and ring need the MSVC SDK).

## Real-PC checklist (required before release)

- [ ] Paste into Notepad, Word, Outlook, Chrome, Edge, Teams, WhatsApp, VS Code, Windows Terminal
- [ ] An app run as administrator: the text is copied and Hams says why
- [ ] Password boxes (a browser, an app, the lock screen): the mic doesn't open
- [ ] Selected text rewrite in Word, Chrome and VS Code; learning from an edit
- [ ] A copied picture and copied files are still on the clipboard after a dictation
- [ ] Shortcut: hold, double-tap, Right Ctrl alone; after sleep, the lock screen and an hour idle
- [ ] An AltGr keyboard (German, Arabic)
- [ ] Built-in mic, a Bluetooth headset, the microphone privacy switch off
- [ ] Overlay at 100%, 150%, 200% and on two screens; tray icon on light and dark taskbars
- [ ] Open at login, closing the window, second launch
- [ ] How long a 10-second dictation takes with each model on an ordinary laptop
- [ ] Windows 10 22H2 and Windows 11
- [ ] A clean PC with no developer tools: Hams starts without asking for the Visual C++ runtime

## Not done

- Microsoft Store package (needs the Partner Center name and publisher ID), and with it: our
  updater off and Windows' startup task in the Store build. Until then there is no auto-update.
- Call audio for meetings, graphics-card speed-up, Windows on ARM.
