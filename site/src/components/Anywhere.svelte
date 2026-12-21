<script lang="ts">
  // Two bands of places people type, sliding past each other as you scroll.
  import { ANYWHERE } from "../lib/content";
  import { scrollLinked } from "../lib/scroll";
</script>

<section class="sec any" aria-labelledby="any-title" use:scrollLinked={{ mode: "pass" }}>
  <div class="container head center">
    <h2 id="any-title">Works wherever you type.</h2>
    <p class="lead">On a Mac, Hams pastes at your cursor. On Android, it is your keyboard.</p>
  </div>
  {#each ANYWHERE as row, r (r)}
    <div class="belt">
      <ul class="band" class:back={r === 1}>
        {#each [0, 1, 2] as copy (copy)}
          {#each row as name, i (name)}<li class="t{(i + r * 3) % 6}" aria-hidden={copy > 0 ? "true" : undefined}>{name}</li>{/each}
        {/each}
      </ul>
    </div>
  {/each}
</section>
