<script lang="ts">
  // A slim bar above the nav for the Product Hunt launch. It is decided in the browser, from the clock,
  // so the same build says "launching on 16 December" before the day, "live today" during it, and
  // nothing afterwards. The prerendered page has no bar in it, and the bar opens in with a short slide.
  import { LAUNCH_BANNER_HOURS, PRODUCT_HUNT_FROM, PRODUCT_HUNT_PAGE } from "../lib/content";

  let phase = $state<"none" | "soon" | "live">("none");
  let open = $state(false);

  $effect(() => {
    let closed = false;
    try {
      closed = sessionStorage.getItem("hams-launch-bar") === "closed";
    } catch {
      // Storage can be blocked. The bar then shows on every visit, which is fine.
    }
    const now = Date.now();
    if (closed || now > PRODUCT_HUNT_FROM + LAUNCH_BANNER_HOURS * 3600_000) return;
    phase = now < PRODUCT_HUNT_FROM ? "soon" : "live";
    const frame = requestAnimationFrame(() => (open = true));
    return () => cancelAnimationFrame(frame);
  });

  function close() {
    open = false;
    try {
      sessionStorage.setItem("hams-launch-bar", "closed");
    } catch {
      // Nothing to remember it with: it comes back on the next visit.
    }
  }
</script>

{#if phase !== "none"}
  <div class="lbar" class:open role="region" aria-label="Product Hunt launch">
    <div class="lbar-in">
      <div class="lbar-row">
        <span class="lbar-dot" aria-hidden="true"></span>
        {#if phase === "live"}
          <p><b>Hams is live on Product Hunt today.</b> <span class="lbar-more">An upvote or a comment from you helps a small free project a lot.</span></p>
          <a class="lbar-go" href={PRODUCT_HUNT_PAGE} target="_blank" rel="noopener noreferrer">Support us<span class="lbar-more"> on Product Hunt</span> <span aria-hidden="true">→</span></a>
        {:else}
          <p><b>Hams launches on Product Hunt on 16 December.</b> <span class="lbar-more">Follow it there to get the first word.</span></p>
          <a class="lbar-go" href={PRODUCT_HUNT_PAGE} target="_blank" rel="noopener noreferrer">See the page <span aria-hidden="true">→</span></a>
        {/if}
        <button class="lbar-x" type="button" aria-label="Close this message" onclick={close}>
          <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8" /></svg>
        </button>
      </div>
    </div>
  </div>
{/if}
