<script lang="ts">
  // The first screen. The visual is the product's one job as something to try: hold the key and a sample
  // voice speaks; let go and the app's own clean-up rules (lib/clean.ts) write what was said.
  // No microphone is used and nothing is recorded.
  import { clean } from "../lib/clean";
  import { DMG, FRAMES, type Frame, type PillState } from "../lib/content";
  import { reduced } from "../lib/motion";
  import Pair from "./Pair.svelte";
  import Pill from "./Pill.svelte";
  import ProductHunt from "./ProductHunt.svelte";

  type Spoken = Extract<Frame, { raw: string }>;
  const pick = (app: string) => FRAMES.find((f): f is Spoken => "raw" in f && f.app.startsWith(app))!;
  const frames = [pick("Mail"), pick("Slack"), pick("Messages")];
  const APP = ["Mail", "Slack", "Messages"];
  const CTX = ["To: Priya", "Message #design", "iMessage"];
  const WORD_MS = 180;
  /** A shorter press is a tap: Hams then listens to the end by itself, like its hands-free mode. */
  const TAP_MS = 300;

  let index = $state(0);
  let phase = $state<"recording" | "working" | "done">("done");
  let said = $state(0);
  let handsFree = $state(false);
  // The first message is already written, so the page reads as finished with no script.
  let heard = $state(frames[0].raw);
  let written = $state(frames[0].text);
  let section: HTMLElement;

  const words = $derived(frames[index].raw.split(/\s+/));
  const pill = $derived<PillState>(
    phase === "recording"
      ? { kind: "recording", time: `0:0${Math.min(9, Math.max(1, Math.ceil(said / 3)))}` }
      : phase === "working"
        ? { kind: "working", label: "Polishing" }
        : { kind: "done", label: `Pasted into ${APP[index]}` },
  );
  const hint = $derived(phase !== "recording" ? "Press and hold" : handsFree ? "Tap to stop" : "Let go to paste");

  const spoken = new Set<number>();
  let pressedAt = 0;
  let tick: ReturnType<typeof setInterval> | undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;

  function stopTimers() {
    clearInterval(tick);
    clearTimeout(timer);
  }

  function show(i: number) {
    stopTimers();
    index = i;
    phase = "done";
    heard = frames[i].raw;
    written = frames[i].text;
  }

  function press() {
    if (phase === "recording") {
      if (handsFree) finish();
      return;
    }
    stopTimers();
    if (spoken.has(index)) index = (index + 1) % frames.length;
    said = 0;
    handsFree = false;
    phase = "recording";
    pressedAt = performance.now();
    tick = setInterval(() => {
      if (said < words.length) said += 1;
      if (said < words.length) return;
      clearInterval(tick);
      if (handsFree) finish();
    }, WORD_MS);
  }

  function release() {
    if (phase !== "recording" || handsFree) return;
    if (performance.now() - pressedAt < TAP_MS) {
      handsFree = true;
      if (said >= words.length) finish();
    } else if (said === 0) show(index);
    else finish();
  }

  function finish() {
    clearInterval(tick);
    spoken.add(index);
    const all = said >= words.length;
    const raw = words.slice(0, said).join(" ");
    // The whole sentence gets the app's style; a part of it gets the plain clean-up.
    const out = all ? frames[index].text : clean(raw);
    heard = raw;
    phase = "working";
    timer = setTimeout(() => {
      written = out;
      phase = "done";
    }, 600);
  }

  const isKey = (e: KeyboardEvent) => e.key === " " || e.key === "Enter";

  // Right Option works too, while the hero is on screen: the same key the app uses.
  $effect(() => {
    let visible = true;
    const io = new IntersectionObserver(([entry]) => (visible = entry.isIntersecting), { threshold: 0.4 });
    io.observe(section);
    const down = (e: KeyboardEvent) => {
      if (e.code === "AltRight" && !e.repeat && visible) press();
      else if (e.key === "Escape" && phase === "recording") show(index);
    };
    const up = (e: KeyboardEvent) => {
      if (e.code === "AltRight") release();
    };
    addEventListener("keydown", down);
    addEventListener("keyup", up);
    addEventListener("blur", release);

    // Play the first message once, so the key explains itself before anyone touches it.
    if (!reduced()) {
      timer = setTimeout(() => {
        press();
        release();
      }, 900);
    }
    return () => {
      io.disconnect();
      removeEventListener("keydown", down);
      removeEventListener("keyup", up);
      removeEventListener("blur", release);
      stopTimers();
    };
  });
</script>

<section class="hero on-field" aria-labelledby="hero-title" bind:this={section}>
  <div class="container hero-grid">
    <div class="hero-copy">
      <h1 id="hero-title">Hold a key and talk. Hams types it, clean.</h1>
      <p class="lead">Your words land in the app you were in, without the ums. Your voice stays on your Mac.</p>
      <div class="actions">
        <a class="btn btn-light" href={DMG}>
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 4v11" /><path d="m7 11 5 5 5-5" /><path d="M5 20h14" /></svg>
          Download for Mac
        </a>
        <a class="btn btn-line" href="#get">Install with one line</a>
      </div>
      <p class="fine">Free. macOS 12 or later, Apple Silicon and Intel.</p>
      <ProductHunt onDark />
    </div>

    <div class="desk">
      <div class="sheet">
        <div class="sheet-top">
          <div class="seg" role="group" aria-label="Which app to talk into">
            {#each APP as name, i (name)}
              <button type="button" aria-pressed={index === i} onclick={() => show(i)}>{name}</button>
            {/each}
          </div>
          <span class="ctx">{CTX[index]}</span>
        </div>
        <div class="sheet-body" aria-live="polite">
          {#if phase === "recording"}
            <Pair raw={words.slice(0, said).join(" ")} text="" />
          {:else if phase === "working"}
            <Pair raw={heard} text="" />
          {:else if written}
            <Pair raw={heard} text={written} />
          {:else}
            <p class="empty">Nothing to paste. Every word was a filler.</p>
          {/if}
        </div>
      </div>

      <div class="deck">
        <button
          type="button"
          class="key"
          class:down={phase === "recording"}
          aria-label="Talk key. Hold it to play a sample dictation."
          onpointerdown={(e) => {
            if (e.button !== 0) return;
            e.currentTarget.setPointerCapture(e.pointerId);
            press();
          }}
          onpointerup={release}
          onpointercancel={release}
          oncontextmenu={(e) => e.preventDefault()}
          onkeydown={(e) => {
            if (!isKey(e)) return;
            e.preventDefault();
            if (!e.repeat) press();
          }}
          onkeyup={(e) => {
            if (!isKey(e)) return;
            e.preventDefault();
            release();
          }}
          onclick={(e) => {
            // A screen reader activates a button with a click and no press: play the whole message.
            if (e.detail === 0 && phase !== "recording") {
              press();
              release();
            }
          }}
        >
          <span class="glyph" aria-hidden="true">⌥</span>
          <span class="cap" aria-hidden="true">right option</span>
        </button>
        <div class="deck-say">
          <p class="hint">{hint}</p>
          <div class="deck-pill"><Pill state={pill} /></div>
          <p class="note">A sample voice, not your microphone. Right ⌥ on your keyboard works too.</p>
        </div>
      </div>
    </div>
  </div>
</section>
