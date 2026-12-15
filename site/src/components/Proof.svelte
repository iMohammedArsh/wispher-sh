<script lang="ts">
  // Four facts set as type, not as tiles: a big phrase, what it counts, one plain line.
  import { PROOF } from "../lib/content";
</script>

<section class="proof" aria-label="What you get">
  <div class="wrap">
    <ul class="proof-grid">
      {#each PROOF as fact (fact.big)}
        <li data-reveal>
          <b class="big">{fact.big}</b>
          <span class="says">{fact.says}</span>
          <p>{fact.text}</p>
        </li>
      {/each}
    </ul>
  </div>
</section>
