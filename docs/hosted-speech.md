# Hosting the speech engine

Hams can send dictations to a server instead of transcribing on the Mac. It is opt-in
(Settings → Speech → Engine → Hosted server) and the default stays "This computer".
The server can be anything that speaks the OpenAI transcription API
(`POST /v1/audio/transcriptions`, multipart): whisper.cpp's `whisper-server`,
faster-whisper-server (speaches), Groq, OpenAI. That is what lets you host *your* model,
for example a fine-tune, and have the Mac app and the benchmark use it unchanged.

## What Hams enforces

- `https://` is required. Plain `http://` is accepted only for this computer, a home or
  office network address, `*.local`, or a Tailscale address (100.64.0.0/10).
- No password inside the address, no redirects followed (a redirect could move the token).
- The token is sent as `Authorization: Bearer …` and kept in the OS keychain, never in
  settings, logs or the diagnostic report.
- Only audio is sent, and only for dictations. "Test connection" sends one second of silence.
- If the server can't be reached, Hams can fall back to the model on the Mac (setting,
  on by default). A refused token or a wrong address is never hidden by the fallback:
  those show as errors, so you see what is wrong.
- Live preview is off with a hosted engine (it would upload your voice every second).

## The Hams server (recommended)

`crates/hams-server` is the Hams speech engine as a server: it takes the recording, runs
Hams' own clean-up for quiet voices, decodes it with Whisper, drops text Whisper made up
from noise, and answers in the OpenAI shape. It also serves a test page at `/` that works
in any phone browser (no app needed).

```bash
scripts/run-speech-server.sh          # server + public https address; prints the address and token
LOCAL=1 scripts/run-speech-server.sh  # this computer only
MODEL=small scripts/run-speech-server.sh
```

Why it exists: **clients stay thin.** The Mac and Android apps ask the server
(`GET /v1/hams`) whether it is a Hams server; if so they send the recording untouched
(`hams_raw=1`, 16 kHz, no clean-up), so changes to the clean-up, the decoder, the
model or the invented-text guard reach every client without an app update. Any other
server (whisper-server, Groq, OpenAI) still gets audio cleaned up by the app.

- The token is required unless the server listens on this computer only; it refuses to
  start on another address without one (and refuses tokens under 16 characters).
- `hams-bench run --engine https://… --pipeline raw` scores exactly what a phone gets.
- The quick tunnel's address changes on every start. For a fixed one, make a named
  Cloudflare tunnel (`cloudflared tunnel login`, `tunnel create`, `tunnel route dns`).
- A laptop is a test host: it must stay awake and online. For always-on hosting, run the
  same binary on a Linux box (build `hams-server`; it needs the model file next to it:
  `HAMS_SERVER_MODEL` names an id from `stt/models.rs`, in the Hams models folder).
- Android: You → Speech engine. Privacy changes when it is on: recordings leave the
  phone. Update the Play privacy policy and Data safety form before a store release.

## Option A: your own machine over Tailscale (simplest, private)

whisper-server has no login of its own, so keep it off the public internet.

```bash
brew install whisper.cpp
whisper-server -m "$HOME/Library/Application Support/Hams/models/ggml-small.bin" \
  --host 0.0.0.0 --port 8080 --inference-path /v1/audio/transcriptions
```

Put both machines on the same Tailscale network and enter `http://100.x.y.z:8080` as the
server address (Tailscale encrypts the traffic). Leave the token empty.

## Option B: a public server

Run `whisper-server` on `127.0.0.1` and put a reverse proxy with HTTPS and a token in
front. A Caddy example (not run by me; check it against Caddy's docs before relying on it):

```
stt.example.com {
    @authed header Authorization "Bearer {env.STT_TOKEN}"
    handle @authed {
        reverse_proxy 127.0.0.1:8080
    }
    respond 401
}
```

Use a long random token (`openssl rand -hex 32`), set `STT_TOKEN` for Caddy and paste the
same value into Settings → Speech → Token. A GPU makes this much faster than a small
CPU-only VPS; measure it (below) before you pick a size.

## Test it

```bash
export HAMS_STT_TOKEN=…            # only if the server needs one
hams-bench run --corpus DIR --engine https://stt.example.com
hams-bench compare local.json server.json
```

The first request is a silence probe, so a wrong address or token stops the run before
anything is scored. The same model through the server and in the app should score the
same WER (checked on this Mac: 3.9% vs 4.0% on 116 LibriSpeech clips, no clear
difference); RTF includes the network, which is what a user waits.

## Always-on backup (free)

`workers/speech-fallback` is a Cloudflare Worker on the same hostname as the named tunnel
(`stt.wusla.co`, tunnel `hams-stt`; `scripts/run-speech-server.sh` uses it when
`~/.config/hams-server/host` exists). With the Mac on, nothing changes. With it off, the Worker
checks the token and answers from Workers AI Whisper, without the Hams engine's noise gate.
See its README.
