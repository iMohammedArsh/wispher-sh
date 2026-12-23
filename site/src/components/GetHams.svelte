<script lang="ts">
  // The closing choice, one card for each device. On the Mac the Terminal line comes first: it installs
  // Hams without the "can't be checked" step a DMG from a browser needs.
  import { ANDROID_REQUIRES, DMG, MAC_REQUIRES, PLAY_LIVE, PLAY_TEXT, PLAY_URL, SITE } from "../lib/content";
  import { stagger } from "../lib/motion";
  import { scrollLinked } from "../lib/scroll";
  import InstallLine from "./InstallLine.svelte";
  import ProductHunt from "./ProductHunt.svelte";
  import Share from "./Share.svelte";
  import SnowCap from "./SnowCap.svelte";
  import Wave from "./Wave.svelte";
</script>

<section class="get" id="get" aria-labelledby="get-title" use:scrollLinked={{ mode: "enter", end: 0.1 }}>
  <div class="get-panel">
    <SnowCap />
    <Wave />
    <h2 id="get-title">Ready to talk?</h2>
    <div class="get-grid" use:stagger={{ gap: 90 }}>
      <div class="get-card">
        <h3>For your Mac</h3>
        <p>Paste one line into Terminal. Hams installs and opens, with nothing to approve.</p>
        <InstallLine />
        <p>Press ⌘ Space, type Terminal, paste the line, press Return.</p>
        <div class="actions">
          <a class="btn btn-quiet" href={DMG}>Download the DMG instead</a>
          <a class="btn btn-quiet" href="{SITE}/install-guide/">Install guide</a>
        </div>
        <p class="req">{MAC_REQUIRES}.</p>
      </div>

      <div class="get-card">
        <h3>For your phone</h3>
        <p>Install it, switch Hams on as a keyboard, then hold the space bar.</p>
        <div class="actions">
          <a class="btn" href={PLAY_LIVE ? PLAY_URL : "#android"}>
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 4.5v15l12-7.5z" /></svg>
            {PLAY_TEXT}
          </a>
        </div>
        <p class="req">{ANDROID_REQUIRES}.</p>
      </div>
    </div>
    <p class="get-foot">Free, with an email sign-in. A Windows version is in progress.</p>
    <Share />
    <ProductHunt onDark />
  </div>
</section>
