<script lang="ts">
  // The Heard / Written pair (the same word diff the app uses, src/lib/diff.ts):
  // dropped words are struck through, added or changed words underlined.
  // With no `text` yet, only what was heard is shown (the dictation is still in progress).
  import { changeSummary, diffWords, type Run } from "../../../src/lib/diff";

  let { raw, text, note = false }: { raw: string; text: string; note?: boolean } = $props();

  const pending = $derived(!text);
  const diff = $derived(diffWords(raw, text));
  const same = $derived(!pending && (!raw.trim() || (diff.dropped === 0 && diff.added === 0)));
  const summary = $derived(changeSummary(diff));
</script>

{#snippet line(runs: Run[])}
  {#each runs as run, r (r)}
    {#if run.kind === "keep"}
      {#each run.words as word, w (w)}{#if word === "\n"}<br />{:else}{r || w ? " " : ""}{word}{/if}{/each}
    {:else}
      {r ? " " : ""}<span class={run.kind}>{#each run.words as word, w (w)}{#if word === "\n"}<br />{:else}{w ? " " : ""}{word}{/if}{/each}</span>
    {/if}
  {/each}
{/snippet}

<div class="hw">
  {#if !same}
    <div class="heard">
      <div class="lab">Heard</div>
      <p class="txt">{#if pending}{raw}{:else}{@render line(diff.heard)}{/if}</p>
    </div>
  {/if}
  <div class="written">
    <div class="lab">Written</div>
    <p class="txt">{#if !pending}{@render line(diff.written)}{/if}</p>
  </div>
  {#if note && !pending}
    <p class="hw-note">{same ? "Written as heard, with punctuation and capitals added." : summary}</p>
  {/if}
</div>
