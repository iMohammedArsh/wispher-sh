<script lang="ts">
  // While a note or meeting is being recorded, this is the whole page: the time,
  // who has been heard, the words as they arrive, and how to stop.
  import { api } from "../../lib/ipc";
  import { app } from "../../lib/state.svelte";
  import { duration } from "../../lib/format";
  import { liveSpeakers } from "../../lib/meeting";
  import ConfirmButton from "../ConfirmButton.svelte";
  import Icon from "../Icon.svelte";
  import People from "./People.svelte";
  import Turns from "./Turns.svelte";

  let { live, now, micLevel, callLevel, noSummary }: { live: string; now: number; micLevel: number; callLevel: number; noSummary: boolean } = $props();

  const status = $derived(app.status);
  const recording = $derived(status.phase === "recording");
  const speakers = $derived(liveSpeakers(live));

  let feed = $state<HTMLElement>();
  // Follow the newest words, unless they've scrolled up to read something.
  $effect.pre(() => {
    void live;
    if (!feed || feed.scrollHeight - feed.scrollTop - feed.clientHeight > 80) return;
    queueMicrotask(() => feed && (feed.scrollTop = feed.scrollHeight));
  });
</script>

<div class="recording" aria-live="polite">
  <header>
    <div class="state">
      {#if recording}
        <span class="live-dot"></span>
        <h1>{status.meeting ? "Meeting" : "Voice note"}</h1>
        <span class="clock num">{duration(now - status.started_at)}</span>
      {:else}
        <span class="spinner"></span>
        <h1>{status.phase === "polishing" ? "Writing the summary…" : "Finishing the transcript…"}</h1>
      {/if}
    </div>
    {#if recording}
      <div class="row">
        <ConfirmButton onconfirm={() => app.run(api.cancel, "Note discarded")} confirm="Discard the recording?">Discard</ConfirmButton>
        <button class="primary" onclick={() => app.run(() => api.noteToggle())}><Icon name="check" />Finish {status.meeting ? "meeting" : "note"}</button>
      </div>
    {/if}
  </header>

  {#if recording}
    <div class="meters" aria-hidden="true">
      <span class="small muted">Your mic</span>
      <span class="meter"><span style:width="{Math.min(100, micLevel * 100)}%"></span></span>
      {#if status.system_audio}
        <span class="small muted">Call audio</span>
        <span class="meter"><span style:width="{Math.min(100, callLevel * 100)}%"></span></span>
      {/if}
    </div>
  {/if}
  {#if status.message && recording}
    <div class="notice bad"><span class="grow">{status.message}</span><button class="small" onclick={() => api.openPermissionSettings("system_audio")}>Open {app.words.settings}</button></div>
  {/if}

  {#if speakers.length}<People transcript={live} {speakers} />{/if}

  <div class="feed" bind:this={feed}>
    {#if live}
      <Turns transcript={live} {speakers} />
    {:else}
      <p class="muted">The first words appear after about 10 seconds of talking.</p>
    {/if}
  </div>
  <p class="muted small">Saved as you go: if Hams closes, what's here is kept.{noSummary ? "" : " When you finish, only the text is sent for the summary."}</p>
</div>

<style>
  .recording { display: flex; flex-direction: column; gap: 18px; }
  header { display: flex; align-items: center; justify-content: space-between; gap: 16px; flex-wrap: wrap; }
  .state { display: flex; align-items: center; gap: 12px; }
  .clock { font-size: 28px; font-weight: 600; letter-spacing: -0.02em; margin-left: 8px; }
  .meters { display: grid; grid-template-columns: max-content 260px; justify-content: start; gap: 6px 12px; align-items: center; }
  .meter { height: 6px; border-radius: 999px; background: var(--active); overflow: hidden; }
  .meter span { display: block; height: 100%; background: var(--live); transition: width 80ms linear; }
  .feed { background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius-card); padding: 18px 20px; height: min(48vh, 520px); overflow-y: auto; }
</style>
