<script lang="ts">
  // The "Featured on Product Hunt" badge. It only appears once Product Hunt actually serves it:
  // before the launch day (or if their image host is down) the page shows nothing, never a broken image.
  // The probe runs in the browser only; the prerendered page has no badge in it.
  import { PRODUCT_HUNT, PRODUCT_HUNT_BADGE, PRODUCT_HUNT_FROM } from "../lib/content";

  let ready = $state(false);

  $effect(() => {
    // Before our day starts there is nothing to link to.
    if (Date.now() < PRODUCT_HUNT_FROM) return;
    const probe = new Image();
    probe.onload = () => (ready = true);
    probe.src = PRODUCT_HUNT_BADGE("dark");
    return () => {
      probe.onload = null;
    };
  });
</script>

{#if ready}
  <a class="ph" href={PRODUCT_HUNT} target="_blank" rel="noopener noreferrer">
    <!-- Dark badge on the light page, light badge on the dark page. -->
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset={PRODUCT_HUNT_BADGE("light")} />
      <img alt="Hams by Wusla - Free voice typing for Mac | Product Hunt" width="250" height="54" src={PRODUCT_HUNT_BADGE("dark")} />
    </picture>
  </a>
{/if}
