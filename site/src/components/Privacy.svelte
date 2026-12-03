<script lang="ts">
  // Everything Hams sends over the network, as a list you can check. Turning AI polish on adds
  // the one thing that then leaves: the written text.
  import { LEDGER, PRIVACY } from "../lib/content";
  import Words from "./Words.svelte";

  let polish = $state(false);

  const ICON: Record<string, string> = {
    "Your voice": "M5 11h14v9H5z M8 11V8a4 4 0 0 1 8 0v3",
    "Speech model": "M12 4v11 M7 11l5 5 5-5 M5 20h14",
    "Update check": "M20 12a8 8 0 1 1-2.3-5.7 M20 4v4h-4",
    Account: "M12 4a4 4 0 1 0 0 8 4 4 0 0 0 0-8z M4 20a8 8 0 0 1 16 0",
  };
  const TAG: Record<string, string> = { "Your voice": "Local", "Speech model": "One time", "Update check": "Every 6 hours", Account: "Email only" };
</script>

<section id="privacy" aria-labelledby="privacy-title">
  <div class="wrap">
    <div class="priv-panel">
      <div>
        <span class="eyebrow" data-reveal>Privacy</span>
        <h2 id="privacy-title"><Words text="Everything that leaves your Mac, listed." /></h2>
        <p class="lead" data-reveal>There are four things, and none of them is what you say. The account holds your email and devices. It never holds a recording or a word you dictate.</p>
        <p class="lead" style="margin-top: 14px" data-reveal>
          <strong style="color: var(--ink)">Hams</strong> <span lang="ar">(همس)</span> is Arabic for a whisper. Whisper, the open speech model, runs inside the app on your Mac’s own chip, and once you’re signed in it works on a plane. Rather not download the model? Choose Hams cloud, and your recordings are written on our server instead.
        </p>
        <div class="cta-row" data-reveal><a class="btn ghost" href={PRIVACY}>Read the privacy page</a></div>
      </div>
      <div class="ledger">
        <div class="ledger-head"><span>What</span><span>Where it goes</span></div>
        {#each LEDGER as row (row.what)}
          <div class="lr" data-reveal>
            <svg class={row.local ? "ic-local" : "ic-net"} viewBox="0 0 24 24" aria-hidden="true"><path d={ICON[row.what]} /></svg>
            <div><div class="what">{row.what}</div><div class="where">{row.where}</div></div>
            <span class="state" class:local={row.local} class:net={!row.local}>{TAG[row.what]}</span>
          </div>
        {/each}
        <div class="lr polish" class:on={polish} data-reveal>
          <svg class="ic-net" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8z M18 16l.8 2.2L21 19l-2.2.8L18 22l-.8-2.2L15 19l2.2-.8z" /></svg>
          <div>
            <div class="what" id="ledger-polish">AI polish</div>
            <div class="where">{#if polish}The written text only, to the provider you chose, with your key from the keychain.{:else}Off, so nothing is sent.{/if}</div>
          </div>
          <button type="button" class="toggle" role="switch" aria-checked={polish} aria-labelledby="ledger-polish" onclick={() => (polish = !polish)}><span class="knob"></span></button>
        </div>
        <p class="ledger-foot">Or run the polish on your Mac too, with Ollama. The code is open on GitHub.</p>
      </div>
    </div>
  </div>
</section>
