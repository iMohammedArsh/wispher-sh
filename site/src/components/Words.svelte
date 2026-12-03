<script lang="ts">
  // A heading or sentence split into words, so scroll.ts can move each word:
  // "mask" words rise out of a clip (headings), "fade" words light up (the statement).
  // The words are plain inline text until the script runs, so nothing is hidden without it.
  let { text, kind = "mask" }: { text: string; kind?: "mask" | "fade" } = $props();
  const words = $derived(text.split(" "));
</script>

{#each words as word, i (i)}{i ? " " : ""}{#if kind === "mask"}<span class="sw"><span>{word}</span></span>{:else}<span class="sw2">{word}</span>{/if}{/each}
