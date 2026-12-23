<script lang="ts">
  // The close: the name, large, then the links.
  import { PLAY_LIVE, PLAY_URL, PRIVACY, PRIVACY_ANDROID, REPO, SITE } from "../lib/content";
  import { stagger } from "../lib/motion";
</script>

<footer class="foot">
  <div class="container">
    <div class="xmas-bit grove" aria-hidden="true">
      <svg viewBox="0 0 60 84" aria-hidden="true">
        <rect class="trunk" x="26" y="70" width="8" height="14" rx="2" />
        <path class="leaf" d="M30 8 12 34h9L6 54h13L2 74h56L41 54h13L39 34h9z" />
        <path class="cap" d="M30 8 21 21c4 3 6-2 9 1s5 2 9-1z" />
        <path class="star" d="m30 0 2.400 5 5.600.7-4 3.900 1 5.400-5-2.700-5 2.700 1-5.400-4-3.900 5.600-.7z" />
        <circle class="ball" cx="24" cy="40" r="3" /><circle class="ball" cx="38" cy="50" r="3" /><circle class="ball" cx="19" cy="63" r="3" /><circle class="ball" cx="36" cy="67" r="3" />
      </svg>
      <svg viewBox="0 0 60 84" aria-hidden="true">
        <rect class="trunk" x="26" y="70" width="8" height="14" rx="2" />
        <path class="leaf" d="M30 8 12 34h9L6 54h13L2 74h56L41 54h13L39 34h9z" />
        <path class="cap" d="M30 8 21 21c4 3 6-2 9 1s5 2 9-1z" />
        <path class="star" d="m30 0 2.400 5 5.600.7-4 3.900 1 5.400-5-2.700-5 2.700 1-5.400-4-3.900 5.600-.7z" />
        <circle class="ball" cx="24" cy="40" r="3" /><circle class="ball" cx="38" cy="50" r="3" /><circle class="ball" cx="19" cy="63" r="3" /><circle class="ball" cx="36" cy="67" r="3" />
      </svg>
      <svg viewBox="0 0 60 84" aria-hidden="true">
        <rect class="trunk" x="26" y="70" width="8" height="14" rx="2" />
        <path class="leaf" d="M30 8 12 34h9L6 54h13L2 74h56L41 54h13L39 34h9z" />
        <path class="cap" d="M30 8 21 21c4 3 6-2 9 1s5 2 9-1z" />
        <path class="star" d="m30 0 2.400 5 5.600.7-4 3.900 1 5.400-5-2.700-5 2.700 1-5.400-4-3.900 5.600-.7z" />
        <circle class="ball" cx="24" cy="40" r="3" /><circle class="ball" cx="38" cy="50" r="3" /><circle class="ball" cx="19" cy="63" r="3" /><circle class="ball" cx="36" cy="67" r="3" />
      </svg>
      <svg viewBox="0 0 60 84" aria-hidden="true">
        <rect class="trunk" x="26" y="70" width="8" height="14" rx="2" />
        <path class="leaf" d="M30 8 12 34h9L6 54h13L2 74h56L41 54h13L39 34h9z" />
        <path class="cap" d="M30 8 21 21c4 3 6-2 9 1s5 2 9-1z" />
        <path class="star" d="m30 0 2.400 5 5.600.7-4 3.900 1 5.400-5-2.700-5 2.700 1-5.400-4-3.900 5.600-.7z" />
        <circle class="ball" cx="24" cy="40" r="3" /><circle class="ball" cx="38" cy="50" r="3" /><circle class="ball" cx="19" cy="63" r="3" /><circle class="ball" cx="36" cy="67" r="3" />
      </svg>
    </div>
    <div class="mast" aria-hidden="true" use:stagger={{ gap: 60, margin: "0px" }}>
      {#each ["H", "a", "m", "s"] as letter (letter)}<span data-part>{letter}</span>{/each}
      <span data-part lang="ar">همس</span>
    </div>
    <nav aria-label="More">
      <a href="{SITE}/install-guide/" data-install>Get it for Mac</a>
      <a href={PLAY_LIVE ? PLAY_URL : "#android"}>Android on Google Play</a>
      <a href="{SITE}/install-guide/">Install guide</a>
      <a href={PRIVACY}>Mac privacy</a>
      <a href={PRIVACY_ANDROID}>Android privacy</a>
      <a href="{REPO}/releases">All releases</a>
      <a href="{REPO}/issues/new">Report a problem</a>
      <a href={REPO}>Code on GitHub</a>
    </nav>
    <p class="legal"><span>Speech by whisper.cpp. Built with Tauri.</span> <span>© 2026 <a href="https://wusla.co">Wusla</a></span></p>
  </div>
</footer>
