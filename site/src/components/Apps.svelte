<script lang="ts">
  import { APPS } from "../lib/content";
</script>

<section class="apps" aria-label="Where Hams works">
  <div class="wrap">
    <span class="eyebrow" data-reveal>Pastes into whatever you’re typing in</span>
    <div class="marq" data-reveal>
      <div class="marq-track">
        {#each APPS as app (app)}<span class="ch">{app}</span>{/each}
        {#each APPS as app (app)}<span class="ch" aria-hidden="true">{app}</span>{/each}
      </div>
    </div>
  </div>
</section>
