<script lang="ts">
  // The few choices a meeting needs, asked when one is started and nowhere else.
  import { api, errorText, on, type ModelProgress, type NoteOptions, type Project, type VoicesStatus } from "../../lib/ipc";
  import { app } from "../../lib/state.svelte";

  const NEW = "new";

  let {
    projects,
    project,
    onstart,
    onclose,
  }: {
    projects: Project[];
    /** The project being looked at, if any. */
    project: number | null;
    onstart: (options: NoteOptions) => void;
    onclose: () => void;
  } = $props();

  let into = $state("");
  let newName = $state("");
  let callAudio = $state(true);
  let callAudioAvailable = $state(false);
  let labels = $state(true);
  let voices = $state<VoicesStatus | null>(null);
  /** 0..1 while the voice models download. */
  let downloading = $state<number | null>(null);

  $effect(() => {
    api
      .noteOptions()
      .then((o) => {
        into = String(project ?? o.project_id ?? "");
        // Someone who has never started a meeting hasn't turned anything off.
        callAudio = o.meeting ? o.system_audio : true;
        labels = o.meeting ? o.voices : true;
      })
      .catch(() => {});
    api.systemAudioAvailable().then((v) => (callAudioAvailable = v)).catch(() => {});
    api.voicesStatus().then((v) => (voices = v)).catch(() => {});
    const progress = on<ModelProgress>("model-progress", (p) => {
      if (p.id === "voices") downloading = p.progress;
    });
    return () => void progress.then((off) => off());
  });

  async function download() {
    downloading = 0;
    try {
      await api.downloadVoices();
    } catch (error) {
      app.notify(errorText(error), "error");
    }
    downloading = null;
    voices = await api.voicesStatus().catch(() => voices);
  }

  async function start() {
    await app.run(async () => {
      let id: number | null = into && into !== NEW ? Number(into) : null;
      if (into === NEW && newName.trim()) id = await api.projectAdd(newName);
      onstart({ project_id: id, meeting: true, system_audio: callAudio && callAudioAvailable, voices: labels });
    });
  }
</script>

<section class="panel setup" aria-labelledby="setup-title">
  <h2 id="setup-title">New meeting</h2>

  <div class="switch-row">
    <div class="text">
      <strong>Label who speaks</strong>
      {#if voices?.installed}
        <span>Voice 1, Voice 2… worked out on this {app.words.computer}. You can name them afterwards.</span>
      {:else}
        <span>Needs a {voices?.download_mb ?? 34} MB download, once. It runs on this {app.words.computer}; no audio is saved.</span>
      {/if}
    </div>
    {#if voices?.installed}
      <input class="switch" type="checkbox" role="switch" aria-label="Label who speaks" bind:checked={labels} />
    {:else if downloading !== null}
      <progress value={downloading} max="1" aria-label="Downloading"></progress>
      <button class="small ghost" onclick={() => api.cancelModelDownload("voices")}>Cancel</button>
    {:else}
      <button class="small" onclick={download} disabled={!voices}>Download</button>
    {/if}
  </div>

  {#if callAudioAvailable}
    <div class="switch-row">
      <div class="text">
        <strong>Include call audio</strong>
        <span>Records what your {app.words.computer} plays, so the other people on a call are in the meeting.</span>
      </div>
      <input class="switch" type="checkbox" role="switch" aria-label="Include call audio" bind:checked={callAudio} />
    </div>
  {/if}

  {#if app.settings?.speech.engine === "cloud"}
    <div class="notice limit">
      <span class="grow">Speech is on Hams cloud. The free limit is about 20 minutes of talking, so a longer meeting would stop being written. Speech on this {app.words.computer} has no limit.</span>
      <button class="small" onclick={() => app.openSettings("speech")}>Change speech</button>
    </div>
  {/if}

  <div class="switch-row">
    <div class="text"><strong>Project</strong><span>Where the meeting is kept.</span></div>
    <div class="row">
      <select aria-label="Project" bind:value={into}>
        <option value="">No project</option>
        {#each projects as p (p.id)}<option value={String(p.id)}>{p.name}</option>{/each}
        <option value={NEW}>New project…</option>
      </select>
      {#if into === NEW}<input type="text" placeholder="Project name" aria-label="New project name" bind:value={newName} />{/if}
    </div>
  </div>

  <footer>
    <span class="small muted grow">Tell people before you record them.</span>
    <button class="ghost" onclick={onclose}>Cancel</button>
    <button class="primary" onclick={start} disabled={downloading !== null}>Start meeting</button>
  </footer>
</section>

<style>
  .setup { display: flex; flex-direction: column; gap: 0; width: 100%; max-width: 620px; margin: 24px auto 0; }
  .setup h2 { margin-bottom: 14px; }
  .switch-row { align-items: center; }
  .switch-row:nth-child(2) { border-top: 1px solid var(--rule); padding-top: 12px; }
  select { width: auto; max-width: 200px; }
  .row input { max-width: 180px; }
  progress { width: 120px; }
  .limit { margin: 10px 0; }
  footer { display: flex; align-items: center; gap: 8px; padding-top: 14px; border-top: 1px solid var(--rule); margin-top: 0; }
</style>
