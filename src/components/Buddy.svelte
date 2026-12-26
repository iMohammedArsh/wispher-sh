<script lang="ts" module>
  export type Pose = "hello" | "you" | "share" | "key" | "listen" | "talk" | "party" | "sweat" | "cool";
</script>

<script lang="ts">
  // The character who walks people through setup and new versions: a speech bubble
  // with the Hams voice bars for a mouth, drawn in ink like a comic panel.
  let { pose = "hello", size = 180 }: { pose?: Pose; size?: number } = $props();

  const bars = [
    { x: 76, h: 26 },
    { x: 88, h: 12 },
    { x: 100, h: 18 },
    { x: 112, h: 12 },
    { x: 124, h: 26 },
  ];
</script>

<svg class="buddy {pose}" viewBox="0 0 200 190" width={size} height={(size * 190) / 200} aria-hidden="true">
  <ellipse class="shadow" cx="100" cy="178" rx="54" ry="7" />
  <g class="float">
    <!-- legs -->
    <path class="ink" d="M82 146v20q0 5-10 5M118 146v20q0 5 10 5" />
    <!-- body: a speech bubble -->
    <path class="body" d="M100 28c40 0 66 24 66 60s-26 62-66 62c-9 0-18-1-26-4l-28 12 10-28c-14-11-22-26-22-42 0-36 26-60 66-60z" />
    <path class="shine" d="M58 62q9-16 27-20" />
    <!-- eyes -->
    <g class="eyes">
      <ellipse cx="82" cy="76" rx="5.5" ry="7.5" />
      <ellipse cx="118" cy="76" rx="5.5" ry="7.5" />
    </g>
    <circle class="blush" cx="68" cy="92" r="6" />
    <circle class="blush" cx="132" cy="92" r="6" />
    <!-- mouth -->
    <g class="mouth">
      {#each bars as bar, i (bar.x)}
        <rect x={bar.x - 3.5} y={112 - bar.h / 2} width="7" height={bar.h} rx="3.5" style="animation-delay: {i * 130}ms" />
      {/each}
    </g>

    <!-- arms and what they hold -->
    {#if pose === "sweat"}
      <path class="ink" d="M36 104q-14 14-6 30M165 104q14 14 6 30" />
      <path class="ink" d="M70 62l20 6M130 62l-20 6" />
      <path class="prop drop" d="M168 44q10 14 0 18t-9-4q0-5 9-14zM30 58q7 10 0 13t-6-3q0-4 6-10z" />
    {:else if pose === "cool"}
      <path class="ink" d="M36 104q-16 8-14 24M165 102q18 0 16-22" />
      <path class="shades" d="M64 68h32v10q-4 10-16 10t-16-10zM104 68h32v10q-4 10-16 10t-16-10z" />
      <path class="ink" d="M96 72h8M64 70l-18 4M136 70l18 4M181 80v-12" />
    {:else if pose === "hello"}
      <path class="ink" d="M36 104q-16 8-14 24" />
      <path class="ink wave" d="M165 92q20-6 20-30" />
      <path class="ink spark" d="M178 40l6-10M190 52l9-5M166 34l1-11" />
    {:else if pose === "you"}
      <path class="ink" d="M36 104q-16 8-14 24M165 100q16 2 18-12" />
      <path class="prop" d="M176 90l14-44 10 4-14 44-11 8z" />
    {:else if pose === "share"}
      <path class="ink" d="M36 104q-16 8-14 24M165 100q14 2 16-14" />
      <path class="prop accent pop" d="M178 76c-10-7-15-13-15-19 0-10 12-11 15-3 3-8 15-7 15 3 0 6-5 12-15 19z" />
    {:else if pose === "key"}
      <path class="ink" d="M36 104q-16 8-14 24M165 102q14 4 18-8" />
      <g class="swing">
        <circle class="prop" cx="182" cy="60" r="11" />
        <path class="ink" d="M182 71v30M182 90h9M182 99h7" />
      </g>
    {:else if pose === "listen"}
      <path class="ink" d="M36 104q-16 8-14 24M165 104q16 8 14 24" />
      <path class="ink thick" d="M38 80C34 36 66 16 100 16s66 20 62 64" />
      <rect class="prop" x="26" y="72" width="18" height="34" rx="9" />
      <rect class="prop" x="156" y="72" width="18" height="34" rx="9" />
      <path class="ink spark" d="M14 40q-7 9-4 20M188 34q9 11 5 24" />
    {:else if pose === "talk"}
      <path class="ink" d="M36 104q-18 0-20-18M165 104q16 8 14 24" />
      <rect class="prop" x="6" y="52" width="20" height="32" rx="10" />
      <path class="ink" d="M16 84v12" />
      <path class="ink spark" d="M176 72q9 14 0 30M188 62q15 24 0 50" />
    {:else}
      <path class="ink" d="M38 96q-22-6-22-30M162 96q22-6 22-30" />
      <g class="confetti">
        <path class="ink accent" d="M24 34l8 8M172 30l-8 10M100 6v10" />
        <circle class="prop accent" cx="48" cy="18" r="4" />
        <circle class="prop" cx="152" cy="14" r="4" />
        <circle class="prop accent" cx="188" cy="44" r="4" />
        <circle class="prop" cx="10" cy="56" r="4" />
      </g>
    {/if}
  </g>
</svg>

<style>
  .buddy { flex: none; overflow: visible; }
  .ink, .body, .prop, .shine { stroke: var(--text); stroke-width: 3.5; stroke-linecap: round; stroke-linejoin: round; }
  .ink, .shine { fill: none; }
  .thick { stroke-width: 6; }
  .body { fill: var(--surface); }
  .prop { fill: var(--surface); }
  .accent { fill: var(--data-2); }
  .shades { fill: var(--text); stroke: var(--text); stroke-width: 3; stroke-linejoin: round; }
  .drop { animation: drip 1.3s ease-in infinite; }
  @keyframes drip { from { transform: translateY(-4px); } 70% { opacity: 1; } to { transform: translateY(12px); opacity: 0; } }
  .ink.accent { stroke: var(--data); fill: none; }
  .shine { stroke: var(--control); stroke-width: 5; }
  .shadow { fill: var(--active); }
  .eyes ellipse { fill: var(--text); transform-box: fill-box; transform-origin: center; animation: blink 4.2s infinite; }
  .blush { fill: var(--data-2); opacity: 0.55; }
  .mouth rect { fill: var(--data); transform-box: fill-box; transform-origin: center; animation: speak 1.1s ease-in-out infinite; }
  .float { animation: float 3.6s ease-in-out infinite; }
  .wave { transform-box: view-box; transform-origin: 165px 92px; animation: wave 1.4s ease-in-out infinite; }
  .swing { transform-box: view-box; transform-origin: 182px 52px; animation: swing 2.2s ease-in-out infinite; }
  .spark, .confetti { animation: twinkle 1.6s ease-in-out infinite; }
  .pop { transform-box: fill-box; transform-origin: center; animation: pop 1.8s ease-in-out infinite; }
  @keyframes blink { 0%, 92%, 100% { transform: scaleY(1); } 95% { transform: scaleY(0.1); } }
  @keyframes speak { 0%, 100% { transform: scaleY(0.55); } 50% { transform: scaleY(1.1); } }
  @keyframes float { 50% { transform: translateY(-6px); } }
  @keyframes wave { 50% { transform: rotate(-16deg); } }
  @keyframes swing { 0%, 100% { transform: rotate(-8deg); } 50% { transform: rotate(8deg); } }
  @keyframes twinkle { 50% { opacity: 0.35; } }
  @keyframes pop { 50% { transform: scale(1.14); } }
</style>
