<script lang="ts">
  // The page's own demo: type the way you'd talk and see what Hams' clean-up (before any AI polish) writes.
  // It runs the same rules the apps are built with (lib/clean.ts reads rules/rules.json).
  import { clean } from "../lib/clean";
  import { EXAMPLES } from "../lib/content";
  import { onceInView, typeOut } from "../lib/motion";
  import Pair from "./Pair.svelte";
  import Words from "./Words.svelte";

  const CHIPS = ["New paragraph", "Filler words", "Scratch that"];
  let spoken = $state(EXAMPLES[0].text);
  let chosen = $state(0);
  let section: HTMLElement;
  let stopTyping = () => {};
  const written = $derived(clean(spoken));

  // The first time the box is on screen it types its example out, as if someone were saying it.
  // Any touch from the visitor stops it.
  $effect(() => {
    if (!document.documentElement.classList.contains("anim")) return;
    const text = EXAMPLES[0].text;
    const stop = onceInView(
      section,
      () => {
        spoken = "";
        stopTyping = typeOut(text, (s) => (spoken = s), { speed: 30 });
      },
      "0px 0px -30% 0px",
    );
    return () => {
      stop();
      stopTyping();
    };
  });

  function pick(i: number) {
    stopTyping();
    chosen = i;
    spoken = EXAMPLES[i].text;
  }
</script>

<section id="try" aria-labelledby="try-title" bind:this={section}>
  <div class="wrap try-grid">
    <div>
      <span class="eyebrow" data-reveal>The Heard and Written pair</span>
      <h2 id="try-title"><Words text="See what Hams changed." /></h2>
      <p class="lead" data-reveal>
        Every dictation keeps both versions: what Whisper heard, and what landed in your app. Dropped words are struck through. Added or changed words are underlined. Type below to see the clean-up work.
      </p>
      <div class="chips" role="group" aria-label="Examples" data-reveal>
        {#each CHIPS as chip, i (chip)}
          <button class="chip" type="button" aria-pressed={chosen === i} onclick={() => pick(i)}>{chip}</button>
        {/each}
      </div>
    </div>
    <div class="try-card" data-reveal>
      <label for="tryInput">What you say</label>
      <textarea
        id="tryInput"
        spellcheck="false"
        bind:value={spoken}
        oninput={() => {
          stopTyping();
          chosen = -1;
        }}
        onfocus={() => stopTyping()}
      ></textarea>
      <div aria-live="polite">
        {#if written}
          <Pair raw={spoken} text={written} />
        {:else}
          <p class="empty">Nothing left to paste. Every word was a filler or got scratched.</p>
        {/if}
      </div>
      <p class="note-sm">A simplified version of the real clean-up, running in this page. Nothing you type leaves it.</p>
    </div>
  </div>
</section>
