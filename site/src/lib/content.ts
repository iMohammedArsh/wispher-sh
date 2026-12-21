// Everything the page says, in one place.

export const SITE = "https://hams.wusla.co";
export const REPO = "https://github.com/iMohammedArsh/wispher-sh";
/** Redirects (site/public/_redirects) to the fixed-name DMG in the newest GitHub release. */
export const DMG = `${SITE}/download`;
/** The one-line install: curl doesn't mark files as downloaded, so macOS doesn't stop them. */
export const INSTALL_COMMAND = `curl -fsSL ${SITE}/install | bash`;
export const PRIVACY = "/privacy/mac/";
export const PRIVACY_ANDROID = "/privacy/";

/** The phone app: a voice keyboard. Set PLAY_LIVE to true the day the Google Play listing is public. */
export const PLAY_URL = "https://play.google.com/store/apps/details?id=com.wusla.hams";
export const PLAY_LIVE = true;
export const PLAY_TEXT = PLAY_LIVE ? "Get it on Google Play" : "Google Play · coming soon";

export const MAC_REQUIRES = "macOS 12 or later, Apple Silicon and Intel";
export const ANDROID_REQUIRES = "Android 8 or later";

/** The two apps, side by side. Only things the released apps do. */
export const MAC_POINTS = [
  "Hold Right ⌥ in any app. Tap it twice to talk hands-free.",
  "Email, chat and code are each written the way they expect.",
  "Meetings and long talks come back as notes.",
  "History keeps what you said beside what Hams wrote.",
];
export const ANDROID_POINTS = [
  "A keyboard you talk to: hold the space bar, or tap it for a space.",
  "Letter keys for many scripts, including English, Hindi, Malayalam, Tamil, Arabic and Urdu.",
  "Fix and Polite tidy what you wrote in one tap, with your own AI key.",
  "Works offline after one speech download, and never listens in password fields.",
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
export const SHARE_TEXT = "Hams: hold, talk, and clean text appears where you type. Free on Mac and Android.";

/** Four plain facts, drawn as the four bars. */
export const PROOF: { big: string; says: string; text: string }[] = [
  { big: "1 sec", says: "or so, on a Mac", text: "Let go of the key and the words are at your cursor." },
  { big: "0 bytes", says: "of your voice sent", text: "Speech is written on your Mac or phone. Hams cloud is a choice you make." },
  { big: "Any app", says: "with a text box", text: "On the Mac Hams pastes at your cursor. On your phone it is the keyboard." },
  { big: "Free", says: "nothing to renew", text: "No subscription, on either app. AI polish is optional." },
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

/** A sample dictation: what was said, and what the app writes for it. */
export type Sample = { raw: string; text: string };

/** The Mac demo: one sample per app. */
export const MAC_SAMPLES: (Sample & { app: string; ctx: string })[] = [
  {
    app: "Mail",
    ctx: "To: Priya",
    raw: "hi priya thanks for the notes um yeah I'll send the draft by friday",
    text: "Hi Priya,\n\nThanks for the notes. I'll send the draft by Friday.",
  },
  {
    app: "Slack",
    ctx: "Message #design",
    raw: "um pushed the overlay fix uh can you pull and check it on your intel machine",
    text: "Pushed the overlay fix, can you pull and check it on your Intel machine",
  },
  {
    app: "Messages",
    ctx: "To: Sam",
    raw: "Um, running like ten minutes late, uh, save me a seat.",
    text: "Running like ten minutes late, save me a seat",
  },
];

/** The phone demo: replies in one chat. */
export const PHONE_SAMPLES: Sample[] = [
  { raw: "um running like ten minutes late uh save me a seat", text: "Running like ten minutes late, save me a seat" },
  { raw: "See you at seven. Scratch that. See you at eight.", text: "See you at eight." },
  { raw: "can you uh grab milk and eggs on the way home", text: "Can you grab milk and eggs on the way home?" },
];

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

/** Everything Hams sends over the network, and when. The two choices you can switch are in Privacy.svelte. */
export const LEDGER: { what: string; where: string; tag: string; local?: boolean }[] = [
  { what: "Speech model", where: "Downloaded once to your Mac or phone, then used offline.", tag: "One time" },
  { what: "Writing rules", where: "New voice commands and emoji names from us. Nothing about you goes with the request.", tag: "Every few hours" },
  { what: "Mac update check", where: "Asks GitHub for a new version. It installs only when you click.", tag: "Every few hours" },
  { what: "Account", where: "Your email, name and devices, plus a short note on how you write if you ask Hams to learn it. Never your recordings or dictations.", tag: "No dictations" },
];

/** One dictation in three moves, with what each app does at that point. */
export const STEPS: { name: string; mac: string; phone: string; window: "talk" | "heard" | "written" }[] = [
  {
    name: "Hold and talk",
    mac: "Hold Right ⌥ in any app. A small pill shows Hams is listening, and your app keeps the focus.",
    phone: "Hold the space bar on the Hams keyboard. Slide up to lock it, or left to cancel.",
    window: "talk",
  },
  {
    name: "Written on your device",
    mac: "Whisper, the speech model, runs on your Mac’s own chip. Unless you choose Hams cloud, nothing is uploaded.",
    phone: "The same kind of model runs on your phone, so it keeps working offline.",
    window: "heard",
  },
  {
    name: "Lands clean",
    mac: "The ums go, Hams pastes at your cursor, then puts your clipboard back as it was.",
    phone: "The ums go and the words appear in the box. One tap undoes them.",
    window: "written",
  },
];
export const STEP_TEXT = {
  raw: "so um the launch moves to friday uh scratch that the launch moves to thursday",
  text: "The launch moves to Thursday.",
};

/** Keys are written as lists so each one is drawn as a key cap. */
export const COMMANDS: { kind: string; keys?: string[]; prefix?: string; say?: string; does: string }[] = [
  { kind: "Press", prefix: "Hold", keys: ["Right ⌥"], does: "Dictate while held" },
  { kind: "Press", say: "Tap it twice", does: "Hands-free until you tap again" },
  { kind: "Press", keys: ["Esc"], does: "Cancel, nothing is pasted" },
  { kind: "Press", keys: ["⌘", "⌥", "⇧", "V"], does: "Paste the last one again" },
  { kind: "Select", prefix: "Hold", keys: ["⌃", "⇧", "Space"], does: "“Make this more formal”" },
];

export const FAQ: { q: string; a: string[] }[] = [
  {
    q: "What does it cost?",
    a: [
      "Nothing, on the Mac or on Android. AI polish is optional. On the Mac you can choose Hams cloud and set nothing up, use your own key with Gemini, OpenAI, Anthropic, Groq or OpenRouter, or run a free local model through Ollama. On Android, Fix and Polite use your own AI key.",
    ],
  },
  {
    q: "Is there an Android app?",
    a: [
      PLAY_LIVE
        ? "Yes. Hams for Android is a voice keyboard: install it from Google Play, switch to it in any app and hold the space bar to talk. It has letter keys too, so you don’t need a second keyboard. It uses the same account as the Mac, and dictation works offline once the speech model is downloaded."
        : "Yes, Hams for Android is a voice keyboard, and it is being tested on Google Play now. It isn’t public yet; this page links to it the day it is. It uses the same account as the Mac.",
    ],
  },
  {
    q: "Which Macs and phones does it run on?",
    a: [
      "Any Mac on macOS 12 Monterey or later, Apple Silicon or Intel, and any phone on Android 8 or later. On first use Hams downloads its speech model, or you can choose Hams cloud and skip the download.",
      "An iPhone app isn’t available. A Windows version is in progress.",
    ],
  },
  {
    q: "How do I install it on a Mac?",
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
    q: "How is it different from the dictation built in?",
    a: [
      "Built-in dictation is fine for a quick sentence. Hams is made for people who talk to their devices all day: it takes out the ums and the “scratch that”, keeps what you said beside what it wrote, and learns how you spell names. You choose the languages you speak.",
    ],
  },
  {
    q: "Why do I need an account?",
    a: [
      "You sign in once with a code sent to your email, or with Google. The account holds your email, your name if you give one and which devices are signed in. It never holds your recordings or anything you dictate, and once you’re signed in Hams works offline.",
    ],
  },
  {
    q: "What permissions does it ask for?",
    a: [
      "On the Mac: the microphone, to hear you, and Accessibility, so the shortcut works in every app and Hams can paste at your cursor.",
      "On Android: the microphone, and you switch Hams on as a keyboard. It doesn’t dictate into password fields.",
    ],
  },
  {
    q: "Does anything go online?",
    a: [
      "Not your voice, unless you choose Hams cloud or your own speech server. Hams checks your account now and then, downloads the speech model once and fetches new writing rules; the Mac app also checks GitHub for updates. If you turn on AI polish, the written text goes to Hams cloud or to the provider you chose.",
    ],
  },
];
