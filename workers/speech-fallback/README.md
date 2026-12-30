# speech-fallback

Also the door to **Hams cloud speech** (`src/cloud.js`): a request that carries a Hams
sign-in instead of the server token is checked with the account server (service binding),
limited per day (per account, smaller on its first day, and a total for the Mac), copied into a clean WAV and sent on with the Worker's own `HAMS_TOKEN`. The sign-in is never
forwarded, the counts (account id, day, seconds) are the only thing stored, and no audio
or text is saved or logged. First deployment and local testing: `docs/cloud-speech-plan.md`.

**Word limits** (`src/words.js`): what people see is the words Hams cloud speech writes from their voice,
in a **5-hour session** and a **week**, like Claude's usage meters. The Worker counts the words of each
transcript it passes back (never storing them) and adds them to both windows; a full window answers a
recording with 429 and when more comes. `GET /v1/usage` (sign-in only) gives `{plan, session, week}`
as `{used, limit, resets_at}` for the apps' meters. The amounts are per plan in `wrangler.toml`
(`FREE_WORDS_PER_5H`, `FREE_WORDS_PER_WEEK`, `NEW_USER_WORDS_PER_5H`): change one, redeploy, no app
release. Only numbers are stored (`windows`: account, window, start, words); the daily cron deletes
ended windows. Polishes and rewrites add no words; they keep their daily request cap.

**Testing reset**: accounts listed in the `RESET_ACCOUNTS` secret (account ids, commas) get
`can_reset` in `GET /v1/usage` and may `POST /v1/usage/reset` to empty their own meters; the apps
show a button only then. The daily totals for everyone together stay.

**Hams cloud polish** (`src/polish.js`) is the same door for text: `POST /v1/chat/completions` with a
sign-in. Exactly one system and one user message in (128 KB, 8,000 and 12,000 characters at most);
the Worker picks the model, temperature and answer length and returns only the answer's text.
Limits per account per day, a total for the Mac, and a separate small share of the Cloudflare
allowance (`POLISH_BACKUP_PER_DAY`, a guess to be measured). `CLOUD_POLISH = "off"` and redeploy
turns it off for everyone. Only counts are stored (`<account>:polish`, `*mac-polish`,
`*polish-backup` in the `usage` table); no text is saved or logged.
The Mac gets 2.5 s to answer and, after a failure, isn't asked again for a minute. A request with
`x-hams-task: summary` (a meeting or note summary, up to 24,000 characters) skips the Mac and goes
straight to the backup model, with its own limits (`SUMMARY_PER_DAY`, `NEW_USER_SUMMARY_PER_DAY`,
`SUMMARY_TOTAL_PER_DAY`). Cloudflare has a
spare model for when the first is retired or fails (error 5028).

A Cloudflare Worker in front of the Hams speech server (`stt.wusla.co`). While the Mac's
tunnel answers, requests pass straight through. When it is down, the Worker checks the same
bearer token and transcribes with Workers AI (`whisper-large-v3-turbo`), so the apps keep one
address. Free plan: if the daily Workers AI allowance runs out the backup answers 503 and the
apps use their on-device model.

What the backup lacks: Hams' noise gate and voice-band trim (it only lifts quiet audio, up to
+30 dB). Recordings go to Cloudflare while it is in use.

    npm test                                         # node --test, no install needed
    npm run deploy                                   # applies the D1 migration, then deploys
    cat ~/.config/hams-server/token | npx wrangler secret put HAMS_TOKEN

`GET /v1/hams` answers 503 (not 404) while the Mac is down, so clients don't remember
"not a Hams server" for good. Change the hostname in `wrangler.toml`.
