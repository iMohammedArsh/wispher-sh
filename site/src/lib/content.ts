// Everything the page says, in one place.

export const SITE = "https://hams.wusla.co";
export const REPO = "https://github.com/iMohammedArsh/wispher-sh";
/** Redirects (site/public/_redirects) to the fixed-name DMG in the newest GitHub release. */
export const DMG = `${SITE}/download`;
/** The one-line install: curl doesn't mark files as downloaded, so macOS doesn't stop them. */
export const INSTALL_COMMAND = `curl -fsSL ${SITE}/install | bash`;
export const PRIVACY = "/privacy/mac/";

/** The phone app: a voice keyboard. Set PLAY_LIVE to true the day the Google Play listing is public. */
export const PLAY_URL = "https://play.google.com/store/apps/details?id=com.wusla.hams";
export const PLAY_LIVE = true;
export const PLAY_TEXT = PLAY_LIVE ? "Get it on Google Play" : "Google Play · coming soon";

/** What the Android section says. Only things the phone app does today. */
export const ANDROID_POINTS: { title: string; text: string }[] = [
  { title: "Hold, talk, let go.", text: "Switch to the Hams keyboard in any app with a text box, hold the big mic and say it. The words land in the field, cleaned up the way the Mac does it." },
  { title: "Speech on your phone.", text: "A speech pack downloads once and recognises your voice on the phone itself. After that, dictation works offline." },
  { title: "Words as you speak.", text: "You see the words while you talk. One tap undoes the last dictation, and another rewrites it." },
  { title: "Careful with private things.", text: "Password boxes never record. In private fields the text is typed, but kept out of your history." },
];

/** The badge appears from the moment our Product Hunt day starts: 12:01 AM Pacific on 16 December 2026. */
export const PRODUCT_HUNT_FROM = Date.parse("2026-12-16T08:01:00Z");

/** Our Product Hunt page, and the badge image it serves (the `t` value is theirs, from their embed code). */
export const PRODUCT_HUNT =
  "https://www.producthunt.com/products/hams-by-wusla?embed=true&utm_source=badge-featured&utm_medium=badge&utm_campaign=badge-hams-by-wusla";
export const PRODUCT_HUNT_BADGE = (theme: "dark" | "light") =>
  `https://api.producthunt.com/widgets/embed-image/v1/featured.svg?post_id=1351392&theme=${theme}&t=1796881186028`;

/** Our Product Hunt page. The banner and the share row link here; nothing about it is tracked. */
export const PRODUCT_HUNT_PAGE = "https://www.producthunt.com/products/hams-by-wusla";
/** The launch banner stays up for the Product Hunt day and the morning after (hours from the start). */
export const LAUNCH_BANNER_HOURS = 30;

/** What the share links say. */
export const SHARE_TEXT = "Hams: hold a key, talk, and clean text appears in any Mac app. Free, and your voice stays on your Mac.";

/** Four plain facts under the hero. Each one is already true elsewhere on the page. */
export const PROOF: { big: string; says: string; text: string }[] = [
  { big: "About 1 s", says: "from voice to cursor", text: "Hold the key, talk, let go. The words are in your app before you’ve looked away." },
  { big: "0 bytes", says: "of your voice leave your Mac", text: "Speech is recognised on your own chip. Hams cloud is a choice you make, not the default." },
  { big: "Any app", says: "with a text box", text: "Hams pastes at your cursor, so Slack, Mail, Notion, Cursor and the rest all work." },
  { big: "Free", says: "with nothing to renew", text: "No subscription. AI polish is optional: use Hams cloud, your own key, or a local model." },
];

/** The speed demo: the same message typed at an average pace and said at a speaking pace. */
export const RACE = {
  typingWpm: 40,
  speakingWpm: 150,
  /** What you would say, ums and all. */
  said: "hi priya thanks for the notes um I'll send the draft by friday uh and Sam will book the room for the demo at ten",
  /** What lands. */
  written: "Hi Priya,\n\nThanks for the notes. I'll send the draft by Friday, and Sam will book the room for the demo at ten.",
  /** The animation runs this many times faster than the clocks it shows. */
  speedup: 4,
};

export type PillState =
  | { kind: "recording"; time: string }
  | { kind: "working"; label: string }
  | { kind: "done"; label: string };

/** The dictations that pass through the hero's sentence. The first only shows as the strip's top edge. */
export type Frame =
  | { app: string; pill: PillState; live: string }
  | { app: string; pill: PillState; raw: string; text: string }
  | { app: string; pill: PillState; note: { title: string; points: string[] } };

