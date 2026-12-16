<script lang="ts">
  import { COMMANDS } from "../lib/content";

  const presses = COMMANDS.filter((c) => c.kind !== "Say");
</script>

<div class="keys" id="keys">
  <div>
    <h3 id="keys-title">Two hands, or none.</h3>
    <p>The pill sits at the bottom of your screen and never takes the focus from your app.</p>
  </div>
  <ul aria-labelledby="keys-title">
    {#each presses as c (c.does)}
      <li>
        <span class="combo">
          {#if c.prefix}<span>{c.prefix}</span>{/if}
          {#each c.keys ?? [] as key (key)}<kbd>{key}</kbd>{/each}
          {#if c.say}<span>{c.say}</span>{/if}
        </span>
        <span class="does">{c.does}</span>
      </li>
    {/each}
  </ul>
</div>
