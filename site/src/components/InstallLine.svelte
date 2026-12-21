<script lang="ts">
  // The one line for Terminal, with a button that copies it.
  import { INSTALL_COMMAND } from "../lib/content";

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

<div class="line">
  <code bind:this={code}>{INSTALL_COMMAND}</code>
  <button class="btn" type="button" onclick={copy}><span aria-live="polite">{copied || "Copy"}</span></button>
</div>
