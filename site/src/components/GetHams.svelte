<script lang="ts">
  // The closing choice: the DMG, or one line in Terminal that installs Hams without the
  // "can't be checked" warning. The equaliser is the app's pill, turned into a skyline.
  import { DMG, INSTALL_COMMAND, PLAY_LIVE, PLAY_URL, SITE } from "../lib/content";
  import Share from "./Share.svelte";
  import Words from "./Words.svelte";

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

  const bars = Array.from({ length: 96 }, (_, q) => 24 + Math.round(Math.abs(Math.sin(q * 0.7) * Math.cos(q * 0.23)) * 52));
</script>

<section class="get" id="get" aria-labelledby="get-title">
  <div class="wrap">
    <div class="get-grid">
      <div>
        <span class="eyebrow" data-reveal>Download</span>
        <h2 id="get-title"><Words text="Ready to talk?" /></h2>
        <p class="lead" data-reveal>Hams is free. Download it, hold the key, say something.</p>
        <div class="cta-row" data-reveal>
          <a class="btn primary" href={DMG}>
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 4v11" /><path d="m7 11 5 5 5-5" /><path d="M5 20h14" /></svg>
            Download for Mac
          </a>
          <a class="btn ghost" href="{SITE}/install-guide/">Install guide</a>
        </div>
        <p class="fine" data-reveal>
          {#if PLAY_LIVE}
            Using Android? <a href={PLAY_URL}>Get the voice keyboard on Google Play</a>.
          {:else}
            Using Android? The <a href="#android">voice keyboard is coming to Google Play</a>.
          {/if}
        </p>
        <Share />
      </div>
      <div class="cmd" data-reveal>
        <div class="lab">Or, in Terminal</div>
        <p class="p">Skips the macOS warning. Downloads Hams, puts it in Applications and opens it.</p>
        <div class="line">
          <code bind:this={code}>{INSTALL_COMMAND}</code>
          <button class="copy" type="button" onclick={copy}>{copied || "Copy"}</button>
        </div>
      </div>
    </div>
    <div class="eq" aria-hidden="true">{#each bars as h, i (i)}<span style:--i={i} style:height="{h}px"></span>{/each}</div>
    <div class="reqs" data-reveal>
      <span><b>macOS 12</b> or later</span>
      <span><b>Apple Silicon</b> and Intel</span>
      <span><b>Free</b>, with an email sign-in</span>
      <span><b>Code</b> on GitHub</span>
      <span><b>Windows</b> in progress</span>
    </div>
  </div>
</section>
