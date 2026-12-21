<script lang="ts">
  // The Hams keyboard on Android, as released: Fix, Polite and Saved above the letters, and a space bar
  // you hold to talk. With `live` it can be tried; without, it is a picture.
  import { PHONE_SAMPLES } from "../lib/content";
  import { Dictation } from "../lib/dictation.svelte";
  import { reduced } from "../lib/motion";
  import Burst from "./Burst.svelte";

  let { live = false }: { live?: boolean } = $props();

  const demo = new Dictation(PHONE_SAMPLES, { tapLocks: false });
  let tapped = $state(false);

  const rows = ["qwertyuiop", "asdfghjkl", "zxcvbnm"];
  const talking = $derived(demo.phase === "recording");
  const hint = $derived(
    tapped ? "A tap types a space. Hold it to talk." : talking ? (demo.handsFree ? "Tap “Stop and write” when you’re done" : "Let go to write") : "Hold the space bar",
  );
  const isKey = (e: KeyboardEvent) => e.key === " " || e.key === "Enter";

  function press() {
    tapped = false;
    demo.press();
  }
  let bursts = $state(0);
  function release() {
    const talking = demo.phase === "recording";
    if (demo.release()) tapped = true;
    else if (talking && demo.phase === "working") bursts++;
  }

  $effect(() => {
    if (!live) return;
    let first: ReturnType<typeof setTimeout> | undefined;
    if (!reduced()) first = setTimeout(() => demo.play(), 500);
    const esc = (e: KeyboardEvent) => {
      if (e.key === "Escape" && demo.phase === "recording") demo.cancel();
    };
    addEventListener("keydown", esc);
    addEventListener("blur", release);
    return () => {
      clearTimeout(first);
      removeEventListener("keydown", esc);
      removeEventListener("blur", release);
      demo.stop();
    };
  });
</script>

<div class="phone-wrap">
  <div
    class="phone"
    data-ui
    role={live ? undefined : "img"}
    aria-label={live ? undefined : "The Hams keyboard on Android: Fix, Polite and Saved above the letters, and a space bar you hold to talk."}
  >
    {#if live}
      <div class="ph-chat">
        <p class="ph-who">Sam</p>
        <p class="ph-bubble">Where are you? We’re about to start.</p>
        <p class="ph-box" class:empty={demo.phase !== "done"} aria-live="polite">{demo.phase === "done" ? demo.written : "Message"}</p>
        <Burst n={bursts} />
      </div>
    {/if}
    <div class="kb">
      <div class="kb-strip" aria-hidden="true">
        <span class="kb-mode">
          <span><svg viewBox="0 0 24 24"><path d="M12 4a2.5 2.5 0 0 0-2.5 2.5v5a2.5 2.5 0 0 0 5 0v-5A2.5 2.5 0 0 0 12 4z M6.5 11a5.5 5.5 0 0 0 11 0 M12 16.5V20" /></svg></span>
          <span class="on"><svg viewBox="0 0 24 24"><path d="M3.5 7h17v10h-17z M7 10.5h.01 M10.5 10.5h.01 M14 10.5h.01 M17 10.5h.01 M8 14h8" /></svg></span>
        </span>
        <span class="chip main">Fix</span>
        <span class="chip">Polite</span>
        <span class="chip">Saved</span>
      </div>
      <div class="kb-rows" aria-hidden="true">
        {#each rows as row, r (row)}
          <div class="kb-row" class:mid={r === 1}>
            {#if r === 2}<span class="k side">⇧</span>{/if}
            {#each row as letter (letter)}<span class="k">{letter}</span>{/each}
            {#if r === 2}<span class="k side">⌫</span>{/if}
          </div>
        {/each}
      </div>
      <div class="kb-row kb-bottom">
        <span class="k side" aria-hidden="true">?123</span>
        <span class="k side" aria-hidden="true">EN</span>
        <span class="k" aria-hidden="true">,</span>
        {#if live}
          <button
            type="button"
            class="k space"
            aria-label="Space bar. Hold it to play a sample dictation."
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
              if (e.detail === 0) demo.play();
            }}>hold to talk</button
          >
        {:else}
          <span class="k space">hold to talk</span>
        {/if}
        <span class="k" aria-hidden="true">.</span>
        <span class="k enter" aria-hidden="true">⏎</span>
      </div>

      {#if talking}
        <div class="voice">
          <p class="voice-top"><span class="rec"></span>REC<span class="num">0:0{demo.seconds}</span></p>
          <p class="voice-words" class:waiting={!demo.partial}>{demo.partial || "Say something…"}</p>
          <span class="levels" aria-hidden="true">{#each { length: 24 } as _, i (i)}<i style:--n={i}></i>{/each}</span>
          <p class="voice-hint">{demo.handsFree ? "Hands-free is on" : "Slide up to lock · slide left to cancel"}</p>
          {#if demo.handsFree}
            <button type="button" class="voice-go" onclick={() => demo.finish()}>Stop and write</button>
          {:else}
            <span class="voice-go">Release to write</span>
          {/if}
        </div>
      {/if}
    </div>
  </div>
  {#if live}
    <p class="hint" aria-live="polite">{hint}</p>
  {/if}
</div>
