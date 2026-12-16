<script lang="ts">
  // The phone app, in words: what it does today. The words come from content.ts.
  import { ANDROID_POINTS, PLAY_LIVE, PLAY_TEXT, PLAY_URL } from "../lib/content";
</script>

<section id="android" class="sec" aria-labelledby="android-title">
  <div class="container and-grid">
    <div class="and-copy">
      <h2 id="android-title">Talk to your phone, too.</h2>
      <p class="lead">On Android, Hams is a keyboard. Free, and the same account as the Mac.</p>
      {#if PLAY_LIVE}
        <a class="btn btn-solid" href={PLAY_URL}>{PLAY_TEXT}</a>
      {:else}
        <p class="soon">{PLAY_TEXT}</p>
        <p class="note">It’s being tested on Google Play now. This page links to it the day it’s public.</p>
      {/if}
    </div>
    <ul class="and-points">
      {#each ANDROID_POINTS as point (point.title)}
        <li>
          <h3>{point.title}</h3>
          <p>{point.text}</p>
        </li>
      {/each}
    </ul>
  </div>
</section>
