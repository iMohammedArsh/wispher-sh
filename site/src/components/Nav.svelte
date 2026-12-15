<script lang="ts">
  import { DMG } from "../lib/content";

  let scrolled = $state(false);
  let bar: HTMLElement;

  // A shadow once the page has moved, and a coral line that fills as you read down it.
  $effect(() => {
    let queued = false;
    const update = () => {
      queued = false;
      scrolled = scrollY > 8;
      const max = document.documentElement.scrollHeight - innerHeight;
      bar.style.transform = `scaleX(${max > 0 ? Math.min(1, scrollY / max) : 0})`;
    };
    const onScroll = () => {
      if (queued) return;
      queued = true;
      requestAnimationFrame(update);
    };
    update();
    addEventListener("scroll", onScroll, { passive: true });
    addEventListener("resize", onScroll);
    return () => {
      removeEventListener("scroll", onScroll);
      removeEventListener("resize", onScroll);
    };
  });
</script>

<a class="skip" href="#main">Skip to the content</a>
<header class="nav" id="top" class:scrolled>
  <div class="wrap">
    <a class="brand" href="#top" aria-label="Hams, back to the top"><img src="img/icon.png" width="30" height="30" alt="" />Hams</a>
    <nav aria-label="Sections">
      <a href="#speed">Speed</a>
      <a href="#try">Try it</a>
      <a href="#how">How it works</a>
      <a href="#android">Android</a>
      <a href="#privacy">Privacy</a>
      <a href="#faq">Questions</a>
    </nav>
    <a class="btn primary sm" href={DMG}>Download</a>
  </div>
  <i class="prog" aria-hidden="true" bind:this={bar}></i>
</header>
