# Google Play: release 0.0.11 (version code 12)

Bundle: `~/Desktop/Hams-android-0.0.11.aab` (built 2026-12-17, signed with the upload key). Paste the texts below into Play Console.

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
• Switch between the mic and the letters with one tap, so you don't need a second keyboard for passwords, names or numbers.
• Letter keys for many scripts, including English, Hindi, Malayalam, Tamil, Arabic and Urdu.

FIX IT WITH ONE TAP
• Fix corrects spelling and grammar. Polite makes a message friendlier. Both work on what you typed or said, and Undo puts it back.
• Edit by voice: select text, hold, and say "make it shorter".
• These three use an AI provider that you set up with your own key. Talking, typing and Saved work without one.

SAVE YOURSELF THE TYPING
• Saved puts in your address, email or usual replies.
• Teach Hams your names and words so it spells them right.

YOUR VOICE, YOUR CHOICE
• By default your speech is turned into text on your phone, and works offline once you have signed in and downloaded a speech model.
• Optional Hams cloud (with a daily limit) or your own speech server, if you want them.
• Hams does not listen in password fields. No ads.

You need a free account: sign in with a code sent to your email, or with Google where offered. What you say and type is never stored in your account.

Privacy policy: https://hams.wusla.co/privacy/
Contact: wuslateam@gmail.com
```

**What's new** (release notes)

```notes
A new keyboard:
• Type with letters, numbers and your own script without switching keyboards
• English typing fixes spelling and adds missing spaces
• Hold the space bar to talk
• Fix and Polite clean up what you wrote in one tap (needs your own AI key)
• Saved puts in your snippets
• Spoken times are written as numbers
```

## Screenshots

Take four on a phone: the letter keys in a chat, the listening screen, Fix before and after, and Saved. Play refuses a picture whose long side is more than twice its short side, which most phone screenshots are: crop the top before uploading.

## Before you press "Send for review"

1. **Privacy page.** Check the live page has the Fix and Polite wording (deployed 2026-12-17).
2. **Data safety** (App content). Make sure the form declares the following (Google's wording decides):

   | Data type | Collected | Required? | Ephemeral | Why |
   |---|---|---|---|---|
   | Email address | yes | required | no | account, emails the user asked for |
   | Name | yes | optional | no | account |
   | User IDs | yes | required | no | account |
   | Device or other IDs (random install ID) | yes | required | no | account, security |
   | Voice or sound recordings | yes (Hams cloud or own server) | optional | yes | app function |
   | Other user-generated content (dictionary words, text sent to the user's AI) | yes | optional | yes | app function |
   | App activity, other actions (seconds of cloud audio per day) | yes | optional | no | daily limit |

   Shared with third parties: no (Cloudflare and Resend are service providers; the AI provider and own server are the user's own choice). Encrypted in transit: yes. Users can ask for deletion: yes, `https://hams.wusla.co/account/delete/`.
3. **App access.** Sign-in is required, so reviewers need the test login: (kept outside the repo). Paste it in if it isn't there already.
4. **Foreground service permission** (microphone), if the console asks: "Keeps recording a dictation the user started when the keyboard is hidden, for example when they switch apps. A notification with Stop and Cancel shows the whole time." It asks for a short screen recording of that.
5. Put the release on a testing track first if you have testers, then production.
