<script lang="ts">
  // The closing choice, one card for each device. The Mac also has one line for Terminal, which
  // installs Hams without the "can't be checked" warning.
  import { ANDROID_REQUIRES, DMG, INSTALL_COMMAND, MAC_REQUIRES, PLAY_LIVE, PLAY_TEXT, PLAY_URL, SITE } from "../lib/content";
  import { stagger } from "../lib/motion";
  import { scrollLinked } from "../lib/scroll";
  import ProductHunt from "./ProductHunt.svelte";
  import Share from "./Share.svelte";
  import Wave from "./Wave.svelte";

  let copied = $state<"" | "Copied" | "Press ⌘C">("");
  let code: HTMLElement;

  async function copy() {
    try {
      await navigator.clipboard.writeText(INSTALL_COMMAND);
      copied = "Copied";
    } catch {
      // No clipboard access: select the line so ⌘C works.
      const range = document.createRange();
      range.selectNodeContents(code);
      const selection = getSelection();
      selection?.removeAllRanges();
      selection?.addRange(range);
      copied = "Press ⌘C";
    }
    setTimeout(() => (copied = ""), 2000);
  }
</script>

<section class="get" id="get" aria-labelledby="get-title" use:scrollLinked={{ mode: "enter", end: 0.1 }}>
  <div class="get-panel">
    <Wave />
    <h2 id="get-title">Ready to talk?</h2>
    <div class="get-grid" use:stagger={{ gap: 90 }}>
      <div class="get-card">
        <h3>For your Mac</h3>
        <p>Download it, hold the key and say something.</p>
        <div class="actions">
          <a class="btn" href={DMG}>
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 4v11" /><path d="m7 11 5 5 5-5" /><path d="M5 20h14" /></svg>
            Download for Mac
          </a>
          <a class="btn btn-quiet" href="{SITE}/install-guide/">Install guide</a>
        </div>
        <p>Or paste this into Terminal. It skips the macOS warning.</p>
        <div class="line">
          <code bind:this={code}>{INSTALL_COMMAND}</code>
          <button class="btn btn-quiet" type="button" onclick={copy}>{copied || "Copy"}</button>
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
