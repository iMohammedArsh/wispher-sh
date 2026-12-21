# Plan: Hams cloud speech, on free plans

Status: **both servers and the website are live** (2026-11-30). The apps are not released yet.
What is left is under "Go live" at the end.

## Goal

A signed-in user can dictate right away: no token to type, no model to download.
It must cost nothing in service fees.

## What the user sees

Setup asks once, and Settings can change it later:

| Choice | What happens |
|---|---|
| **Start now** (Hams cloud) | No download. Needs internet. Voice goes to the Hams server. |
| **Private and offline** | Downloads the model once (57 MB on most phones). Voice stays on the device. |

A cloud user can download the model at any time and get a backup for free.

## How a dictation travels

1. The app sends the audio and the user's sign-in to `https://stt.wusla.co`.
2. The speech Worker checks the sign-in with the account server and the daily limits.
3. The Worker swaps the sign-in for the server token and forwards to the Mac.
4. Mac unreachable: Cloudflare Workers AI transcribes.
5. Both unavailable: the device model, if downloaded. Otherwise a clear message with a
   "Download offline model" button.

## Rules

- The server token stays in the Worker and on the Mac. It is never in an app or the repo.
- The app sends the sign-in only to `https://stt.wusla.co`, never to an address the
  user typed. The Worker never forwards it to the Mac.
- Audio and text are not saved or logged.
- The account server still receives nothing the user says.
- Typing your own server and token keeps working as it does today.

## Limits (starting values, easy to change)

- Per user, what people see (`workers/speech-fallback/src/words.js`): words Hams cloud writes from their voice, in a 5-hour session and a week, like Claude's usage meters. Free plan 3,000 / 5 h and 25,000 / week; 500 in the session on the first day. Amounts are `FREE_WORDS_PER_5H`, `FREE_WORDS_PER_WEEK`, `NEW_USER_WORDS_PER_5H` (one prefix per plan) in `wrangler.toml`: edit, redeploy, no app release. A full window answers 429 with when more comes; `GET /v1/usage` gives the numbers to the apps' meters (Settings on the Mac, You and Home on the phone, a note in the keyboard's bar when under a tenth is left).
- Per user, only a guard against long silence: `USER_SECONDS_PER_DAY` 3600 seconds of audio a day.
- Everyone together on the Cloudflare backup: stop at the free daily allowance.
- Counts live in the speech Worker's own D1 database: (user id, day, seconds) deleted after a day, and (user id, window, start, words) in `windows`, deleted when the window has ended. Numbers only, never the words.
- Only Hams cloud counts. Speech on the device, a person's own server and their own AI key are unlimited and never counted. Polish and rewrites add no words (they keep `POLISH_PER_DAY`).
- One switch turns cloud speech off for everyone.

## Cost

Stay on the free plans and do not upgrade: past a limit, requests fail instead of billing.

| Service | Free limit | When it runs out |
|---|---|---|
| Cloudflare Workers | 100,000 requests a day, 10 ms CPU each | Requests fail |
| Workers AI (backup) | 10,000 neurons a day, about 214 minutes of audio | Backup stops until 00:00 UTC |
| D1 database | 100,000 rows written a day | Queries fail |
| Cloudflare Tunnel | Free | |
| Resend (sign-in email) | 100 emails a day, 3,000 a month | No more codes that day |

Not free: the Mac's electricity and internet, and renewing `wusla.co`.

Sources, checked 2026-11-30:
[Workers AI pricing](https://developers.cloudflare.com/workers-ai/platform/pricing/),
[Workers limits](https://developers.cloudflare.com/workers/platform/limits),
[D1 pricing](https://developers.cloudflare.com/d1/platform/pricing/),
[Resend sending limits](https://resend.com/docs/knowledge-base/resend-sending-limits).

## Known limits

- The Mac server transcribes one recording at a time; others wait. Load has not been measured.
- The Mac must stay awake and online, or everything goes to the 214-minute backup.
- CPU time, measured live on 2026-11-30 after switching to the built-in base64 encoder: 6 ms
  for a 25 s cloud request through the Mac; on the Cloudflare backup 6 ms for a 3.5 s clip,
  33 to 36 ms for 25 s and 60 ms for 25 s of quiet speech. The free plan's limit is 10 ms.
  All requests succeeded, but long ones on the backup may be refused under real use.
  The account is on the Workers Free plan. Measured next on temporary Workers (then deleted):
  sending binary instead of base64 made no clear difference; the volume step was the cost.
  Judging the level from a sample of the recording took a 25 s clip from 28 to 8 ms median
  (quiet speech 49 to 37 ms), for that step plus unpacking and encoding.
  Deployed the same day (version 9184d56a). Live on the backup: 25 s clips 19 to 33 ms, quiet
  72 ms, short clips 5 to 15 ms; through the Mac 6 ms. All succeeded. Left as it is: a refused
  request looks like an unavailable server, so the apps use the device model if downloaded.

## What was built

- `workers/speech-fallback`: sign-in check, limits (word windows, `USER_SECONDS_PER_DAY` 3600,
  `BACKUP_SECONDS_PER_DAY` 12000), off switch (`CLOUD_SPEECH`), counts in D1 `hams-speech`.
- `workers/accounts`: `GET /v1/session`, read-only.
- Engine: `SpeechEngine::Cloud`; the phone's `set_cloud_speech` and `speech_ready`.
- Android and Mac: the choice at setup and in settings; no forced download in cloud mode
  or with a typed server.
- Privacy pages, deletion page and website wording.

## Test it locally

1. `HAMS_SERVER_TOKEN=local-test-token-0123456789 cargo run -p hams-server -- --listen 127.0.0.1:8790`
2. In `workers/accounts`: `npx wrangler dev --port 8788 --var ENV:dev --var REVIEW_EMAIL:reviewer@example.com --var REVIEW_CODE:424242`
3. Copy `workers/speech-fallback/wrangler.toml` outside the repo, remove `routes` and `[ai]`,
   point `main` at `src/index.js`, add `HAMS_TOKEN` to `[vars]`. Apply the D1 migration with
   `--local`, then `wrangler dev -c <copy> --port 8789 --local-upstream 127.0.0.1:8790 --upstream-protocol http`.
   Keep `--local-upstream`: without it the Worker calls the live server.
4. On the emulator: `./gradlew connectedDebugAndroidTest -Pandroid.testInstrumentationRunnerArguments.hamsCloudTest=1`.
   Debug builds also read `files/account-server` and `files/cloud-server`; on the Mac use
   `HAMS_API_URL` and `HAMS_CLOUD_URL`.

## Go live

In this order. Steps 1 to 5 were done on 2026-11-30; 6 and 7 were not.

1. `cd workers/speech-fallback && npx wrangler d1 create hams-speech`; put the id in
   `wrangler.toml`.
2. Make sure the Worker has the Mac's token:
   `cat ~/.config/hams-server/token | npx wrangler secret put HAMS_TOKEN`.
3. `cd ../accounts && npm run deploy`, then `cd ../speech-fallback && npm run deploy`.
4. Test with a real account while the Mac server is on, then off (the Cloudflare backup).
   Check CPU time in the Cloudflare dashboard: the free plan allows 10 ms a request.
5. Set the privacy pages' "Effective" date, then `npm run site:deploy`.
6. Play Console → Data safety: voice recordings and other user-generated content (the
   dictionary words), collected, optional, processed ephemerally, for app functionality.
7. Release: Android with a version code above the last one uploaded; Mac above 0.3.0.

To switch cloud speech off for everyone: set `CLOUD_SPEECH = "off"` and deploy.