export const FRAMES: Frame[] = [
  {
    app: "Slack · #design",
    raw: "um pushed the overlay fix uh can you pull and check it on your intel machine",
    text: "Pushed the overlay fix, can you pull and check it on your Intel machine",
    pill: { kind: "done", label: "Pasted into Slack" },
  },
  { app: "Messages · to Sam", live: "running like ten minutes late save me a seat", pill: { kind: "recording", time: "0:04" } },
  {
    app: "Messages · to Sam",
    raw: "Um, running like ten minutes late, uh, save me a seat.",
    text: "Running like ten minutes late, save me a seat",
    pill: { kind: "done", label: "Pasted into Messages" },
  },
  {
    app: "Mail · Re: Launch notes",
    raw: "hi priya thanks for the notes um yeah I'll send the draft by friday",
    text: "Hi Priya,\n\nThanks for the notes. I'll send the draft by Friday.",
    pill: { kind: "done", label: "Pasted into Mail" },
  },
  {
    app: "Hams · Notes · 38 min meeting",
    note: {
      title: "Launch review with the design team",
      points: ["The launch moves from Tuesday to Friday.", "Priya sends the draft notes tonight.", "Sam books the room for the demo at ten."],
    },
    pill: { kind: "done", label: "Note saved" },
  },
];

/** Apps named in the strip under the hero. Hams pastes at the cursor, so any app works. */
export const APPS = ["Slack", "Mail", "Messages", "Notion", "Cursor", "Linear", "WhatsApp", "Notes"];

/** What the try-it box can show: each spoken command, run by the real clean-up rules. */
export const EXAMPLES = [
  { say: "“um”, “uh”", does: "Fillers are dropped", text: "Uh, can you grab um milk and bread on the way home?" },
  { say: "“scratch that”", does: "Drops the last sentence", text: "So, um, Tuesday at ten. Scratch that. Friday at ten." },
  { say: "“new line”", does: "Starts a new line", text: "milk new line eggs new line coffee" },
  { say: "“new paragraph”", does: "Leaves a blank line", text: "Hi Priya new paragraph uh thanks for the notes, I'll send the draft tonight." },
  { say: "“fire emoji”", does: "Writes the emoji", text: "that demo was um really good fire emoji" },
];

/** The tour: each choice shows that screen of the real Mac app (captured with its sample data). */
export type Shot = {
  id: string;
  title: string;
  text: string;
  /** A file under public/img. `themed` ones have a -light and a -dark capture. */
  src: string;
  themed: boolean;
  width: number;
  height: number;
  alt: string;
};
export const TOUR: Shot[] = [
  {
    id: "styles",
    title: "Write the way each app expects",
    text: "Email gets a greeting on its own line, chat stays short, and code editors get exactly what you said.",
    src: "img/app/styles",
    themed: true,
    width: 1770,
    height: 1140,
    alt: "The Styles screen in Hams: the Messaging style and its instructions for the AI.",
  },
  {
    id: "dict",
    title: "Learn how I spell names",
    text: "Teach “Tauri” once and Hams stops writing “tory”. Fix a word in History and it suggests the change.",
    src: "img/app/dictionary",
    themed: true,
    width: 1770,
    height: 1140,
    alt: "The Dictionary in Hams: learned spellings waiting for approval, and your words.",
  },
  {
    id: "notes",
    title: "Turn long talks into notes",
    text: "A meeting comes back as a title, the key points and the whole transcript.",
    src: "img/app/notes",
    themed: true,
    width: 1770,
    height: 1140,
    alt: "A meeting note in Hams: decisions and action items above the full transcript.",
  },
  {
    id: "history",
    title: "Keep every dictation",
    text: "History keeps every dictation, for every app you talked into. Search it, copy one again, or rewrite it as an email.",
    src: "img/app/history",
    themed: true,
    width: 1770,
    height: 1140,
    alt: "History in Hams: today's dictations with the app each one went into.",
  },
  {
    id: "polish",
    title: "Polish it with AI",
    text: "One call to Hams cloud, or to the provider you pick (Gemini, OpenAI, Anthropic, Groq, OpenRouter, or Ollama on your Mac). Grammar and punctuation fixed, your words kept.",
    src: "img/app/home",
    themed: true,
    width: 1770,
    height: 1140,
    alt: "The Home screen in Hams: the last dictation, what was heard beside what was written.",
  },
  {
    id: "lang",
    title: "Only hear the languages I speak",
    text: "English, Malayalam, Malay, Hindi, Tamil, Arabic and more. Tick yours, so an accent can’t turn English into Malay.",
    src: "img/speech.jpg",
    themed: false,
    width: 1420,
    height: 640,
    alt: "Speech settings in Hams with English and Malayalam ticked as the languages you speak.",
  },
];

/** Everything Hams sends over the network, and when. */
export const LEDGER = [
  { what: "Your voice", where: "Stays on this Mac, unless you choose Hams cloud", local: true },
  { what: "Speech model", where: "Downloaded once, then used offline", local: false },
  { what: "Update check", where: "GitHub, every 6 hours", local: false },
  { what: "Account", where: "Your email and devices. Nothing you say", local: false },
];

