<script lang="ts">
  // A wide waveform that breathes, and stands up where the pointer goes.
  let root: HTMLElement;
  const bars = Array.from({ length: 48 }, (_, i) => 18 + Math.round(Math.abs(Math.sin(i * 0.55) * 34 + Math.sin(i * 1.7) * 18)));

  $effect(() => {
    const field = root.closest("section") ?? root;
    const items = Array.from(root.children) as HTMLElement[];
    const move = (e: PointerEvent) => {
      for (const bar of items) {
        const r = bar.getBoundingClientRect();
        const near = Math.max(0, 1 - Math.abs(e.clientX - r.x) / 140);
        bar.style.setProperty("--k", (near * near).toFixed(3));
      }
    };
    const rest = () => items.forEach((bar) => bar.style.setProperty("--k", "0"));
    field.addEventListener("pointermove", move as EventListener);
    field.addEventListener("pointerleave", rest);
    return () => {
      field.removeEventListener("pointermove", move as EventListener);
      field.removeEventListener("pointerleave", rest);
    };
  });
</script>

<div class="wave" aria-hidden="true" bind:this={root}>
  {#each bars as h, i (i)}<i style:--n={i} style:--h="{h}px"></i>{/each}
</div>
