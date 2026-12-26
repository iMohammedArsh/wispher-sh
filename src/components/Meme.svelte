<script lang="ts">
  // A meme in our own ink: a comic panel with a shouted caption and the Hams character.
  import Buddy, { type Pose } from "./Buddy.svelte";

  let {
    top,
    pose,
    bottom = "",
    size = 92,
    delay = 0,
    row = false,
  }: {
    top: string;
    pose: Pose;
    bottom?: string;
    size?: number;
    delay?: number;
    /** Character beside the words, for a grid of many. */
    row?: boolean;
  } = $props();
</script>

<figure class="meme" class:row style:animation-delay="{delay}ms">
  <p class="caption">{top}</p>
  <Buddy {pose} {size} />
  {#if bottom}<figcaption>{bottom}</figcaption>{/if}
</figure>

<style>
  .meme {
    margin: 0; display: flex; flex-direction: column; align-items: center; gap: 6px; padding: 12px 12px 10px; text-align: center;
    border: 2px solid var(--text); border-radius: 12px; background: var(--raised); box-shadow: 4px 4px 0 var(--active);
    animation: pop 340ms both cubic-bezier(0.2, 1.4, 0.4, 1);
  }
  .meme:nth-child(odd) { rotate: -0.8deg; }
  .meme:nth-child(even) { rotate: 0.8deg; }
  .caption { font-family: Impact, "Arial Narrow Bold", "Arial Black", sans-serif; font-size: 17px; line-height: 1.2; letter-spacing: 0.03em; text-transform: uppercase; text-wrap: balance; }
  .row { display: grid; grid-template-columns: auto minmax(0, 1fr); align-content: start; align-items: center; column-gap: 10px; padding: 10px; }
  .row .caption { grid-column: 1 / -1; font-size: 15px; }
  .row figcaption { text-align: left; text-wrap: pretty; font-size: 12px; }
  figcaption { font-size: 13px; color: var(--muted); line-height: 1.45; text-wrap: balance; }
  @keyframes pop { from { opacity: 0; transform: scale(0.85); } }
</style>
