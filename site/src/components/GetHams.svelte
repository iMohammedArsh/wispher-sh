<script lang="ts">
  // The closing choice: the DMG, or one line in Terminal that installs Hams without the
  // "can't be checked" warning.
  import { DMG, INSTALL_COMMAND, PLAY_LIVE, PLAY_URL, SITE } from "../lib/content";
  import Share from "./Share.svelte";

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

<section class="get on-field" id="get" aria-labelledby="get-title">
  <div class="container">
    <h2 id="get-title">Ready to talk?</h2>
    <div class="get-grid">
      <div>
        <p class="lead">Hams is free. Download it, hold the key, say something.</p>
        <div class="actions">
          <a class="btn btn-light" href={DMG}>
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 4v11" /><path d="m7 11 5 5 5-5" /><path d="M5 20h14" /></svg>
            Download for Mac
          </a>
          <a class="btn btn-line" href="{SITE}/install-guide/">Install guide</a>
        </div>
        <p class="fine">
          {#if PLAY_LIVE}
            Using Android? <a href={PLAY_URL}>Get the voice keyboard on Google Play</a>.
          {:else}
            Using Android? The <a href="#android">voice keyboard is coming to Google Play</a>.
          {/if}
        </p>
      </div>
      <div class="cmd">
        <h3>Or, in Terminal</h3>
        <p>Skips the macOS warning. Downloads Hams, puts it in Applications and opens it.</p>
        <div class="line">
          <code bind:this={code}>{INSTALL_COMMAND}</code>
          <button class="btn btn-light" type="button" onclick={copy}>{copied || "Copy"}</button>
        </div>
      </div>
    </div>
    <ul class="reqs">
      <li><b>macOS 12</b> or later</li>
      <li><b>Apple Silicon</b> and Intel</li>
      <li><b>Free</b>, with an email sign-in</li>
      <li><b>Code</b> on GitHub</li>
      <li><b>Windows</b> in progress</li>
    </ul>
    <Share />
  </div>
</section>
