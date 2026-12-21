<script lang="ts">
  // What the Mac app can do, as cards that stack while you scroll, each with its real screen.
  import { TOUR } from "../lib/content";
  import { stacked } from "../lib/scroll";
</script>

<section id="features" class="sec" aria-labelledby="features-title">
  <div class="container">
    <div class="head center">
      <h2 id="features-title">More on the Mac.</h2>
      <p class="lead">The key types for you. The app remembers, learns and takes notes.</p>
    </div>
    <ol class="stack" use:stacked>
      {#each TOUR as t, i (t.id)}
        <li class="card t{i % 6}" style:--i={i}>
          <div class="card-copy">
            <h3>{t.title}</h3>
            <p>{t.text}</p>
          </div>
          <div class="card-shot" class:wide={!t.themed}>
            {#if t.themed}
              <picture>
                <source media="(prefers-color-scheme: dark)" srcset="{t.src}-dark.jpg?v=2" />
                <img src="{t.src}-light.jpg?v=2" width={t.width} height={t.height} alt={t.alt} loading="lazy" />
              </picture>
            {:else}
              <img src={t.src} width={t.width} height={t.height} alt={t.alt} loading="lazy" />
            {/if}
          </div>
        </li>
      {/each}
    </ol>
  </div>
</section>
