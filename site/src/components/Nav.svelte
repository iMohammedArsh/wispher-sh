<script lang="ts">
  let bar: HTMLElement;
  let menu: HTMLDetailsElement;

  // A line along the bottom of the bar that fills as you read down the page.
  $effect(() => {
    let queued = false;
    const update = () => {
      queued = false;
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

{#snippet links()}
  <a href="#how">How it works</a>
  <a href="#mac">Mac</a>
  <a href="#android">Android</a>
  <a href="#try">Try it</a>
  <a href="#privacy">Privacy</a>
  <a href="#faq">Questions</a>
{/snippet}

<a class="skip" href="#main">Skip to the content</a>
<header class="nav" id="top">
  <div class="container nav-row">
    <a class="brand" href="#top" aria-label="Hams, back to the top"><img src="img/icon.png" width="32" height="32" alt="" />Hams</a>
    <nav class="nav-links" aria-label="Sections">
      {@render links()}
    </nav>
    <details class="menu" bind:this={menu}>
      <summary>Menu</summary>
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <nav aria-label="Sections" onclick={() => (menu.open = false)}>
        {@render links()}
      </nav>
    </details>
    <a class="btn nav-get" href="#get">Get Hams</a>
  </div>
  <i class="prog" aria-hidden="true" bind:this={bar}></i>
</header>
