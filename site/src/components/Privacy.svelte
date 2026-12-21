<script lang="ts">
  // Everything Hams sends over the network, as a list you can check. The two switches show what
  // changes when you turn on the two things that are off to begin with.
  import { LEDGER, PRIVACY, PRIVACY_ANDROID } from "../lib/content";

  let cloud = $state(false);
  let polish = $state(false);
</script>

<section id="privacy" class="sec" aria-labelledby="privacy-title">
  <div class="container priv">
    <div class="priv-copy">
      <h2 id="privacy-title">What leaves your device.</h2>
      {#key cloud}
        <p class="big">
          {#if cloud}<span class="grad">Your audio</span> goes to Hams cloud, is written there and not saved.{:else}<span class="grad">0 bytes</span> of your voice leave your device.{/if}
        </p>
      {/key}
      <p class="lead">Speech is written on your Mac or phone. Nothing you say or type is part of your account. Flip a switch to see what changes.</p>
      <p><b>Hams</b> <span lang="ar">(همس)</span> is Arabic for a whisper. Once you’re signed in it works on a plane.</p>
      <div class="actions">
        <a class="btn btn-quiet" href={PRIVACY}>Mac privacy</a>
        <a class="btn btn-quiet" href={PRIVACY_ANDROID}>Android privacy</a>
      </div>
    </div>

    <ul class="ledger">
      <li class="choice" class:on={cloud}>
        <div>
          <b id="ledger-cloud">Hams cloud speech</b>
          <p>{cloud ? "Each recording is sent to our speech service, written there and not saved." : "Off, so your recordings stay on your Mac or phone."}</p>
        </div>
        <button type="button" class="toggle" role="switch" aria-checked={cloud} aria-labelledby="ledger-cloud" onclick={() => (cloud = !cloud)}><span></span></button>
      </li>
      <li class="choice" class:on={polish}>
        <div>
          <b id="ledger-polish">AI polish</b>
          <p>{polish ? "The written text, never the audio, goes to the AI you chose." : "Off, so no text is sent."}</p>
        </div>
        <button type="button" class="toggle" role="switch" aria-checked={polish} aria-labelledby="ledger-polish" onclick={() => (polish = !polish)}><span></span></button>
      </li>
      {#each LEDGER as row (row.what)}
        <li>
          <div>
            <b>{row.what}</b>
            <p>{row.where}</p>
          </div>
          <span class="tag">{row.tag}</span>
        </li>
      {/each}
    </ul>
  </div>
</section>
