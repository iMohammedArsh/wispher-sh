<script lang="ts">
  // The first screen: what Hams is, both ways to get it, and the thing to try. The crossed-out words are
  // what Hams leaves out; they drift away as you scroll.
  import { PLAY_LIVE, PLAY_TEXT, PLAY_URL, SITE } from "../lib/content";
  import { scrollLinked } from "../lib/scroll";
  import MacDemo from "./MacDemo.svelte";
  import Phone from "./Phone.svelte";

  let device = $state<"mac" | "android">("mac");
  const fillers = ["um", "uh", "you know", "scratch that", "erm", "like…"];
</script>

<section class="hero" aria-labelledby="hero-title" use:scrollLinked={{ mode: "leave" }}>
  <div class="floaters" aria-hidden="true">
    {#each fillers as word, i (word)}<span class="floater f{i}"><s>{word}</s></span>{/each}
  </div>

  <div class="container hero-copy">
    <p class="xmas-bit greet">
      <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 2 4 7h2l-3 4h4v3h2v-3h4l-3-4h2z" /><path d="m8 0 .7 1.3L10 2 8.700 2.700 8 4l-.7-1.3L6 2l1.300-.7z" /></svg>
      Merry Christmas from Hams
    </p>
    <h1 id="hero-title">
      <span class="pop" style:--i="0">You</span> <span class="pop" style:--i="1">talk.</span><br />
      <span class="pop grad" style:--i="2">Hams</span> <span class="pop grad" style:--i="3">types.</span>
    </h1>
    <p class="lead">Hold a key on your Mac, or the space bar on your Android phone, and say it. Clean text appears where you were typing, without the ums.</p>
    <div class="actions">
      <a class="btn" href="{SITE}/install-guide/" data-install>
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 4v11" /><path d="m7 11 5 5 5-5" /><path d="M5 20h14" /></svg>
        Get it for Mac
      </a>
      <a class="btn btn-quiet" href={PLAY_LIVE ? PLAY_URL : "#android"}>
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 4.5v15l12-7.5z" /></svg>
        {PLAY_TEXT}
      </a>
    </div>
    <p class="fine">Free voice typing. macOS 12 or later, and Android 8 or later.</p>
  </div>

  <div class="container" use:scrollLinked={{ mode: "enter", end: 0.15 }}>
    <div class="stage">
      <div class="seg" class:right={device === "android"} role="group" aria-label="Which device to try">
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
