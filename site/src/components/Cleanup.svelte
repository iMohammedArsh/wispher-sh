<script lang="ts">
  // One dictation, played by scrolling: the words arrive as they are said, the fillers fall out, "scratch
  // that" takes its sentence with it, and what is left lands. With no script, or under reduced motion, it
  // is all laid out at once: what was said with the cut words struck through, then what lands.
  import { flip } from "svelte/animate";
  import { CLEANUP, CLEANUP_STEPS } from "../lib/content";
  import { animated, clamp, scrollLinked } from "../lib/scroll";
  import Pill from "./Pill.svelte";

  const words = CLEANUP.flatMap((part) => part.text.split(" ").map((w) => ({ w, cut: part.cut }))).map((word, id) => ({ ...word, id }));
  const said = CLEANUP.map((c) => c.text).join(" ");
  const written = CLEANUP.filter((c) => !c.cut).map((c) => c.text).join(" ");

  let live = $state(false);
  let p = $state(0);
  $effect(() => {
    live = animated();
  });

  const stage = $derived(!live ? 3 : p < 0.34 ? 0 : p < 0.55 ? 1 : p < 0.76 ? 2 : 3);
  const heard = $derived(Math.max(2, Math.ceil(clamp(p / 0.28) * words.length)));
  const shown = $derived(live ? words.filter((w) => !(w.cut === "filler" && stage >= 1) && !(w.cut === "scratch" && stage >= 2)) : words);

  /** A cut word tips over and drops out of the sentence. */
  function fall(_: Element, { i }: { i: number }) {
    const tilt = (i % 2 ? 1 : -1) * (14 + ((i * 7) % 24));
    return { duration: 560, delay: (i % 5) * 45, css: (t: number, u: number) => `transform: translateY(${u * u * 140}px) rotate(${u * tilt}deg); opacity: ${t}` };
  }
  function land(_: Element) {
    return { duration: 320, css: (t: number) => `opacity: ${t}; transform: scale(${0.7 + t * 0.3})` };
  }
</script>

<section id="how" class="scene" class:live aria-labelledby="how-title" use:scrollLinked={{ mode: "pin", on: (v) => (p = v) }}>
  <div class="scene-pin">
    <div class="container scene-in">
      <h2 id="how-title">Talk messy. <span class="grad">Land clean.</span></h2>

      <div class="scene-card stage-{stage}">
        <p class="sr">You say: {said} Hams writes: {written}</p>
        <div class="scene-top" aria-hidden="true">
          <span class="scene-tag">{stage === 3 && live ? "Hams writes" : "You say"}</span>
          <span class="scene-wave" class:on={stage === 0}>{#each { length: 16 } as _, i (i)}<i style:--n={i}></i>{/each}</span>
        </div>
        <p class="scene-words" aria-hidden="true">
          {#each shown as word (word.id)}
            <span class="word {word.cut ?? 'keep'}" class:unsaid={live && stage === 0 && word.id >= heard} animate:flip={{ duration: 560 }} in:land out:fall={{ i: word.id }}>{word.w}</span>
          {/each}
        </p>
        {#if !live}<p class="scene-final" aria-hidden="true">{written}</p>{/if}
        <div class="scene-pill" class:show={stage === 3}><Pill state={{ kind: "done", label: "Pasted" }} /></div>
      </div>

      <div class="scene-say">
        {#each CLEANUP_STEPS as s, i (s.name)}
          <div class="scene-step" class:on={stage === i}>
            <h3>{s.name}</h3>
            <p>{s.text}</p>
          </div>
        {/each}
      </div>
      <div class="scene-dots" aria-hidden="true">{#each CLEANUP_STEPS as s, i (s.name)}<i class:on={stage === i}></i>{/each}</div>
    </div>
  </div>
</section>
