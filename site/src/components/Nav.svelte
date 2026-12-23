<script lang="ts">
  let menu: HTMLDetailsElement;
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
  <div class="nav-row">
    <a class="brand" href="#top" aria-label="Hams, back to the top"><img src="img/icon.png" width="28" height="28" alt="" /><svg class="xmas-bit hat" viewBox="0 0 32 26" aria-hidden="true">
        <path d="M4 20C6 9 14 2 22 3c5 1 7 6 6 12l-4-6c-3 3-4 7-3 11z" fill="#e5383b" />
        <rect x="1" y="18" width="23" height="7" rx="3.5" fill="#fff" />
        <circle cx="28" cy="16" r="3.8" fill="#fff" />
      </svg>Hams</a>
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
</header>
