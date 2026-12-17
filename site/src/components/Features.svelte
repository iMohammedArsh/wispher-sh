<script lang="ts">
  // What Hams can do: a row of choices, and the real Mac app's screen for the one picked.
  import { TOUR } from "../lib/content";

  let tab = $state(TOUR[0].id);

  function keys(e: KeyboardEvent) {
    const i = TOUR.findIndex((t) => t.id === tab);
    const to = e.key === "ArrowRight" ? i + 1 : e.key === "ArrowLeft" ? i - 1 : e.key === "Home" ? 0 : e.key === "End" ? TOUR.length - 1 : null;
    if (to === null) return;
    e.preventDefault();
    tab = TOUR[(to + TOUR.length) % TOUR.length].id;
    document.getElementById(`t-${tab}`)?.focus();
  }
</script>

<section id="features" class="sec" aria-labelledby="features-title">
  <div class="container">
    <div class="head">
      <h2 id="features-title">Switch on what you need.</h2>
    </div>
    <div class="tabs" role="tablist" aria-label="Features">
      {#each TOUR as t (t.id)}
        <button
          type="button"
          role="tab"
          id="t-{t.id}"
          aria-selected={tab === t.id}
          aria-controls="p-{t.id}"
          tabindex={tab === t.id ? 0 : -1}
          onclick={() => (tab = t.id)}
          onkeydown={keys}>{t.title}</button
        >
      {/each}
    </div>
    {#each TOUR as t (t.id)}
      <div class="tour" id="p-{t.id}" role="tabpanel" aria-labelledby="t-{t.id}" hidden={tab !== t.id}>
        <p>{t.text}</p>
        <div class="shot" class:wide={!t.themed}>
          {#if t.themed}
            <picture>
              <source media="(prefers-color-scheme: dark)" srcset="{t.src}-dark.jpg?v=2" />
              <img src="{t.src}-light.jpg?v=2" width={t.width} height={t.height} alt={t.alt} loading="lazy" />
            </picture>
          {:else}
            <img src={t.src} width={t.width} height={t.height} alt={t.alt} loading="lazy" />
          {/if}
        </div>
      </div>
    {/each}
  </div>
</section>
