# speech-fallback

A Cloudflare Worker in front of the Hams speech server (`stt.wusla.co`). While the Mac's
tunnel answers, requests pass straight through. When it is down, the Worker checks the same
bearer token and transcribes with Workers AI (`whisper-large-v3-turbo`), so the apps keep one
address. Free plan: if the daily Workers AI allowance runs out the backup answers 503 and the
apps use their on-device model.

What the backup lacks: Hams' noise gate and voice-band trim (it only lifts quiet audio, up to
+30 dB). Recordings go to Cloudflare while it is in use.

    npm test                                         # node --test, no install needed
    npx wrangler deploy
    cat ~/.config/hams-server/token | npx wrangler secret put HAMS_TOKEN

`GET /v1/hams` answers 503 (not 404) while the Mac is down, so clients don't remember
"not a Hams server" for good. Change the hostname in `wrangler.toml`.
