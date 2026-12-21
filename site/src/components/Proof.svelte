<script lang="ts">
  // Four facts as four bars of unequal height, the way the app's icon draws a voice.
  import { PROOF } from "../lib/content";
  import { stagger } from "../lib/motion";
</script>

<section class="sec facts" aria-labelledby="facts-title">
  <div class="container">
    <h2 id="facts-title">Small app, plain facts.</h2>
    <ul class="bars" use:stagger={{ gap: 90 }}>
      {#each PROOF as fact (fact.big)}
        <li>
          <b>{fact.big}</b>
          <span>{fact.says}</span>
          <p>{fact.text}</p>
        </li>
      {/each}
    </ul>
  </div>
</section>
