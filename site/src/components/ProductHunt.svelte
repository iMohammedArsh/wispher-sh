<script lang="ts">
  // The "Featured on Product Hunt" badge. It only appears once Product Hunt actually serves it:
  // before the launch day (or if their image host is down) the page shows nothing, never a broken image.
  // The probe runs in the browser only; the prerendered page has no badge in it.
  import { PRODUCT_HUNT, PRODUCT_HUNT_BADGE, PRODUCT_HUNT_FROM } from "../lib/content";

  let { onDark = false }: { onDark?: boolean } = $props();
  let ready = $state(false);

  // Product Hunt's "light" badge is the one for dark backgrounds, and the other way round.
  const src = $derived(PRODUCT_HUNT_BADGE(onDark ? "light" : "dark"));

  $effect(() => {
    // Before our day starts there is nothing to link to.
    if (Date.now() < PRODUCT_HUNT_FROM) return;
    const probe = new Image();
    probe.onload = () => (ready = true);
    probe.src = src;
    return () => {
      probe.onload = null;
    };
  });
</script>

{#if ready}
  <a class="ph" href={PRODUCT_HUNT} target="_blank" rel="noopener noreferrer">
    <img alt="Hams by Wusla - Free voice typing for Mac | Product Hunt" width="250" height="54" {src} />
  </a>
{/if}
