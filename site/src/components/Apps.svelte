<script lang="ts">
  import { APPS } from "../lib/content";
</script>

<div class="apps">
  <p>Pastes into whatever you’re typing in.</p>
  <ul aria-label="Some of them">
    {#each APPS as app (app)}<li>{app}</li>{/each}
  </ul>
</div>
