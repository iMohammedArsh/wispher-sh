# Hams accounts

The account server at `api.wusla.co`: sign-in and the account record, nothing else.

**Rule: nothing a user says or types ever reaches this Worker.** It holds email, name, plan,
signed-in devices (platform, device name, app version, times) and the product-news choice.
No audio, dictations, history, words, snippets or settings. The one thing that comes from what
a person writes is their **writing-style guide** (`style.ts`): a few sentences such as "writes
short, relaxed messages", plus plain counts, written on a device after they said yes and kept so
the style follows them to their other devices. The messages themselves stay on the device.

## Run it

```bash
npm install
cp .dev.vars.example .dev.vars    # ENV=dev prints sign-in codes in the terminal
npm run dev                       # http://127.0.0.1:8788, local database
npm test && npm run check
```

## API

| Request | Does |
|---|---|
| `POST /v1/auth/email/start {email}` | emails a 6-digit code (10 minutes, 5 tries) |
| `POST /v1/auth/email/verify {email, code, device}` | → `{session_token, account}` |
| `POST /v1/auth/google {id_token, nonce, device}` | Android |
| `POST /v1/auth/google {code, code_verifier, redirect_uri, device}` | desktop (loopback + PKCE) |
| `POST /v1/auth/signout` | ends this session |
| `GET` / `PATCH {name}` / `DELETE /v1/me` | read, rename, delete the account |
| `GET /v1/session` | → `{user_id, plan, created_at}`; the speech Worker asks this. Reads only, refuses browser sessions |
| `PUT /v1/me/email-prefs {news}` | product news on or off |
| `GET` / `PUT {guide, stats, studied_at}` / `DELETE /v1/me/style` | the writing-style guide (≤ 1,000 characters of plain text, ≤ 2,000 of counts); apps only, not browser sessions; 60 calls an hour. Goes with the account when it is deleted |
| `DELETE /v1/sessions/:id` | signs out another device |
| `GET /v1/rules?schema=1` | the newest signed writing rules (no sign-in; `ETag`, 304). Publish with `scripts/publish-rules.sh` |
| `GET` / `POST /unsubscribe?t=` | signed link from news emails |

`device` is `{id, platform, name, app_version}`. Authenticated calls send
`Authorization: Bearer <session_token>` (and may send `x-hams-version`). Errors are
`{error:{message}}`. **Only 401 means "signed out"**; apps must not sign out on anything else.

## Security rules

Each has a test in `test/security.test.ts`; keep them.

- Every sign-in to an existing account sends an email and shows in the device list,
  whatever the client says its platform or device id is.
- Browser (`web`) sessions last one hour and can't use cloud speech.
- `DELETE /v1/me` needs a sign-in under 10 minutes old (403 otherwise).
- Limits (`signin.ts`, `limits.ts`): per network (IPv4, or IPv6 /64 and /48), per mailbox
  (`+tags` and Gmail dots ignored), and daily caps on wrong guesses. `EMAIL_DAILY_MAX`
  caps all sign-in email; keep it under the email plan's limit.
- A Google ID token signs in once. Plain http is refused.

## First deployment

1. `npx wrangler login`
2. `npx wrangler d1 create hams-accounts`, then put the printed id in `wrangler.toml`.
3. DNS (Cloudflare, wusla.co): a proxied record for `api` (for example `AAAA api 100::`), so
   the route has something to match.
4. [Resend](https://resend.com): add the domain `wusla.co` and create the DNS records it
   shows (SPF, DKIM), plus a DMARC record. Create an API key.
5. Secrets (the first two are new random values; keep `UNSUBSCRIBE_KEY`, news sending needs it):
   ```bash
   openssl rand -base64 48 | npx wrangler secret put CODE_PEPPER
   openssl rand -base64 48 | npx wrangler secret put UNSUBSCRIBE_KEY
   npx wrangler secret put RESEND_API_KEY
   ```
6. Google sign-in (optional; off while the ids are empty). In Google Cloud, set up the OAuth
   consent screen (scopes `openid email profile`) and create:
   - a **Web** client → `GOOGLE_WEB_CLIENT_ID` (Android asks for tokens for this id);
   - a **Desktop** client → `GOOGLE_DESKTOP_CLIENT_ID`, secret via
     `npx wrangler secret put GOOGLE_CLIENT_SECRET`;
   - **Android** clients for `com.wusla.hams` with the SHA-1 of the Play app-signing key, the
     upload key and the debug key.
7. `npm run deploy` (applies migrations, then deploys).

Never set `ENV=dev` on the deployed Worker: it would log sign-in codes.

## App store reviewer login

Reviewers must be able to sign in, and can't read a code we email. Setting the secrets
`REVIEW_EMAIL` (an address nobody uses) and `REVIEW_CODE` (6 digits) lets that one address
sign in with that code; it is never sent email. At most 20 tries an hour. The reviewer can only delete that account within 10 minutes of signing in, like anyone. Never put either
value in this repository. `npx wrangler secret delete REVIEW_CODE` turns it off.

## Product news

Sign-in, security, and terms or pricing emails go to everyone. Product news goes only to
people who asked, with an unsubscribe link:

```bash
UNSUBSCRIBE_KEY=… RESEND_API_KEY=… npm run send-news -- --subject "…" --file news.txt         # count only
UNSUBSCRIBE_KEY=… RESEND_API_KEY=… npm run send-news -- --subject "…" --file news.txt --send
```

`--html news/x.html` adds a designed version (put `{{unsubscribe}}` where the link goes), and
`--to you@example.com` sends one test copy to that address only. Emails live in `news/`.
Announce a feature only once the release that has it is published.

```bash
RESEND_API_KEY=… npm run send-news -- --subject "…" --file news/x.txt --html news/x.html --to you@example.com
```
