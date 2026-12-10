<script lang="ts">
  // The phone app, drawn in HTML like the Mac window: a chat, the words just dictated, and the
  // Hams keyboard (a strip, a big mic, a small key row). The words come from content.ts.
  import { ANDROID_POINTS, PLAY_LIVE, PLAY_TEXT, PLAY_URL } from "../lib/content";
  import Words from "./Words.svelte";
</script>

<section id="android" aria-labelledby="android-title">
  <div class="wrap">
    <div class="and-grid">
      <div class="and-copy">
        <span class="eyebrow" data-reveal>Hams for Android</span>
        <h2 id="android-title"><Words text="Talk to your phone, too." /></h2>
        <p class="lead" data-reveal>
          On Android, Hams is a keyboard. Switch to it in any app, hold the mic and speak, and clean text is written where your cursor is. Free, and the same account as the Mac.
        </p>
        <ul class="and-points">
          {#each ANDROID_POINTS as point (point.title)}
            <li data-reveal><b>{point.title}</b> {point.text}</li>
          {/each}
        </ul>
        <div class="cta-row" data-reveal>
          {#if PLAY_LIVE}
            <a class="btn primary" href={PLAY_URL}>{PLAY_TEXT}</a>
          {:else}
            <span class="btn ghost soon" role="status">{PLAY_TEXT}</span>
          {/if}
        </div>
        {#if !PLAY_LIVE}
          <p class="fine" data-reveal>It’s being tested on Google Play now. This page links to it the day it’s public.</p>
        {/if}
      </div>

      <div class="phone-stage" data-reveal role="img" aria-label="The Hams keyboard on an Android phone: a message just dictated, the live words, and a big microphone button">
        <div class="phone" aria-hidden="true">
          <div class="p-top"><i></i><b>Sam</b><span>online</span></div>
          <div class="p-chat">
            <p class="in">Are you still coming tonight?</p>
            <p class="out">Running ten minutes late, save me a seat<span class="caret"></span></p>
          </div>
          <div class="p-kb">
            <div class="p-strip">
              <span class="chip">Auto</span>
              <span class="chip">Undo</span>
              <span class="chip">Rewrite</span>
            </div>
            <div class="p-mic"><span class="mic"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="3" width="6" height="11" rx="3" /><path d="M5 11a7 7 0 0 0 14 0" /><path d="M12 18v3" /></svg></span><small>Hold to talk</small></div>
            <div class="p-keys"><span>⌨</span><span>,</span><span class="sp">English</span><span>.</span><span>⌫</span><span class="en">↵</span></div>
          </div>
        </div>
      </div>
    </div>
  </div>
</section>
