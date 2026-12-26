<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { fly } from "svelte/transition";
  import { api, errorText, on, type HistoryItem, type ModelStatus } from "../lib/ipc";
  import { app } from "../lib/state.svelte";
  import { shortcutLabel } from "../lib/format";
  import { LANGUAGES, languageName, spokenSettings } from "../lib/languages";
  import HeardWritten from "../components/HeardWritten.svelte";
  import Buddy, { type Pose } from "../components/Buddy.svelte";
  import Meme from "../components/Meme.svelte";
  import { RACE_SENTENCE, TALKING_WPM, typingSpeed, verdict } from "../lib/race";
  import Icon from "../components/Icon.svelte";
  import Mark from "../components/Mark.svelte";
  import { setupMusic } from "../lib/music";
  import { markAutoEngineSeen, speechReady } from "../lib/speech";

  let step = $state(0);
  let models = $state<ModelStatus[]>([]);
  /** Download progress by model id, 0..1. */
  let progress = $state<Record<string, number>>({});
  let downloading = $state<string | null>(null);
  let downloadError = $state<string | null>(null);
  /** The size the model note recommends: handles accents and mixed speech. */
  const RECOMMENDED = "small-q5_1";

  const s = $derived(app.settings);
  const permissions = $derived(app.permissions);
  // Decided once: answering must not take the step away and shift the ones after it.
  const askUsage = untrack(() => !!app.view?.usage_available && app.settings?.share_usage == null);
  const steps = $derived([
    "Welcome",
    "About you",
    "Race",
    ...(askUsage ? ["Sharing"] : []),
    ...(permissions?.applicable === false ? [] : ["Permissions"]),
    "Speech",
    "Tricks",
    "Try it",
  ]);
  const cloud = $derived(s?.speech.engine === "cloud");
  const automatic = $derived(s?.speech.engine === "auto");
  const ready = $derived(speechReady(s, models));
  function chooseEngine(engine: "local" | "cloud" | "auto") {
    if (!s) return;
    // Picking Hams cloud makes the download pointless: stop it quietly.
    if (engine === "cloud" && downloading) {
      quiet = true;
      void api.cancelModelDownload(downloading).catch(() => {});
    }
    void app.save({ speech: { ...s.speech, engine } });
  }
  const current = $derived(steps[step]);

  // What the guide says beside each step, and how it stands while saying it.
  const guide: Record<string, { pose: Pose; line: string }> = {
    Welcome: { pose: "hello", line: "Hi, I'm Hams. You talk, I type." },
    "About you": { pose: "you", line: "Tell me a little, so I show you the right things." },
    Race: { pose: "cool", line: "Think you're fast? Prove it." },
    Sharing: { pose: "share", line: "Only if you're cool with it." },
    Permissions: { pose: "key", line: "I need your OK. I'm polite like that." },
    Speech: { pose: "listen", line: "Where should I do my listening?" },
    Tricks: { pose: "you", line: "Now the secret moves. Take notes. Or don't, I will." },
    "Try it": { pose: "talk", line: "Your turn. Say something!" },
  };
  const says = $derived.by(() => {
    if (current === "About you" && lastUse && uses.includes(lastUse)) {
      return { pose: "cool" as Pose, line: uses.length >= 4 ? "All of it? Okay, overachiever." : (USES.find((u) => u.id === lastUse)?.quip ?? "") };
    }
    if (current === "Race" && raced) return { pose: "party" as Pose, line: "And that was only one sentence." };
    if (current === "Try it" && attempt) return { pose: "party" as Pose, line: "LOOK AT YOU. A natural." };
    return guide[current] ?? guide.Welcome;
  });

  // What they'll use Hams for only picks the sentence to practise on. It stays on this computer.
  const USES = [
    { id: "chat", label: "Chat messages", say: "um can we move lunch to one o'clock", quip: "Chat. Replying before the typing dots give up." },
    { id: "email", label: "Email", say: "hi Maya new line thanks for the update, I'll reply tomorrow", quip: "Email. “Hope this finds you well” at the speed of sound." },
    { id: "docs", label: "Documents", say: "there are three things to do, first book the room, second send the invite, third share the notes", quip: "Documents. Long ones. My favourite." },
    { id: "code", label: "Code", say: "rename the function handle submit to commit prompt", quip: "Code! I promise not to “improve” your variable names." },
    { id: "notes", label: "Notes and meetings", say: "remind me to call the supplier on Monday about the late parts", quip: "Meetings. I take the notes, you nod wisely." },
  ];
  let lastUse = $state("");
  let uses = $state(readUses());
  function readUses(): string[] {
    try {
      return JSON.parse(localStorage.getItem("hams.uses") ?? "[]");
    } catch {
      return [];
    }
  }
  function toggleUse(id: string) {
    lastUse = id;
    uses = uses.includes(id) ? uses.filter((u) => u !== id) : [...uses, id];
    try {
      localStorage.setItem("hams.uses", JSON.stringify(uses));
    } catch {
      // Private window: the practice sentence is just the general one next time.
    }
  }
  const practise = $derived((USES.find((u) => uses.includes(u.id)) ?? USES[0]).say);

  // The race: the clock starts on the first key and stops when the sentence is in.
  let typed = $state("");
  let startedAt = 0;
  let raced = $state.raw<{ wpm: number; seconds: number } | null>(null);
  let pasted = $state(false);
  const talkingSeconds = Math.round((RACE_SENTENCE.split(" ").length / TALKING_WPM) * 60);
  function race() {
    if (!startedAt && typed) startedAt = performance.now();
    if (typed.length >= RACE_SENTENCE.length) stopRace();
  }
  function stopRace() {
    // Half a sentence is the least that says anything about their speed.
    if (!startedAt || typed.length < RACE_SENTENCE.length / 2) return;
    const ms = performance.now() - startedAt;
    raced = { wpm: typingSpeed(typed.length, ms), seconds: Math.max(1, Math.round(ms / 1000)) };
  }
  function raceAgain() {
    typed = "";
    startedAt = 0;
    raced = null;
    pasted = false;
  }

  // Music while setting up. Never near an open microphone: it stops at "Try it".
  const music = setupMusic();
  let sound = $state(readSound());
  function readSound() {
    try {
      return localStorage.getItem("hams.music") !== "off";
    } catch {
      return true;
    }
  }
  function toggleSound() {
    sound = !sound;
    try {
      localStorage.setItem("hams.music", sound ? "on" : "off");
    } catch {
      // Private window: it just plays again next time.
    }
  }
  const musical = $derived(sound && current !== "Try it" && app.status.phase !== "recording");
  $effect(() => {
    if (musical) music.play();
    else music.pause();
  });
  onDestroy(() => music.close());
  const chosen = $derived(models.find((m) => m.id === s?.model));

  // Which screens people reach, so we can see where setup loses them. Sent only after a yes.
  const STEP_NAMES: Record<string, string> = { Permissions: "permissions", Speech: "speech", "Try it": "try" };
  $effect(() => {
    const name = STEP_NAMES[current];
    if (name) void api.setupStep(name).catch(() => {});
  });
  async function answerUsage(share: boolean) {
    if (await app.save({ share_usage: share })) step++;
  }

  // The test dictation: the first one made after reaching the last step.
  let tryFrom = 0;
  let attempt = $state.raw<HistoryItem | null>(null);
  // How fast they just talked, once there is enough of it to say.
  const spokeAt = $derived(attempt && attempt.words >= 5 && attempt.duration_ms >= 1500 ? Math.round(attempt.words / (attempt.duration_ms / 60_000)) : 0);
  $effect(() => {
    if (current !== "Try it") return;
    if (!tryFrom) tryFrom = Date.now();
    void app.dataVersion;
    void app.status.phase;
    api.historyRecent(1).then(([item]) => { if (item && item.created_at >= tryFrom - 1000) attempt = item; }).catch(() => {});
  });

  $effect(() => {
    api.models().then((m) => (models = m)).catch(() => {});
    const off = on<{ id: string; progress: number }>("model-progress", (p) => (progress = { ...progress, [p.id]: p.progress }));
    // Granting a permission happens in System Settings: keep looking, and the
    // store re-arms the shortcut the moment Accessibility is allowed.
    const poll = setInterval(() => void app.refreshPermissions(), 1500);
    void app.refreshPermissions();
    return () => {
      clearInterval(poll);
      void off.then((f) => f());
    };
  });

  /** Set when Hams itself stops a download (the person chose Hams cloud): no error to show. */
  let quiet = false;
  async function download() {
    if (!s) return;
    const id = s.model;
    downloading = id;
    downloadError = null;
    progress = { ...progress, [id]: progress[id] ?? 0 };
    try {
      await api.downloadModel(id);
      models = await api.models();
    } catch (error) {
      if (!quiet) downloadError = errorText(error);
    } finally {
      quiet = false;
      downloading = null;
    }
  }

  // Start the download the moment Hams opens, so the model is usually there by the time
  // the permissions are done. Only for "on this computer", only once: if it fails the
  // person sees the error and a Try again button instead of a silent retry loop.
  let autoStarted = false;
  $effect(() => {
    if (autoStarted || !s || models.length === 0) return;
    if (s.speech.engine !== "local" && s.speech.engine !== "auto") return;
    const model = models.find((m) => m.id === s.model);
    if (!model || model.installed) return;
    autoStarted = true;
    void untrack(download);
  });

  // Automatic is picked for a new person on the Speech step, where it says what it sends.
  // Only there, so it is never on before they have seen it.
  let preselected = false;
  $effect(() => {
    if (preselected || current !== "Speech" || !s || s.onboarding_done) return;
    preselected = true;
    if (untrack(() => s.speech.engine) === "local") untrack(() => chooseEngine("auto"));
  });

  /** Languages ticked on the Languages step, main language first. */
  let spoken = $state<string[] | null>(null);
  const picked = $derived(spoken ?? (s ? (s.language === "auto" ? s.languages : [s.language]) : []));
  function toggleSpoken(id: string) {
    spoken = picked.includes(id) ? picked.filter((l) => l !== id) : [...picked, id];
  }
  async function saveSpoken() {
    if (spoken && spoken.length > 0) await app.save(spokenSettings(spoken));
    step++;
  }

  const micOk = $derived(permissions?.microphone === "granted" || permissions?.microphone === "unknown");
  const shortcutOk = $derived(permissions?.hotkeys === "active");
  const mac = $derived(app.platform === "macos");

  async function finish() {
    markAutoEngineSeen();
    await app.save({ onboarding_done: true });
    void api.setupStep("done").catch(() => {});
    app.route = "home";
  }
