<script lang="ts">
  import { COMMANDS } from "../lib/content";
  import Pill from "./Pill.svelte";
  import Words from "./Words.svelte";

  const left = COMMANDS.filter((c) => c.kind !== "Say");
  const right = COMMANDS.filter((c) => c.kind === "Say");
</script>

{#snippet row(c: (typeof COMMANDS)[number], first = false)}
  <div class="krow" data-reveal>
    <span class="kind">{c.kind}</span>
    <span>
      {#if c.prefix}<span class="pre">{c.prefix}</span>{/if}{#each c.keys ?? [] as key, k (k)}<span class="kbd" class:press={first}>{key}</span>{/each}{#if c.say}<span class="say">{c.say}</span>{/if}
    </span>
    <span class="does">{c.does}</span>
  </div>
{/snippet}

<section id="keys" aria-labelledby="keys-title">
  <div class="wrap">
    <span class="eyebrow" data-reveal>Shortcuts and voice commands</span>
    <h2 id="keys-title" style="max-width: 16ch"><Words text="Two hands, or none." /></h2>
    <figure class="pills" data-reveal aria-label="The Hams pill while recording, while writing, and when done">
      <Pill state={{ kind: "recording", time: "0:12" }} />
      <Pill state={{ kind: "working", label: "Polishing" }} />
      <Pill state={{ kind: "done", label: "Pasted into Notes" }} />
      <figcaption>The pill sits at the bottom of your screen and never takes the focus from your app.</figcaption>
    </figure>
    <div class="keys-grid">
      <div>{#each left as c, i (i)}{@render row(c, i === 0)}{/each}</div>
      <div>{#each right as c, i (i)}{@render row(c)}{/each}</div>
    </div>
  </div>
</section>
