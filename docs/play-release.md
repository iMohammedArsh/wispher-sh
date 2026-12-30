# Google Play: release 0.0.12 (version code 13)

Bundle: not built yet. Paste the texts below into Play Console.

## Store listing

**App name**

```name
Hams - Voice Typing Keyboard
```

**Short description**

```short
Hold the space bar and talk. A voice keyboard that types for you in any app.
```

**Full description**

```full
Hams is a keyboard you can talk to. Hold the space bar, say it, and let go: your words appear where you are typing, cleaned up and punctuated.

TALK OR TYPE, IN ONE KEYBOARD
• Hold the space bar to talk. Tap it for a space.
• Switch between the mic and the letters with one tap.
• Letter keys for many scripts, and word suggestions in over 50 languages.
• Emoji key, with emoji suggested for English words as you type.
• A clipboard for what you copied, and Saved for your address, email and usual replies.

IT WRITES LIKE YOU
• My style: Hams keeps learning how you write, then Mine rewrites a message your way with the mistakes fixed.
• Pause after a sentence and tap ✨ to see it rewritten before you use it.
• Fix corrects spelling and grammar. Polite makes a message friendlier. Undo puts your words back.
• My style uses Hams cloud (no key needed, with a daily limit). Fix and Polite use Hams cloud or an AI provider you set up. Nothing is sent for rewriting until you say yes or tap.

YOUR VOICE, YOUR CHOICE
• By default your speech is turned into text on your phone, and works offline once you have signed in and downloaded a speech model.
• Optional Hams cloud (with a daily limit) or your own speech server, if you want them.
• Hams does not listen in password fields. No ads.

You need a free account: sign in with a code sent to your email, or with Google where offered. Your messages are never stored in your account. If you use My style, a short description of how you write is, so your other devices can write like you too.

Privacy policy: https://hams.wusla.co/privacy/
Contact: wuslateam@gmail.com
```

**What's new** (release notes, 500 characters at most)

```notes
• Emoji key and emoji suggestions
• Word suggestions in over 50 languages
• Clipboard for what you copied
• My style: Hams learns how you write. Tap Mine or ✨ to rewrite your way
• No AI key needed: Hams cloud can write for you (daily limit)
• Tools button and a cleaner top row
• A new look, and a weekly wrap of your writing
• Fixes for older phones and for restoring a backup
```

## Screenshots

On a phone: the letter keys in a chat, the listening screen, Mine before and after, the Tools panel, and emoji suggestions. Crop the top so the long side is at most twice the short side.

## Data safety (App content)

Top questions: the app collects user data: **yes**. All of it encrypted in transit: **yes** (note 1). Account creation: **email with a code** ("username and other authentication") and **Google** (OAuth). Account deletion link: `https://hams.wusla.co/account/delete/`.

| Data type | Collected | Shared | Processed ephemerally | Required or optional | Purposes |
|---|---|---|---|---|---|
| Personal info: Email address | yes | no | no | required | Account management; Developer communications |
| Personal info: Name | yes | no | no | optional | Account management |
| Personal info: User IDs | yes | no | no | required | Account management |
| Device or other IDs (random install ID) | yes | no | no | required | Account management; Fraud prevention and security |
| Audio: Voice or sound recordings | yes | no | yes | optional | App functionality |
| Messages: SMS or MMS | yes | no | yes | optional | App functionality; Personalization |
| Messages: Emails | yes | no | yes | optional | App functionality; Personalization |
| Messages: Other in-app messages | yes | no | yes | optional | App functionality; Personalization |
| App activity: Other user-generated content (dictionary words, My style description) | yes | no | **no** (the description is stored) | optional | App functionality; Personalization |
| App activity: Other actions (cloud words, rewrites and summaries used per day) | yes | no | no | optional | App functionality; Fraud prevention and security |

- **Why all three message types:** Hams is a keyboard, so what someone writes in a texting, mail or chat app can be what they ask it to rewrite, or what My style studies.
- **Meetings (written 2026-12-30, not released):** meeting audio is *Voice or sound recordings* and may hold other people’s voices; a transcript and voice names sent for a summary are *Other user-generated content*. Voice measures used to tell speakers apart never leave the phone, so they are not collected. Endings sends a typed sentence without a tap once switched on: covered by the message types above, still optional.
- **Why nothing is "shared":** Cloudflare and Resend work for us (service providers). An AI provider or server of the user's own is their choice, made in the app.
- **Note 1:** the one exception is a user's own server on their home network, if they type an `http://` address. Everything sent to us or an AI company is HTTPS.
- **Usage counts:** the PostHog key is empty, so nothing is collected. Before a build with a key goes out, add **App activity: App interactions** and count **Device or other IDs** for **Analytics** too, both optional.

Google's wording decides: https://support.google.com/googleplay/android-developer/answer/10787469

## Before you press "Send for review"

1. **Privacy page.** Wording for meetings, summaries and Endings was written on 2026-12-30 and is **not published**: the live page is the 2026-12-25 one. Publish it before the release, and set the effective date to that day.
2. **Data safety.** The table above.
3. **App access.** Sign-in is required, so reviewers need the test login (kept outside the repo).
4. **Foreground service permission** (microphone), if the console asks: "Keeps recording a dictation the user started when the keyboard is hidden, for example when they switch apps, and records a meeting the user started, also with the screen off. A notification shows the whole time, with Stop and Cancel for a dictation and Finish and Pause for a meeting." It asks for a short screen recording of that.
5. **Hams cloud.** While the Hams server is off, everyone shares 100 rewrites a day. Start it, or raise the limit, before testers try Mine.
6. Put the release on a testing track first.
