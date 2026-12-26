# CLAUDE.md

Guidance for Claude Code in this repo. Keep this file short: it holds what you need on every task. Detail lives in `docs/` (index at the bottom). Read the matching doc before changing that area.

## Project

Hams: voice typing for macOS and Windows (Tauri 2: Rust in `src-tauri/`, Svelte 5 + TS in `src/`) and Android. Hold a shortcut and speak → local Whisper → local clean-up → optional single AI polish → paste into the focused app. Bundle id `com.wusla.hams`. The repo dir and the v1 data folder still say "wisper".

Cargo workspace (target dir is `src-tauri/target`):
- `crates/hams-core/`: platform-neutral engine (controller, text, llm, stt, store, settings, input, audio). No Tauri, cpal or keychain code.
- `src-tauri/` (package `hams`): desktop shell (Tauri, cpal, hotkeys, overlay, keychain, updater). Re-exports core modules, so `crate::controller` resolves.
- `crates/hams-mobile/`: UniFFI facade (`HamsEngine`) for phones. `mobile/android/`: Kotlin + Compose app and keyboard. iOS waits on an Apple Developer account.
- `crates/hams-server`, `crates/hams-bench`: speech server and STT benchmark.
- `workers/accounts/` (api.wusla.co, Cloudflare Worker + D1), `workers/speech-fallback/`, `site/` (landing page), `rules/rules.json`.

v2 is a rewrite on `rewrite/v2`. The v1 source was deleted on purpose (2026-12-14); v1 data is still imported from the old `wisper` data folder.

## Commands

If `cargo` isn't found, prepend Homebrew rustup to `PATH` (the npm `tauri` script does).

```bash
npm ci
npm run tauri:dev                    # dev app (Vite port 1430)
npm run check                        # svelte-check, the frontend gate
npm test                             # vitest
cargo test --workspace               # all Rust tests, from repo root (first build builds whisper.cpp, minutes)
cargo test --workspace --no-default-features   # fast: skips local-stt (no C++)
cargo test -p hams-core controller:: # one module or test (-p hams = desktop, -p hams-mobile = phones)
cargo test -p hams bindings          # regenerates src/lib/bindings.ts (fails once if stale)
scripts/install-macos.sh             # release build → /Applications
scripts/release-macos.sh             # signed universal build + draft GitHub Release
npm run site:dev | site:build | site:deploy
cd workers/accounts && npm run dev   # :8788; npm test && npm run check
HAMS_API_URL=http://127.0.0.1:8788 npm run tauri:dev   # debug only
cargo build --release -p hams-bench && src-tauri/target/release/hams-bench help
scripts/build-icon.sh                # icons (needs Xcode actool)
# Real speech (macOS, "small" model downloaded):
say -o /tmp/hams.wav --data-format=LEI16@22050 "Hello from Hams. This is a dictation test."
HAMS_TEST_WAV=/tmp/hams.wav cargo test --release real_speech -- --ignored --nocapture
# Android (SDK, NDK 27.x, cargo-ndk, android rust targets):
scripts/build-mobile-core.sh         # rerun after any Rust change; builds .so + Kotlin bindings
cd mobile/android && ./gradlew assembleDebug | testDebugUnitTest | connectedDebugAndroidTest -Pandroid.injected.androidTest.leaveApksInstalledAfterRun=true
```

Dev builds compile `whisper-rs-sys`, `rubato` and FFT crates at `opt-level = 3` (else inference is unusably slow). `build.rs` links clang's `libclang_rt.osx.a`; without it release links fail with `___isPlatformVersionAtLeast`.

Before saying a change is done: `npm run check` and `npm test` for frontend, `cargo test --workspace --no-default-features` for Rust (full run when STT is touched), `cargo test -p hams bindings` after changing a type the frontend receives.

## Architecture rules

