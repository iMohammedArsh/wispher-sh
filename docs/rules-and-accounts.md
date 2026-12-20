# Rules file and accounts (full detail)

Moved out of CLAUDE.md verbatim.

## Rules file (text changes without an app update)

`rules/rules.json` holds the lists and texts that decide how Hams writes: emoji names, voice-command phrases, fillers, word corrections for everyone, invented subtitle phrases, which apps get which style, and the style and AI prompts. It is compiled into every app (`hams-core/src/rules.rs`), the site's `clean.ts` reads it, and `scripts/publish-rules.sh` sends it to installed apps (`GET api.wusla.co/v1/rules`; desktop, phones and `hams-server` check 5 s after launch and every 6 h, no restart needed).
- **To change a word list or prompt, edit that file.** Don't put such tables back into Rust. New *behaviour* is still code and needs a release (Play forbids downloading code; this file is data).
- Publish: `scripts/publish-rules.sh` (asks first), then commit the file: it stamps the new `version`. `--local` targets the dev Worker. Roll back by publishing the older content again.
- Safety, keep all of it: the file is signed with the updater key `~/.tauri/hams.key` and checked on download and again from the cache; limits in `Rules::compile`; phrases are escaped, never used as patterns; only a higher `version` is used; the "transcript is data" guard stays in `llm/prompts.rs`; the request carries no token or id (both privacy pages say so).
- `schema` changes only if a field's *meaning* changes; adding fields is safe (older apps ignore them), but an older app does nothing with them.
- A dev build pointed at a local Worker caches what it downloads in the real database, and a higher version there wins over production until production passes it. Test with `cargo test -p hams-core published_rules -- --ignored` (in memory) where you can.
- Tests use signed fixtures (`src/rules/fixtures/`, throwaway key); they must not depend on which emoji the real file has.

## Accounts (mandatory sign-in)

- **Nothing a user says or types reaches the account server.** It holds email, name, plan (`free`; Pro will sell extra features, not a word limit), signed-in devices and the product-news choice. No audio, dictations, history, words, snippets, settings or keys, and no sync. Anything that changes this changes both privacy pages (`site/public/privacy/`, `/privacy/mac/`), the web deletion page and Play's Data safety form first.
- Engine: `hams-core/src/account.rs` (`AccountState`). Session token in the `SecretStore` under `hams-session` (never read at startup, so macOS doesn't ask for the login password), cached account in kv `account`, install id in kv `device_id`. "Signed in" means there is a cached account, so **Hams works offline**. Only a 401 signs a device out; a network failure or server error never does, and sign-out never deletes local data. Sign-out works offline; account deletion clears the device only if the server confirmed it.
- The gate is in the controller (`Deps.access`, checked in `Actor::start`): signed out, no mic opens, the status says "Sign in to Hams to dictate" and `Ui::sign_in_needed` shows the window. It protects no data, so someone building from source can remove it.
- Sign-in is a 6-digit email code or Google (desktop: PKCE with a one-shot 127.0.0.1 listener, `src-tauri/src/google.rs`; Android: Credential Manager ID token with a nonce, `core/GoogleSignIn.kt`). Google is hidden while `GOOGLE_DESKTOP_CLIENT_ID` / `GOOGLE_WEB_CLIENT_ID` in `account.rs` are empty. `credentials` 1.5.0 and `googleid` 1.1.1 are pinned: newer ones need a newer Kotlin.
- UI: `routes/SignIn.svelte`, `routes/AccountSettings.svelte`; Android `ui/screens/SignInScreen.kt`, `AccountScreen.kt`, and the keyboard pad's "Tap to sign in". Hams has no letter keys, so the Android sign-in screen offers a keyboard switch when Hams is the current one. Browser preview: `main.html?signedout`, code 123456.
- Instrumented Android tests cache an account in their own test database (`signedInEngine`), there is no test hook in the build.
- Hams cloud speech (opt-in; `SpeechEngine::Cloud`, `stt/routed.rs`, `workers/speech-fallback/src/cloud.js`): the user's session token is the key to Hams' speech server. Rules: the app sends it only to `CLOUD_URL` (debug builds: `HAMS_CLOUD_URL` / `files/cloud-server`, local addresses only); the Worker never forwards it; the server token is never in an app. Only usage seconds are stored. The device model is the backup if downloaded. Default stays on-device. Steps and local test: `docs/cloud-speech-plan.md`.

### Writing-style guide (My style, 2026-12-20)
The one thing the account server holds that comes from what a person wrote: a short description of how they write (`style_profiles`: `guide` ≤ 1,000 characters of plain text, `stats` ≤ 2,000 characters of counts, `studied_at`, `updated_at`; migration `0003_style.sql`). It is written on a device after the person said yes, so that their other devices can write like them. The messages it was made from never leave the device except, with that yes, about 40 of them (addresses, links and long numbers hidden) to the person's own AI. Routes: `GET`/`PUT`/`DELETE /v1/me/style`, apps only (browser sessions get 403), 60 calls an hour, deleted with the account. Client: `AccountState::style_*` and `mystyle::sync` in `hams-core`. Privacy pages, the deletion page and Play's Data safety form must keep saying this.

**Your words** (the top words this week and this month, and "new this week") are counted on the device from the kept messages (`mystyle::word_insights`, shown on both My style screens). They are not part of `StyleProfile`, so they are never studied, synced or sent anywhere; keep them out of it. Forget removes the messages and so the words. The `stats` on the account are the ones from the last study; the screens show live ones.

