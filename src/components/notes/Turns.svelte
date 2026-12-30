<script lang="ts">
  // A transcript as turns: who, then what they said. Without speakers, paragraphs.
  import { turnsOf, voiceColour } from "../../lib/meeting";

  let { transcript, speakers, only = null }: { transcript: string; speakers: string[]; only?: string | null } = $props();
  const turns = $derived(turnsOf(transcript, speakers).filter((t) => only === null || t.speaker === only));
</script>

<div class="turns" class:labelled={speakers.length > 0}>
  {#each turns as turn}
    {#if turn.speaker}
      <div class="turn">
        <span class="who" style:--voice="var(--voice-{voiceColour(turn.speaker, speakers)})"><span class="dot"></span>{turn.speaker}</span>
        <p>{turn.text}</p>
      </div>
    {:else}
      <p class="plain">{turn.text}</p>
    {/if}
  {/each}
</div>

<style>
  .turns { display: flex; flex-direction: column; gap: 12px; line-height: 1.6; user-select: text; max-width: 68ch; }
  .labelled { max-width: 80ch; gap: 14px; }
  .turn { display: grid; grid-template-columns: 110px minmax(0, 1fr); gap: 14px; align-items: baseline; }
  .who { display: flex; align-items: baseline; gap: 7px; font-size: 13px; font-weight: 500; overflow-wrap: anywhere; }
  .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--voice); flex: none; }
  .labelled .plain { padding-left: 124px; color: var(--muted); }
  @media (max-width: 620px) {
    .turn { grid-template-columns: 1fr; gap: 2px; }
    .labelled .plain { padding-left: 0; }
  }
</style>
