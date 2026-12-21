<script lang="ts">
  // The first screen: what Hams is, both ways to get it, and the thing to try. The big shape behind the
  // demo is one of the five bars in the app's icon.
  import { DMG, PLAY_LIVE, PLAY_TEXT, PLAY_URL } from "../lib/content";
  import MacDemo from "./MacDemo.svelte";
  import Phone from "./Phone.svelte";

  let device = $state<"mac" | "android">("mac");
</script>

<section class="hero" aria-labelledby="hero-title">
  <div class="container hero-grid">
    <div class="hero-copy">
      <h1 id="hero-title">You talk.<br />Hams types.</h1>
      <p class="lead">Hold a key on your Mac, or the space bar on your Android phone, and say it. Clean text appears where you were typing, without the ums.</p>
      <div class="actions">
        <a class="btn" href={DMG}>
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 4v11" /><path d="m7 11 5 5 5-5" /><path d="M5 20h14" /></svg>
          Download for Mac
        </a>
        <a class="btn" href={PLAY_LIVE ? PLAY_URL : "#android"}>
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 4.5v15l12-7.5z" /></svg>
          {PLAY_TEXT}
        </a>
      </div>
      <p class="fine">Free voice typing. macOS 12 or later, and Android 8 or later.</p>
    </div>

    <div class="stage">
      <div class="seg" role="group" aria-label="Which device to try">
        <button type="button" aria-pressed={device === "mac"} onclick={() => (device = "mac")}>Mac</button>
        <button type="button" aria-pressed={device === "android"} onclick={() => (device = "android")}>Android</button>
      </div>
      <p class="stage-note">A sample voice plays, not your microphone.</p>
      {#if device === "mac"}
        <MacDemo />
      {:else}
        <Phone live />
      {/if}
    </div>
  </div>
</section>
