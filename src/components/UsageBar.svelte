<script lang="ts">
  // One window of Hams cloud use. The fill and the count run up when it first shows, new
  // words appear as a "+N" that rises from the end of the bar with a sheen across it, past 80%
  // the fill warns, and a full bar breathes. Nothing moves under reduced motion.
  import { Tween } from "svelte/motion";
  import { cubicOut } from "svelte/easing";
  import { amount, count, isFull, isHot, percent, resets, started, type Meter } from "../lib/usage";

  let { title, meter, now }: { title: string; meter: Meter; now: number } = $props();

  const still = typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
  const fill = new Tween(0, { duration: still ? 0 : 900, easing: cubicOut });
  const shown = new Tween(0, { duration: still ? 0 : 900, easing: cubicOut });

  let last = -1;
  let gain = $state(0);
  let burst = $state(0);

  $effect(() => {
    fill.set(percent(meter) / 100);
    shown.set(meter.used);
    if (last >= 0 && meter.used > last) {
      gain = meter.used - last;
      burst++;
    }
    last = meter.used;
  });
</script>

<div class="bar" role="group" aria-label="{title}: {amount(meter)}. {resets(meter, now)}">
  <div class="head">
    <strong>{title}</strong>
    <span class="small muted">{count(shown.current)} of {count(meter.limit)} words</span>
  </div>
  <div class="track">
    <div class="fill" class:hot={isHot(meter)} class:full={isFull(meter)} style:width="{Math.min(1, fill.current) * 100}%">
      {#key burst}
        {#if burst > 0 && !still}<span class="sheen"></span>{/if}
      {/key}
    </div>
    {#key burst}
      {#if burst > 0 && !still}
        <span class="gain small" style:left="calc({Math.min(1, fill.current) * 100}% - 26px)">+{count(gain)}</span>
      {/if}
    {/key}
  </div>
  <p class="small" class:muted={!isFull(meter)} class:warn={isFull(meter)}>
    {#if !started(meter)}<span class="dot"></span>{/if}{resets(meter, now)}
  </p>
</div>

<style>
  .bar { display: grid; gap: 6px; }
  .head { display: flex; justify-content: space-between; align-items: baseline; gap: 12px; }
  .track {
    position: relative;
    height: 10px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--raised);
  }
  .fill {
    position: relative;
    height: 100%;
    border-radius: 999px;
    background: var(--data);
    overflow: hidden;
  }
  .fill.hot { background: var(--live); }
  .fill.full { animation: breathe 2.2s ease-in-out infinite; }
  .sheen {
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, transparent, rgba(255, 255, 255, 0.5), transparent);
    transform: translateX(-100%);
    animation: sheen 1.1s ease-out forwards;
  }
  .gain {
    position: absolute;
    top: -18px;
    color: var(--data);
    font-weight: 600;
    pointer-events: none;
    animation: rise 1.6s ease-out forwards;
  }
  .warn { color: var(--live); }
  .dot {
    display: inline-block;
    width: 6px;
    height: 6px;
    margin-right: 6px;
    border-radius: 50%;
    background: var(--data);
    vertical-align: middle;
    animation: breathe 1.6s ease-in-out infinite;
  }
  p { margin: 0; }
  @keyframes sheen { to { transform: translateX(100%); } }
  @keyframes rise {
    from { opacity: 1; transform: translateY(0); }
    to { opacity: 0; transform: translateY(-14px); }
  }
  @keyframes breathe { 50% { opacity: 0.55; } }
  @media (prefers-reduced-motion: reduce) {
    .fill.full, .dot { animation: none; }
  }
</style>