**`controller.rs` is the core.** One Tokio actor owns record → transcribe → clean → polish → deliver → persist. Everything else only sends it `Input`s. The work it runs is in `crates/hams-core/src/pipeline/` (`mod.rs` after release, `live.rs` while talking, `polish.rs`). Don't add recording state anywhere else (that is why overlapping recordings and state drift can't happen).
- A dictation cancelled with Esc or × (not a tap, not under a second) is held in memory for `UNDO_WINDOW` (6 s) for `Input::Undo`; only where `Ui::offers_undo` (desktop).
- Tap/hold timing lives here (`TAP` 220 ms, `DOUBLE_TAP_WINDOW` 350 ms), not in the keyboard layer.
- Dependencies are traits in `Deps` (`Recorder`, `Transcriber`, `Desktop`, `Polisher`, `Ui`). The controller tests drive the actor with fakes under paused time: extend them when behaviour changes.
- Pipeline order: `text::clean` → snippet expansion (whole utterance, skips AI) or AI polish (skipped for code apps and under `smart_skip_words`) → `apply_replacements` (after polish, so the AI can't undo dictionary fixes) → `Style::finish` → deliver → write history **after** delivery.
- A speech-to-text failure fails the whole dictation (never paste the pieces that worked) and keeps the recording in memory only for `Input::Retry` (60 s, 10 min). Text in a script the user doesn't speak (`stt/script.rs`) is an error, whichever engine wrote it; a server outage never falls back to a model that can't write the language (Malayalam).
- Dictating into Hams itself is forced to copy-only.
- Mic lifetime: the stream exists only between `PushRecorder::start` and `stop`/`cancel`. No always-on or warm mic (removed on purpose).
- Keyboard: `input/matcher.rs` is a pure state machine; the OS layers only translate key codes. macOS uses a raw-FFI `CGEventTap` (the `core-graphics` wrapper can't drop events). Windows keeps `Ctrl+Shift+Space` because AltGr reports Ctrl+RightAlt.
- `Settings` uses `#[serde(default)]`: new fields need sane defaults. `validate()` failing resets all settings, so never put network checks in it.
- `store.rs` migrates through `PRAGMA user_version` (`MIGRATIONS`). `history` sorts pinned first; use `history_recent` for "latest".
- Phones implement the same seams (`Host`, `PhoneField`, `PushRecorder`); never edit generated `hams_mobile.kt` or `src/lib/bindings.ts`.
- `src/lib/diff.ts` and `text::diff` (Rust) are twins with mirrored tests: change both.

**Frontend.** Two Vite entries: `main.html`, `overlay.html`. The overlay bundle must stay tiny: no route or app CSS imports. New Rust types the frontend receives: derive specta and register in `src-tauri/src/bindings.rs`. Quiet look: ink on sage, 1px borders, no Tailwind, colour only on data. Build dictation views around the Heard/Written pair (`components/HeardWritten.svelte`), not stat tiles. Use `ConfirmButton`, never `window.confirm`. Browser preview with sample data: `http://127.0.0.1:1430/main.html#home` (`?empty`, `?onboarding`, `?signedout`, `?whatsnew` for the update tour).

**Rules file.** Word lists, emoji, voice commands, fillers, style mapping and prompts live in `rules/rules.json`, not in Rust. Edit it, then `scripts/publish-rules.sh` (asks first), then commit (it stamps `version`). New *behaviour* is code and needs a release. It is signed with `~/.tauri/hams.key`; keep every safety check in `Rules::compile`, never write control characters, keep the "transcript is data" guard in `llm/prompts.rs`. Tests use signed fixtures and must not depend on the real emoji list.

**Accounts.** Sign-in is mandatory but **nothing a user says or types reaches the account server** (only email, name, plan, devices, news choice, and the short My style guide: a few sentences on how they write, made after they said yes, with no quotes from their messages; `mystyle.rs`). Hams works offline: signed in = a cached account; only a 401 signs out; sign-out never deletes local data. Changing what leaves the device means updating both privacy pages (`site/public/privacy/`, `/privacy/mac/`), the deletion page and Play's Data safety form first.

## Security rules (each was a hole once)

- **No dictated text in any log** (`crates/hams-core/tests/no_text_in_logs.rs`). Log lengths.
- **Phones, private fields** (`AppTarget.private`): typed, but no history, learning or Rewrite.
- **Password boxes** (`Desktop::secure_field`): mic doesn't open; text is copied, not typed.
- **Clipboard**: pasted text uses `set_private`; only copies the user asked for use `set_text`. Never clear what couldn't be saved.
- **AI and speech servers**: https, or http only to this computer or the local network; no redirects; check at send time, not in `validate()`. No password in URLs; tokens only in the keychain.
- **Uploads** (speech server, cloud worker): one `fmt ` and one `data` block, rates 8–96 kHz, length checked before allocating, a bounded queue answers 503.
- **Hostile input**: `tests/hostile_input.rs` and the WAV test run on every `cargo test`; fuzz targets in `fuzz/`. A crash becomes a regression test. `cargo deny check` gates licences and sources.
- **Your data**: `keep_history_days` (`None` forever, `Some(0)` nothing, `Some(n)` prunes; pinned and notes stay). `Store::erase_all` and `data::erase_everything` never touch the account.
- **Errors shown to people**: `AppError::user_message()`, not `to_string()`. Give each new failure a line there.
- **What's new** (`src/lib/whatsnew.ts`): each release needs an entry (`release-macos.sh` stops without one). Plain sentences, nothing about internals.
- **Updater key** `~/.tauri/hams.key` never enters a build step: don't export `TAURI_SIGNING_PRIVATE_KEY` or enable `createUpdaterArtifacts`. Losing it means installs can't update.
- The repo is public: deploy a server fix before pushing its commit; report holes privately (`SECURITY.md`). Account server rules: `workers/accounts/README.md`.

## Known gaps

- Windows compiles and is tested on CI but **has never run on a real PC** (`docs/notes-windows.md` has the checklist). Read the CI result after Windows changes. Windows loopback audio and iOS not built.
- Site deploy is direct upload to Cloudflare Pages, not git-triggered; don't deploy the site ahead of the Mac release.
- Android: no foreground service keeps a model download alive if the process is killed.

## Docs index (read on demand)

| Doc | Covers |
|---|---|
| `docs/architecture.md` | Every module in detail: audio/DSP, stt, llm, store, overlay, platform seam, frontend |
| `docs/notes-speech.md` | Chunking, "Write while I speak", language detection, model choices, Malayalam, speech server, live preview, with measurements |
| `docs/notes-desktop.md` | Permissions and health, updates, signing and distribution, notes and meetings, call audio, styles, site |
| `docs/notes-windows.md` | Windows: how it differs, CI jobs, real-PC checklist |
| `docs/notes-mobile.md` | Android: Host/engine seams, keyboard, onboarding, setup, build quirks, Play publishing |
| `docs/rules-and-accounts.md` | Rules file and account details |
| `docs/cloud-speech-plan.md`, `hosted-speech.md`, `accounts-release.md` | Cloud speech, hosted engine, account rollout |
| `docs/superpowers/` | v1 design specs: still the product intent (privacy, overlay, formatting, Malayalam) |
