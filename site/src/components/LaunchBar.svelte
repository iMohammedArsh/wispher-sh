<script lang="ts">
  // A slim bar above the nav for the Product Hunt launch. It is decided in the browser, from the clock:
  // a countdown on the eve, the time left while the day runs, and nothing afterwards.
  // The prerendered page has no bar in it.
  import { PRODUCT_HUNT_PAGE } from "../lib/content";
  import { launchState, type Launch } from "../lib/launch";

  let launch = $state<Launch>({ phase: "none" });

  $effect(() => {
    try {
      if (sessionStorage.getItem("hams-launch-bar") === "closed") return;
    } catch {
      // Storage can be blocked. The bar then shows on every visit, which is fine.
    }
    const update = () => (launch = launchState(Date.now()));
    update();
    const timer = setInterval(update, 30_000);
    return () => clearInterval(timer);
  });

  function close() {
    launch = { phase: "none" };
    try {
      sessionStorage.setItem("hams-launch-bar", "closed");
    } catch {
      // Nothing to remember it with: it comes back on the next visit.
    }
  }
</script>

{#if launch.phase !== "none"}
  <div class="lbar" role="region" aria-label="Product Hunt launch">
    <div class="container lbar-row">
      {#if launch.phase === "live"}
        <p><b>Hams is live on Product Hunt today.</b> {#if launch.left}<span class="lbar-left num">{launch.left} left.</span>{/if} <span class="lbar-more">An upvote or a comment helps a small free project a lot.</span></p>
        <a class="lbar-go" href={PRODUCT_HUNT_PAGE} target="_blank" rel="noopener noreferrer">Support us<span class="lbar-more"> on Product Hunt</span></a>
      {:else}
        <p><b>Hams launches on Product Hunt {#if launch.left}in <span class="num">{launch.left}</span>{:else}on 16 December{/if}.</b> <span class="lbar-more">Follow it there to get the first word.</span></p>
        <a class="lbar-go" href={PRODUCT_HUNT_PAGE} target="_blank" rel="noopener noreferrer">See the page</a>
      {/if}
      <button class="lbar-x" type="button" aria-label="Close this message" onclick={close}>
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8" /></svg>
      </button>
    </div>
  </div>
{/if}
