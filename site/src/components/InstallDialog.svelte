<script lang="ts">
  // What every "Get it for Mac" link opens: the Terminal line first, because it installs with nothing to
  // approve, and the DMG for anyone who would rather not. Without script those links go to the install guide.
  import { DMG, SITE } from "../lib/content";
  import InstallLine from "./InstallLine.svelte";

  let dialog: HTMLDialogElement;

  $effect(() => {
    const open = (e: MouseEvent) => {
      if (!(e.target as Element).closest("a[data-install]")) return;
      if (e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || !dialog.showModal) return;
      e.preventDefault();
      dialog.showModal();
      // The thing to do is copy, so start there (not on the close button).
      dialog.querySelector<HTMLElement>(".line .btn")?.focus();
    };
    document.addEventListener("click", open);
    return () => document.removeEventListener("click", open);
  });
</script>

<!-- A click on the dialog itself is a click on the backdrop; Escape closes it too. -->
<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<dialog class="install" bind:this={dialog} aria-labelledby="install-title" onclick={(e) => e.target === dialog && dialog.close()}>
  <div class="install-in">
    <button class="install-x" type="button" aria-label="Close" onclick={() => dialog.close()}>
      <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8" /></svg>
    </button>
    <h2 id="install-title">Install on your Mac.</h2>
    <p>One line, about a minute, nothing to approve in System Settings.</p>
    <InstallLine />
    <ol class="install-steps">
      <li>Copy the line.</li>
      <li>Press <kbd>⌘</kbd> <kbd>Space</kbd>, type Terminal, press Return.</li>
      <li>Press <kbd>⌘</kbd> <kbd>V</kbd>, then Return. Hams opens.</li>
    </ol>
    <p class="note">macOS may warn you about pasting a command copied from the web. You can <a href="{SITE}/install">read the script</a> first.</p>
    <div class="install-other">
      <p>Rather not use Terminal? The DMG works too, but macOS asks you to approve Hams once in System Settings.</p>
      <div class="actions">
        <a class="btn btn-quiet" href={DMG}>Download the DMG</a>
        <a class="btn btn-quiet" href="{SITE}/install-guide/">Step-by-step guide</a>
      </div>
    </div>
  </div>
</dialog>
