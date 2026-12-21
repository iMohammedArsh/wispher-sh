<script lang="ts">
  // The page's own demo: pick a spoken command or type the way you'd talk, and see what Hams' clean-up
  // (before any AI polish) writes. It runs the same rules the apps are built with.
  import { clean } from "../lib/clean";
  import { EXAMPLES } from "../lib/content";
  import Keys from "./Keys.svelte";
  import Pair from "./Pair.svelte";

  let spoken = $state(EXAMPLES[1].text);
  let chosen = $state(1);
  const written = $derived(clean(spoken));

  function pick(i: number) {
    chosen = i;
    spoken = EXAMPLES[i].text;
  }
</script>

<section id="try" class="sec" aria-labelledby="try-title">
  <div class="container">
    <div class="head">
      <h2 id="try-title">See what Hams changed.</h2>
      <p class="lead">Dropped words are struck through, added ones underlined. Pick a command, or type the way you talk.</p>
    </div>

    <div class="try-grid">
      <div class="says" role="group" aria-label="Voice commands">
        {#each EXAMPLES as example, i (example.say)}
          <button type="button" aria-pressed={chosen === i} onclick={() => pick(i)}>
            <b>{example.say}</b>
            <span>{example.does}</span>
          </button>
        {/each}
        <p class="note">On either app, say a snippet’s name and Hams types your saved text.</p>
      </div>

      <div class="try-box">
        <label for="tryInput">What you say</label>
        <textarea id="tryInput" spellcheck="false" bind:value={spoken} oninput={() => (chosen = -1)}></textarea>
        <div class="try-out" aria-live="polite">
          {#if written}
            <Pair raw={spoken} text={written} />
          {:else}
            <p class="empty">Nothing left to paste. Every word was a filler or got scratched.</p>
          {/if}
        </div>
        <p class="note">A simplified version of the real clean-up, running in this page. Nothing you type leaves it.</p>
      </div>
    </div>

    <Keys />
  </div>
</section>
