<script lang="ts">
  // The close: the icon's five bars built large, then the links.
  import { DMG, PLAY_LIVE, PLAY_URL, PRIVACY, PRIVACY_ANDROID, REPO, SITE } from "../lib/content";
  import { stagger } from "../lib/motion";
</script>

<footer class="foot">
  <div class="container">
    <div class="mast" aria-hidden="true">
      <span class="mark" use:stagger={{ gap: 70 }}><i></i><i></i><i></i><i></i><i></i></span>
      <span>Hams</span>
      <span lang="ar">همس</span>
    </div>
    <nav aria-label="More">
      <a href={DMG}>Download for Mac</a>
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
