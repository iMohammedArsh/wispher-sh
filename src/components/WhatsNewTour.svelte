<script lang="ts">
  // What changed, shown once after an update as a few slides.
  import { fly } from "svelte/transition";
  import { app } from "../lib/state.svelte";
  import type { Release } from "../lib/whatsnew";
  import Buddy from "./Buddy.svelte";

  let { release, onclose }: { release: Release; onclose: () => void } = $props();

  let at = $state(0);
  const slides = $derived(release.slides);
  const slide = $derived(slides[at]);
  const last = $derived(at >= slides.length - 1);

  function show(route: NonNullable<typeof slide.show>) {
    onclose();
    if (route === "dictionary") app.openWriting();
    else if (route === "history") app.searchHistory();
    else if (route === "settings") app.openSettings("general");
    else app.route = route;
  }

  function keydown(event: KeyboardEvent) {
    if (event.key === "Escape") onclose();
    else if (event.key === "ArrowRight" && !last) at++;
    else if (event.key === "ArrowLeft" && at > 0) at--;
  }
</script>

<svelte:window onkeydown={keydown} />

<div class="scrim">
  <div class="tour" role="dialog" aria-modal="true" aria-labelledby="tour-title">
    <p class="small muted">New in Hams {release.version}</p>
    {#if slide}
      {#key at}
        <div class="slide" in:fly={{ x: 28, duration: 300 }}>
          <Buddy pose={slide.pose} size={170} />
          <h2 id="tour-title">{slide.title}</h2>
          <p class="muted">{slide.text}</p>
          {#if slide.show}
            {@const route = slide.show}
            <button class="small" onclick={() => show(route)}>Show me</button>
          {/if}
        </div>
      {/key}
    {/if}
    <div class="dots" aria-hidden="true">
      {#each slides as _, i (i)}<span class:on={i === at}></span>{/each}
    </div>
    <div class="actions">
      <button class="ghost" onclick={onclose}>{last ? "" : "Skip"}</button>
      <span class="grow"></span>
      {#if at > 0}<button onclick={() => at--}>Back</button>{/if}
      <button class="primary" onclick={() => (last ? onclose() : at++)}>{last ? "Got it" : "Next"}</button>
    </div>
  </div>
</div>

<style>
  .scrim { position: fixed; inset: 0; z-index: 60; display: grid; place-items: center; padding: 24px; background: rgb(0 0 0 / 0.45); animation: fade 200ms ease-out; }
  .tour { width: min(460px, 100%); max-height: 100%; overflow-y: auto; display: flex; flex-direction: column; align-items: center; gap: 14px; padding: 22px 24px 18px; border: 1px solid var(--border); border-radius: 14px; background: var(--surface); box-shadow: 0 16px 48px rgb(0 0 0 / 0.22); animation: rise 260ms ease-out; }
  .slide { display: flex; flex-direction: column; align-items: center; gap: 10px; text-align: center; min-height: 326px; }
  .slide p { max-width: 36ch; }
  h2 { font-size: 20px; }
  .dots { display: flex; gap: 6px; }
  .dots span { width: 6px; height: 6px; border-radius: 999px; background: var(--control); transition: width 200ms, background 200ms; }
  .dots span.on { width: 18px; background: var(--data); }
  .actions { display: flex; gap: 8px; width: 100%; }
  .actions .ghost:empty { visibility: hidden; }
  @keyframes fade { from { opacity: 0; } }
  @keyframes rise { from { transform: translateY(10px); opacity: 0; } }
</style>
