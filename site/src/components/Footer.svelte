<script lang="ts">
  import { PLAY_LIVE, PLAY_URL, PRIVACY, REPO, SITE } from "../lib/content";
</script>

<footer class="foot">
  <div class="wrap">
    <span class="name">Hams</span>
    <a href={PLAY_LIVE ? PLAY_URL : "#android"}>{PLAY_LIVE ? "Android on Google Play" : "Android"}</a>
    <a href={PRIVACY}>Privacy</a>
    <a href="{SITE}/install-guide/">Install guide</a>
    <a href="{REPO}/releases">All releases</a>
    <a href="{REPO}/issues/new">Report a problem</a>
    <a href={REPO}>Code on GitHub</a>
    <span>Speech by whisper.cpp · Built with Tauri · © 2026 <a href="https://wusla.co">Wusla</a></span>
  </div>
</footer>