/** One dictation, step by step, with how long each step takes. */
export const STEPS: { time: string; says: string; body: string; pill: PillState; window: "empty" | "heard" | "diff" | "written" }[] = [
  { time: "As long as you talk", says: "Hold the shortcut and talk", body: "A small pill at the bottom of the screen shows Hams is listening. It never takes the focus from your app.", pill: { kind: "recording", time: "0:04" }, window: "empty" },
  { time: "Half a second", says: "Whisper writes it down", body: "The speech model runs inside Hams, on your Mac’s own chip. Unless you choose Hams cloud, nothing is uploaded.", pill: { kind: "working", label: "Hearing" }, window: "heard" },
  { time: "About a second", says: "The ums go", body: "Fillers and “scratch that” are taken out, and AI polish runs if you turned it on.", pill: { kind: "working", label: "Polishing" }, window: "diff" },
  { time: "Instantly", says: "It lands at your cursor", body: "Hams pastes into the app you were in, then puts your clipboard back as it was.", pill: { kind: "done", label: "Pasted into Notes" }, window: "written" },
];
export const STEP_TEXT = {
  raw: "so um the launch moves to friday uh scratch that the launch moves to thursday",
  text: "The launch moves to Thursday.",
};

/** Keys are written as lists so each one is drawn as a key cap. */
export const COMMANDS: { kind: string; keys?: string[]; prefix?: string; say?: string; does: string; group?: boolean }[] = [
  { kind: "Press", prefix: "Hold", keys: ["Right ⌥"], does: "Dictate while held" },
  { kind: "Press", say: "Tap it twice", does: "Hands-free until you tap again" },
  { kind: "Press", keys: ["Esc"], does: "Cancel, nothing is pasted" },
  { kind: "Press", keys: ["⌘", "⌥", "⇧", "V"], does: "Paste the last one again" },
  { kind: "Select", prefix: "Hold", keys: ["⌃", "⇧", "Space"], does: "“Make this more formal”", group: true },
  { kind: "Say", say: "“scratch that”", does: "Drops the last sentence" },
  { kind: "Say", say: "“new line”", does: "Starts a new line" },
  { kind: "Say", say: "“new paragraph”", does: "Leaves a blank line" },
  { kind: "Say", say: "“fire emoji”", does: "Writes 🔥" },
  { kind: "Say", say: "A snippet’s name", does: "Inserts your saved text", group: true },
];

export const FAQ: { q: string; a: string[] }[] = [
  {
    q: "How do I install it?",
    a: [
      "The quickest way is the one line for Terminal under “Ready to talk?” below. It downloads Hams, puts it in Applications and opens it, with no warnings.",
      "Or download the DMG and drag Hams into Applications. Because Hams isn’t registered with Apple, macOS says it can’t check the app the first time you open it. Open System Settings → Privacy & Security, scroll down and click Open Anyway. You do this once; updates install from inside Hams. A step-by-step guide is at hams.wusla.co/install-guide.",
    ],
  },
  {
    q: "Why does macOS warn about it?",
    a: [
      "Apple only trusts apps from developers who pay for its yearly program, and Hams is a free project that doesn’t. The warning isn’t about anything Hams does: its code is public on GitHub, and you can build it yourself.",
    ],
  },
  {
    q: "What does it cost?",
    a: ["Nothing. AI polish is optional: choose Hams cloud and there is nothing to set up, or use your own key with Gemini, OpenAI, Anthropic, Groq or OpenRouter, or a free local model through Ollama."],
  },
  {
    q: "How is it different from macOS Dictation?",
    a: [
      "macOS has its own dictation, and it is fine for a quick sentence. Hams is built for people who talk to their computer all day: it takes out the ums and the “scratch that”, writes email, chat and code the way each one expects, keeps what you said beside what it wrote in History, and learns how you spell names. Speech is recognised by Whisper on your Mac, and you choose the languages you speak.",
    ],
  },
  {
    q: "Why do I need an account?",
    a: [
      "You sign in once with a code sent to your email, or with Google. The account holds your email, your name if you give one and which devices are signed in, so we can tell you about updates. It never holds your voice or anything you dictate, and once you’re signed in Hams works offline.",
    ],
  },
  {
    q: "Is there an Android app?",
    a: [
      PLAY_LIVE
        ? "Yes. Hams for Android is a voice keyboard: install it from Google Play, switch to it in any app and hold the mic to talk. It uses the same account as the Mac, and dictation works offline once the speech pack is downloaded."
        : "Yes, Hams for Android is a voice keyboard, and it is being tested on Google Play now. It isn’t public yet; this page links to it the day it is. It uses the same account as the Mac, and dictation works offline once the speech pack is downloaded.",
    ],
  },
  {
    q: "Which Macs does it run on?",
    a: ["Any Mac on macOS 12 Monterey or later, Apple Silicon or Intel. On first launch Hams downloads its speech model, or you can choose Hams cloud and skip the download. A Windows version is in progress."],
  },
  {
    q: "What permissions does it ask for?",
    a: ["The microphone, to hear you, and Accessibility, so the shortcut works in every app and Hams can paste at your cursor. The first launch walks you through both."],
  },
  {
    q: "Does anything go online?",
    a: ["Not your voice, unless you choose Hams cloud or your own speech server. Hams checks your account now and then, downloads the speech model once and checks GitHub for updates, which install only when you click. If you turn on AI polish, the written text goes to Hams cloud or to the provider you chose."],
  },
];
