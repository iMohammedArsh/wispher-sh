<script lang="ts">
  // A small burst of emerald when your own dictation lands. `n` goes up once for each.
  let { n }: { n: number } = $props();
</script>

{#key n}
  {#if n}
    <span class="burst" aria-hidden="true">
      {#each { length: 18 } as _, i (i)}<i style:--a="{i * 20}deg" style:--d="{70 + (i % 3) * 34}px" style:--c={i % 3}></i>{/each}
    </span>
  {/if}
{/key}
