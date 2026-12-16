<script lang="ts">
  // Why it exists, in one large sentence, then four facts set as type and the apps it pastes into.
  import { PROOF } from "../lib/content";
  import Apps from "./Apps.svelte";
  import Statement from "./Statement.svelte";
</script>

<section class="sec proof" aria-label="Why Hams">
  <div class="container">
    <Statement />
    <ul class="figures">
      {#each PROOF as fact (fact.big)}
        <li>
          <b class="big">{fact.big}</b>
          <span class="says">{fact.says}</span>
          <p>{fact.text}</p>
        </li>
      {/each}
    </ul>
    <Apps />
  </div>
</section>
