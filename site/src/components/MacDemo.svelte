<script lang="ts">
  // The Mac demo: hold the talk key and a sample voice speaks; let go and the app's own clean-up
  // rules write what was said.
  import { MAC_SAMPLES, type PillState } from "../lib/content";
  import { Dictation } from "../lib/dictation.svelte";
  import { reduced } from "../lib/motion";
  import Burst from "./Burst.svelte";
  import Pair from "./Pair.svelte";
  import Pill from "./Pill.svelte";

  const demo = new Dictation(MAC_SAMPLES);
  let root: HTMLElement;

  const app = $derived(MAC_SAMPLES[demo.index]);
  const pill = $derived<PillState>(
    demo.phase === "recording"
      ? { kind: "recording", time: `0:0${demo.seconds}` }
      : demo.phase === "working"
        ? { kind: "working", label: "Polishing" }
        : { kind: "done", label: `Pasted into ${app.app}` },
  );
  const hint = $derived(demo.phase !== "recording" ? "Press and hold the key" : demo.handsFree ? "Tap to stop" : "Let go to paste");

  let bursts = $state(0);
  function release() {
    const talking = demo.phase === "recording";
    demo.release();
    if (talking && demo.phase === "working") bursts++;
  }

  const isKey = (e: KeyboardEvent) => e.key === " " || e.key === "Enter";

  // Right Option works too, while the demo is on screen: the same key the app uses.
  $effect(() => {
    let visible = true;
    let first: ReturnType<typeof setTimeout> | undefined;
    const io = new IntersectionObserver(([entry]) => (visible = entry.isIntersecting), { threshold: 0.4 });
    io.observe(root);
    const down = (e: KeyboardEvent) => {
      if (e.code === "AltRight" && !e.repeat && visible) demo.press();
      else if (e.key === "Escape" && demo.phase === "recording") demo.cancel();
    };
    const up = (e: KeyboardEvent) => {
      if (e.code === "AltRight") release();
    };
    const blur = () => demo.release();
    addEventListener("keydown", down);
    addEventListener("keyup", up);
    addEventListener("blur", blur);
    // Play the first message once, so the key explains itself before anyone touches it.
    if (!reduced()) first = setTimeout(() => demo.play(), 900);
    return () => {
      clearTimeout(first);
      io.disconnect();
      removeEventListener("keydown", down);
      removeEventListener("keyup", up);
      removeEventListener("blur", blur);
      demo.stop();
    };
  });
</script>

<div class="mac" bind:this={root}>
  <div class="win" data-ui>
    <div class="win-top">
      <div class="win-apps" role="group" aria-label="Which app to talk into">
        {#each MAC_SAMPLES as s, i (s.app)}
          <button type="button" aria-pressed={demo.index === i} onclick={() => demo.show(i)}>{s.app}</button>
        {/each}
      </div>
      <span class="win-ctx">{app.ctx}</span>
    </div>
    <div class="win-body" aria-live="polite">
      {#if demo.phase === "recording"}
        <Pair raw={demo.partial} text="" />
      {:else if demo.phase === "working"}
        <Pair raw={demo.heard} text="" />
      {:else if demo.written}
        <Pair raw={demo.heard} text={demo.written} />
      {:else}
        <p class="empty">Nothing to paste. Every word was a filler.</p>
      {/if}
    </div>
    <div class="win-pill"><Pill state={pill} /><Burst n={bursts} /></div>
  </div>

  <div class="deck">
    <button
      type="button"
      class="key"
      class:down={demo.phase === "recording"}
      aria-label="Talk key. Hold it to play a sample dictation."
      onpointerdown={(e) => {
        if (e.button !== 0) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        demo.press();
      }}
      onpointerup={release}
      onpointercancel={release}
      oncontextmenu={(e) => e.preventDefault()}
      onkeydown={(e) => {
        if (!isKey(e)) return;
        e.preventDefault();
        if (!e.repeat) demo.press();
      }}
      onkeyup={(e) => {
        if (!isKey(e)) return;
        e.preventDefault();
        release();
      }}
      onclick={(e) => {
        // A screen reader activates a button with a click and no press: play the whole message.
        if (e.detail === 0) demo.play();
      }}
    >
      <span class="glyph" aria-hidden="true">⌥</span>
      <span aria-hidden="true">right option</span>
    </button>
    <div class="deck-say">
      <p class="hint">{hint}</p>
      <p class="deck-note">Right ⌥ on your own keyboard works too.</p>
    </div>
  </div>
</div>