</script>

<!-- A browser may hold sound back until the first click. -->
<svelte:window onpointerdown={() => musical && music.play()} />

<div class="setup" data-platform={app.platform}>
  <header class="top" data-tauri-drag-region>
    <span class="brand"><Mark size={18} />Hams</span>
    <ol class="steps" aria-label="Setup steps">
      {#each steps as name, i (name)}
        <li class:done={i < step} class:active={i === step} aria-current={i === step ? "step" : undefined} title={name}><span class="sr">{name}</span></li>
      {/each}
    </ol>
    <button class="ghost sound" onclick={toggleSound} aria-pressed={sound} title={sound ? "Turn the music off" : "Turn the music on"} aria-label={sound ? "Turn the music off" : "Turn the music on"}>
      <Icon name={sound ? "volume" : "mute"} />
    </button>
  </header>

  <div class="scroll">
  <div class="stage">
    <div class="art">
      {#key says.line}
        <p class="bubble" in:fly={{ y: 10, duration: 340, delay: 120 }}>{says.line}</p>
      {/key}
      <Buddy pose={says.pose} size={200} />
    </div>

  {#key current}
  <section class="panel stack" in:fly={{ x: 36, duration: 320 }}>
    {#if current === "Welcome"}
      <h1>Write at the speed you talk</h1>
      <p>Hold a shortcut in any app, talk naturally, let go. Hams writes clean text right where your cursor is.</p>
      <div class="memes two">
        <Meme top="Me, typing one message" pose="sweat" bottom="47 seconds. 3 typos. 1 regret." delay={200} />
        <Meme top="Me, just saying it" pose="cool" bottom="Done before the coffee cools." delay={900} />
      </div>
      <div class="demo" aria-label="An example: um so can we uh move the review to thursday becomes So, can we move the review to Thursday?">
        <span class="small muted">You say</span>
        <p aria-hidden="true">
          {#each "um so can we uh move the review to thursday".split(" ") as word, i (i)}<span class="word" class:filler={word === "um" || word === "uh"} style="animation-delay: {500 + i * 170}ms">{word}</span>{" "}{/each}
        </p>
        <span class="small muted">Hams writes</span>
        <p class="written" aria-hidden="true">So, can we move the review to Thursday?</p>
      </div>
      <div class="actions"><button class="primary big" onclick={() => step++}>Get started</button></div>
    {:else if current === "About you"}
      <h1>What will you write with Hams?</h1>
      <p class="small muted">Pick any. It chooses what you practise on, and stays on this {app.words.computer}.</p>
      <div class="chips" role="group" aria-label="What you write">
        {#each USES as use (use.id)}
          <button class="chip" class:on={uses.includes(use.id)} aria-pressed={uses.includes(use.id)} onclick={() => toggleUse(use.id)}>{use.label}</button>
        {/each}
      </div>
      <strong class="models">Which languages do you speak?</strong>
      <p class="small muted">Tick every one you dictate in, not only English. Hams only writes in what you tick, which also stops Malayalam being mistaken for Hindi or Tamil.</p>
      <div class="chips" role="group" aria-label="Languages you speak">
        {#each LANGUAGES as [id, label] (id)}
          {@const on = picked.includes(id)}
          <button class="chip" class:on aria-pressed={on} onclick={() => toggleSpoken(id)}>{label}</button>
        {/each}
      </div>
      {#if picked.length > 1}
        <p class="small muted">When Hams can't tell, it uses {languageName(picked[0])}. You can change this in Settings → Speech.</p>
      {:else if picked.length === 1}
        <p class="small muted">Everything will be written in {languageName(picked[0])}.</p>
      {:else}
        <p class="small muted">With nothing ticked, Hams guesses from every language, which gets similar-sounding ones wrong.</p>
      {/if}
      <p class="small muted">Speech can be recognised on this computer, so it works offline and stays private.{#if downloading} Hams is already getting it ready.{/if}</p>
      <div class="actions">
        <button class="ghost" onclick={() => step--}>Back</button>
        <button class="primary" onclick={saveSpoken}>Continue</button>
      </div>
    {:else if current === "Race"}
      <h1>First, a tiny race</h1>
      {#if !raced}
        <p>Type this sentence as fast as you can. The clock starts with your first key.</p>
        <p class="target" aria-label={RACE_SENTENCE}>
          {#each RACE_SENTENCE.split("") as letter, i (i)}<span class:ok={typed[i] === letter} class:miss={i < typed.length && typed[i] !== letter}>{letter}</span>{/each}
        </p>
        <!-- svelte-ignore a11y_autofocus -->
        <input
          type="text"
          autofocus
          autocomplete="off"
          spellcheck="false"
          aria-label="Type the sentence here"
          placeholder="Ready… set… type!"
          bind:value={typed}
          oninput={race}
          onkeydown={(e) => e.key === "Enter" && stopRace()}
          onpaste={(e) => { e.preventDefault(); pasted = true; }}
        />
        {#if pasted}<p class="small muted">Nice try. No pasting. 👀</p>{/if}
      {:else}
        <div class="memes two">
          <Meme top="You, typing" pose="sweat" bottom="{raced.wpm} words a minute · {raced.seconds} seconds" />
          <Meme top="You, talking" pose="cool" bottom="About {TALKING_WPM} words a minute · {talkingSeconds} seconds" delay={450} />
        </div>
        <p class="verdict">{verdict(raced.wpm)}</p>
        <p class="small muted">{TALKING_WPM} is how fast people usually talk. You'll see your own speed at the end.</p>
      {/if}
      <div class="actions">
        <button class="ghost" onclick={() => step--}>Back</button>
        {#if raced}
          <button class="ghost" onclick={raceAgain}>Again</button>
          <button class="primary" onclick={() => step++}>Okay, teach me</button>
        {:else}
          <button onclick={() => step++}>Skip the race</button>
        {/if}
      </div>
    {:else if current === "Tricks"}
      <h1>Secret moves</h1>
      <div class="memes">
        {#if s?.double_tap_lock}
          <Meme row size={52} top="When the story has a sequel" pose="talk" bottom="Press your key twice. Talk as long as you like, then press once." />
        {/if}
        <Meme row size={52} top="Wait, unsay that" pose="sweat" bottom="Say “scratch that” and the sentence before it is gone." delay={120} />
        <Meme row size={52} top="Dramatic pause? New line." pose="you" bottom="Say “new line” or “new paragraph”. It won't type the words." delay={240} />
        <Meme row size={52} top="When words aren't enough" pose="party" bottom="Say “fire emoji” and you get 🔥." delay={360} />
        <Meme row size={52} top="Esc… no wait, come back" pose="key" bottom="Esc cancels. Press Undo on the pill within 6 seconds to get it back." delay={480} />
        <Meme row size={52} top="It spelled my name how?" pose="hello" bottom="Add it once in Personalise → Dictionary." delay={600} />
      </div>
      {#if uses.includes("code")}
        <p class="small muted">In code editors your words are written plain: no AI tidying them up.</p>
      {/if}
      <div class="actions">
        <button class="ghost" onclick={() => step--}>Back</button>
        <button class="primary" onclick={() => step++}>Got it, let me try</button>
      </div>
    {:else if current === "Sharing"}
      <h1>Help improve Hams?</h1>
      <p>Share anonymous counts, so we can see where Hams works and where people get stuck: which setup screen you reach, how often you dictate and in which language, and which features you use.</p>
      <p class="small muted">Never your voice, what you say or type, or your email. You can change this any time in Settings → Your data.</p>
      <div class="actions">
        <button onclick={() => answerUsage(false)}>No thanks</button>
        <button onclick={() => answerUsage(true)}>Share</button>
      </div>
    {:else if current === "Permissions"}
      <h1>{mac ? "Two quick permissions" : "Your microphone"}</h1>
      {#if mac}
      <div class="perm">
        <div class="grow">
          <strong>Accessibility</strong>
          <p class="small muted">Lets Hams see its shortcut and paste text for you.</p>
        </div>
        {#if permissions?.accessibility && shortcutOk}
          <span class="pill ok">Allowed</span>
        {:else if permissions?.accessibility && app.needsRestart}
          <button class="primary" onclick={() => api.restartApp()}>Restart Hams</button>
        {:else if permissions?.accessibility}
          <span class="pill">Starting the shortcut…</span>
        {:else}
          <button class="primary" onclick={() => api.requestAccessibility()}>Allow</button>
        {/if}
      </div>
      {/if}
      <div class="perm">
        <div class="grow">
          <strong>Microphone</strong>
          <p class="small muted">
            {#if permissions?.microphone === "denied"}Microphone access is off for Hams. Turn it on in {app.words.micPath}.
            {:else}Hams only listens while you hold the shortcut.{/if}
          </p>
        </div>
        {#if permissions?.microphone === "granted"}
          <span class="pill ok">Allowed</span>
        {:else if permissions?.microphone === "denied"}
          <button class="primary" onclick={() => api.openPermissionSettings("microphone")}>Open {app.words.settings}</button>
        {:else if permissions?.microphone === "undetermined"}
          <button class="primary" onclick={() => api.requestMicrophone()}>Allow</button>
        {:else}
          <span class="pill">On first use</span>
        {/if}
      </div>
      {#if app.needsRestart}
        <p class="small muted">macOS hasn't applied the Accessibility permission to the running Hams yet. Restarting fixes that.</p>
      {:else if mac && permissions && !permissions.accessibility}
        <p class="small muted">Switch Hams on in System Settings → Privacy &amp; Security → Accessibility. This screen updates by itself.</p>
      {/if}
      <div class="actions">
        <button class="ghost" onclick={() => step++}>Skip for now</button>
        <button class="primary" disabled={(mac && !permissions?.accessibility) || !micOk} onclick={() => step++}>Continue</button>
      </div>
    {:else if current === "Speech"}
      <h1>Choose how to start</h1>
      <p class="muted">You can change this later in Settings → Speech.</p>
      <div class="stack" role="radiogroup" aria-label="Where speech becomes text">
        <label class="perm pick" class:picked={automatic}>
          <input type="radio" name="engine" checked={automatic} onchange={() => chooseEngine("auto")} />
          <span class="grow">
            <strong>Automatic</strong> <span class="small muted">· Recommended</span>
            <span class="small muted block">Written on this computer once the model below is downloaded. Until then, or for a language it can't write, the recording is sent to Hams' server and isn't saved there.</span>
          </span>
        </label>
        <label class="perm pick" class:picked={!cloud && !automatic}>
          <input type="radio" name="engine" checked={!cloud && !automatic} onchange={() => chooseEngine("local")} />
          <span class="grow">
            <strong>On this computer</strong>
            <span class="small muted block">One download. Works offline, and your voice never leaves this computer.</span>
          </span>
        </label>
        <label class="perm pick" class:picked={cloud}>
          <input type="radio" name="engine" checked={cloud} onchange={() => chooseEngine("cloud")} />
          <span class="grow">
            <strong>Hams cloud</strong>
            <span class="small muted block">Nothing to download. Each recording is sent to Hams' server to be written and isn't saved there. Needs internet.</span>
          </span>
        </label>
      </div>
      {#if !cloud}
      <strong class="models">Speech model to download</strong>
      <div class="stack" role="radiogroup" aria-label="Speech model">
        {#each models as m (m.id)}
          <label class="perm pick" class:picked={m.id === s?.model}>
            <input type="radio" name="model" checked={m.id === s?.model} disabled={downloading !== null} onchange={() => app.save({ model: m.id })} />
            <span class="grow">
              <strong>{m.label}</strong> <span class="small muted">· {m.size_mb} MB{m.id === RECOMMENDED ? " · Recommended" : ""}</span>
              <span class="small muted block">{m.note}</span>
            </span>
            {#if m.installed}<span class="pill ok">Ready</span>{/if}
          </label>
        {/each}
      </div>
      {#if chosen && !chosen.installed}
        <div class="download">
          {#if downloading}
            <progress max="1" value={progress[downloading] ?? 0} aria-label="Downloading the speech model"></progress>
            <span class="small muted num">{Math.round((progress[downloading] ?? 0) * 100)}% of {chosen.size_mb} MB</span>
            <button onclick={() => api.cancelModelDownload(downloading!)}>Cancel</button>
          {:else}
            <button class="primary" onclick={download}>{downloadError ? "Try again" : `Download ${chosen.size_mb} MB`}</button>
            {#if downloadError}
              <span class="small error">{downloadError} Hams continues where it stopped.</span>
            {:else if progress[chosen.id]}
              <span class="small muted">Stopped at {Math.round(progress[chosen.id] * 100)}%. Hams continues where it stopped.</span>
            {/if}
          {/if}
        </div>
      {/if}
      {/if}
      {#if downloading}
        <p class="small muted">You can carry on: the download keeps going and the last screen waits for it.</p>
      {/if}
      <div class="actions">
        <button class="ghost" onclick={() => step--}>Back</button>
        <button class="primary" disabled={!cloud && !chosen?.installed && downloading === null} onclick={() => step++}>Continue</button>
      </div>
    {:else if s}
      <h1>Try it</h1>
      <p>Hold <kbd>{shortcutLabel(s.dictate_shortcut, app.platform)}</kbd>, say a sentence, and let go.</p>
      <p class="practise">Try saying: <q>{practise}</q></p>
      <div class="try" class:live={app.status.phase === "recording"} class:result={attempt && app.status.phase === "idle"} aria-live="polite">
        {#if app.status.phase === "recording"}
          <span class="listening"><span class="live-dot"></span>Listening…</span>
        {:else if ["transcribing", "polishing", "delivering"].includes(app.status.phase)}
          <span class="muted">Writing…</span>
        {:else if app.status.phase === "error"}
          <span class="error">{app.status.message}</span>
        {:else if attempt}
          <HeardWritten raw={attempt.raw} text={attempt.text} summary />
          <p class="stamp">It works!</p>
          {#if spokeAt}
            <p class="small muted">That was about {spokeAt} words a minute{raced && spokeAt > raced.wpm ? `. You typed at ${raced.wpm}` : ""}.</p>
          {/if}
        {:else}
          <span class="muted">What Hams heard, and what it wrote, will appear here.</span>
        {/if}
      </div>
      <p class="small muted">In other apps the text is pasted at your cursor. Here it's just shown.</p>
      {#if s.double_tap_lock}
        <p class="small muted">Long thought? Press it twice quickly and let go: Hams keeps listening until you press it again. You can change the key in Settings.</p>
      {/if}
      {#if !ready && downloading}
        <div class="download" aria-live="polite">
          <progress max="1" value={progress[downloading] ?? 0} aria-label="Getting the speech model ready"></progress>
          <span class="small muted num">Getting speech ready: {Math.round((progress[downloading] ?? 0) * 100)}%. You can try it as soon as this is done.</span>
        </div>
      {:else if !ready}
        <div class="notice">
          <span class="grow">{downloadError ?? "The speech model isn't downloaded yet, so there's nothing to hear you with."}</span>
          <button onclick={() => (step = steps.indexOf("Speech"))}>Set it up</button>
        </div>
      {/if}
      {#if permissions?.applicable && !shortcutOk}
        <div class="notice bad">
          <span class="grow">The shortcut isn't running yet{permissions.accessibility ? "." : ", because Hams doesn't have Accessibility access."}</span>
          {#if app.needsRestart}
            <button onclick={() => api.restartApp()}>Restart Hams</button>
          {:else if !permissions.accessibility}
            <button onclick={() => api.openPermissionSettings("accessibility")}>Open {app.words.settings}</button>
          {/if}
        </div>
      {/if}
      <div class="talk">
        {#if app.status.phase === "recording"}
          <button class="primary" onclick={() => api.stop()}>Finish</button>
          <button onclick={() => api.cancel()}>Cancel</button>
        {:else}
          <button onclick={() => api.toggle()} disabled={app.status.phase !== "idle" && app.status.phase !== "done" && app.status.phase !== "error"}>Or click here to talk</button>
          <span class="small muted">Handy if the shortcut isn't working yet.</span>
        {/if}
      </div>
      <div class="actions">
        <button class="ghost" onclick={() => step--}>Back</button>
        <button class="primary" onclick={finish}>Start using Hams</button>
      </div>
    {/if}
  </section>
  {/key}
  </div>
  </div>
</div>

<style>
  .setup { height: 100vh; display: flex; flex-direction: column; background: var(--ground); }
  .top { display: grid; grid-template-columns: 1fr auto 1fr; align-items: center; padding: 10px 16px; flex: none; }
  .setup[data-platform="macos"] .top { padding-left: 84px; }
  .brand { display: flex; align-items: center; gap: 8px; font-weight: 600; pointer-events: none; }
  .sound { justify-self: end; width: 32px; padding: 0; }
  .steps { display: flex; gap: 6px; list-style: none; padding: 0; margin: 0; }
  .steps li { width: 8px; height: 8px; border-radius: 999px; background: var(--control); transition: width 260ms, background 260ms; }
  .steps li.done { background: var(--data-3); }
  .steps li.active { width: 26px; background: var(--data); }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  .scroll { flex: 1; overflow-y: auto; overflow-x: hidden; display: flex; padding: 8px 28px 32px; }
  /* `margin: auto` centres a short step and lets a tall one scroll from its top. */
  .stage { margin: auto; width: 100%; max-width: 860px; display: grid; grid-template-columns: 250px minmax(0, 1fr); gap: 28px; align-items: start; }
  .art { position: sticky; top: 0; display: flex; flex-direction: column; align-items: center; gap: 18px; padding-top: 20px; }
  .bubble { position: relative; padding: 12px 16px; border: 2px solid var(--text); border-radius: 18px; background: var(--surface); font-weight: 600; text-align: center; box-shadow: 4px 4px 0 var(--active); }
  .bubble::after { content: ""; position: absolute; left: 50%; bottom: -8px; width: 12px; height: 12px; background: var(--surface); border: solid var(--text); border-width: 0 2px 2px 0; transform: translateX(-50%) rotate(45deg); }
  .memes { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 14px; padding: 2px 4px 4px 0; }
  .target { font-size: 18px; line-height: 1.5; color: var(--muted); user-select: none; }
  .target .ok { color: var(--text); }
  .target .miss { color: var(--negative); text-decoration: underline; }
  .verdict { font-size: 18px; font-weight: 600; text-align: center; }
  .stamp { align-self: center; justify-self: center; width: fit-content; margin: 6px auto; padding: 4px 14px; border: 3px solid var(--data); border-radius: 8px; color: var(--data); font: 20px/1.2 Impact, "Arial Black", sans-serif; letter-spacing: 0.06em; text-transform: uppercase; rotate: -4deg; animation: stamp 320ms both cubic-bezier(0.2, 1.6, 0.4, 1); }
  @keyframes stamp { from { opacity: 0; transform: scale(2); } }
  .demo { display: grid; gap: 4px; padding: 16px; background: var(--raised); border-radius: var(--radius-card); }
  .demo .written { font-size: 17px; font-weight: 600; animation: appear 500ms 2.5s both ease-out; }
  .word { display: inline-block; animation: appear 240ms both ease-out; }
  .word.filler { color: var(--muted); animation: appear 240ms both ease-out; text-decoration: line-through; }
  @keyframes appear { from { opacity: 0; transform: translateY(4px); } }
  .big { height: 40px; padding: 0 22px; font-size: 14px; }
  .practise { color: var(--muted); }
  .practise q { color: var(--text); font-weight: 500; }
  .panel { padding: 28px; gap: 16px; }
  .panel :global(h1) { font-size: 22px; }
  .perm { display: flex; align-items: center; gap: 12px; padding: 12px 14px; background: var(--raised); border-radius: var(--radius-card); }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 8px; }
  .try { min-height: 84px; border: 1px dashed var(--control); border-radius: var(--radius-card); padding: 16px; display: grid; place-items: center; text-align: center; font-size: 16px; }
  .try.live { border-color: var(--live); }
  .try.result { display: block; text-align: left; border-style: solid; border-color: var(--border); }
  .listening { display: inline-flex; align-items: center; gap: 8px; }
  .error { color: var(--negative); }
  .talk { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  progress { flex: 1; min-width: 120px; max-width: 240px; }
  .pick { cursor: pointer; border: 1px solid transparent; }
  .pick.picked { border-color: var(--control); background: var(--surface); }
  .pick input { accent-color: var(--primary); margin: 0; }
  .download { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  .block { display: block; }
  .models { margin-top: 8px; font-weight: 600; }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; }
  .chip { height: 28px; padding: 0 12px; border-radius: 999px; font-size: 13px; font-weight: 400; color: var(--muted); border-color: var(--border); }
  .chip.on { background: var(--active); border-color: var(--active); color: var(--text); font-weight: 500; }
  @media (max-width: 700px) {
    .stage { grid-template-columns: 1fr; }
    .art { position: static; }
  }
</style>
