<script lang="ts">
  // Who was in the meeting and how much each said. Name a voice once and all its
  // lines change; the same name on two voices joins them.
  import { shares, turnsOf, voiceColour } from "../../lib/meeting";

  let {
    transcript,
    speakers,
    selected = null,
    onpick,
    onrename,
  }: {
    transcript: string;
    speakers: string[];
    selected?: string | null;
    onpick?: (name: string | null) => void;
    onrename?: (from: string, to: string) => Promise<void> | void;
  } = $props();

  const people = $derived(shares(turnsOf(transcript, speakers), speakers));
  let naming = $state<string | null>(null);
  let name = $state("");

  async function save() {
    const from = naming;
    const to = name.trim();
    naming = null;
    if (from && to && to !== from) await onrename?.(from, to);
  }

  function focus(node: HTMLInputElement) {
    node.focus();
    node.select();
  }
</script>

<section class="people" aria-label="People in this meeting">
  <div class="bar" aria-hidden="true">
    {#each people as person (person.name)}
      <span style:flex-grow={person.percent} style:background="var(--voice-{voiceColour(person.name, speakers)})"></span>
    {/each}
  </div>
  <ul>
    {#each people as person (person.name)}
      <li class:on={selected === person.name} style:--voice="var(--voice-{voiceColour(person.name, speakers)})">
        {#if naming === person.name}
          <input
            type="text"
            aria-label="Name for {person.name}"
            maxlength="40"
            bind:value={name}
            use:focus
            onkeydown={(e) => (e.key === "Enter" ? save() : e.key === "Escape" && (naming = null))}
          />
          <button class="small primary" onclick={save}>Save</button>
          <button class="small ghost" onclick={() => (naming = null)}>Cancel</button>
        {:else}
          <button class="person" aria-pressed={onpick ? selected === person.name : undefined} disabled={!onpick} onclick={() => onpick?.(selected === person.name ? null : person.name)}>
            <span class="dot"></span><span>{person.name}</span><span class="muted num">{person.percent}%</span>
          </button>
          {#if onrename}
            <button class="small ghost" onclick={() => ((naming = person.name), (name = person.name))}>Name</button>
          {/if}
        {/if}
      </li>
    {/each}
  </ul>
</section>

<style>
  .people { display: flex; flex-direction: column; gap: 10px; }
  .bar { display: flex; gap: 2px; height: 6px; border-radius: 999px; overflow: hidden; background: var(--active); }
  .bar span { flex-basis: 0; min-width: 0; }
  ul { list-style: none; margin: 0; padding: 0; display: flex; flex-wrap: wrap; gap: 8px; }
  li { display: flex; align-items: center; gap: 2px; border: 1px solid var(--border); border-radius: var(--radius-control); background: var(--surface); padding: 2px; }
  li.on { border-color: var(--voice); }
  .person { border: none; background: transparent; height: 28px; font-weight: 500; }
  .person:disabled { color: var(--text); }
  .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--voice); }
  input { width: 150px; }
</style>
