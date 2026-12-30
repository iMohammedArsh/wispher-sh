<script lang="ts">
  // One note or meeting, in layers: what it was about, what has to happen, and
  // every word, so nobody reads the transcript to find a to-do.
  import { api, type Note, type Project } from "../../lib/ipc";
  import { app } from "../../lib/state.svelte";
  import { clockTime, dayLabel, groupedNumber, lengthLabel } from "../../lib/format";
  import { layers, ownerOf, voiceColour } from "../../lib/meeting";
  import { noteMarkdown, parseSummary } from "../../lib/summary";
  import ConfirmButton from "../ConfirmButton.svelte";
  import Icon from "../Icon.svelte";
  import People from "./People.svelte";
  import Turns from "./Turns.svelte";

  const NEW = "new";

  let { note, projects, aiOff, cloudOnly, onchange }: { note: Note; projects: Project[]; aiOff: boolean; cloudOnly: boolean; onchange: () => Promise<void> } = $props();

  type Layer = "summary" | "todo" | "transcript";
  let layer = $state<Layer>("summary");
  /** Only this person's lines, in the transcript. */
  let only = $state<string | null>(null);
  let summarizing = $state(false);
  let newFor = $state(false);
  let newName = $state("");

  const noSummary = $derived(aiOff);
  const split = $derived(layers(parseSummary(note.summary)));
  const toDos = $derived(split.act.reduce((n, s) => n + s.items.length, 0));
  const meta = $derived(`${dayLabel(note.created_at)}, ${clockTime(note.created_at)} · ${lengthLabel(note.duration_ms)}`);

  // Another note starts at the top layer again.
  let shown = 0;
  $effect.pre(() => {
    if (note.id !== shown) {
      shown = note.id;
      layer = note.summary ? "summary" : "transcript";
      only = null;
      newFor = false;
    }
  });
  // A renamed or joined voice is no longer there to filter by.
  $effect(() => {
    if (only !== null && !note.speakers.includes(only)) only = null;
  });

  async function change(action: () => Promise<unknown>, success?: string) {
    await app.run(action, success);
    await onchange();
  }

  async function rename(title: string) {
    const clean = title.trim();
    if (clean && clean !== note.title) await change(() => api.noteRename(note.id, clean));
  }

  async function fileUnder(value: string) {
    if (value === NEW) newFor = true;
    else await change(() => api.noteSetProject(note.id, value ? Number(value) : null));
  }

  async function createProject(name: string) {
    if (!name.trim()) return;
    await change(async () => api.noteSetProject(note.id, await api.projectAdd(name)), "Filed");
    newFor = false;
    newName = "";
  }

  async function summarize() {
    summarizing = true;
    await change(() => api.noteSummarize(note.id), "Summary written");
    summarizing = false;
    layer = "summary";
  }

  const layerNames = $derived<[Layer, string][]>([
    ["summary", "Summary"],
    ["todo", toDos ? `To-dos · ${toDos}` : "To-dos"],
    ["transcript", "Transcript"],
  ]);
</script>

<article class="detail">
  <header>
    <input
      class="title-input"
      type="text"
      value={note.title}
      placeholder="Untitled note"
      aria-label="Note title"
      onchange={(e) => rename(e.currentTarget.value)}
      onkeydown={(e) => e.key === "Enter" && e.currentTarget.blur()}
    />
    <div class="meta">
      <span class="small muted num">{meta} · {groupedNumber(note.words)} words{note.audio_sources === "mic+system" ? " · with call audio" : ""}</span>
      <div class="row">
        {#if newFor}
          <input
            class="new-name"
            type="text"
            placeholder="Project name"
            aria-label="New project name"
            bind:value={newName}
            onkeydown={(e) => (e.key === "Enter" ? createProject(newName) : e.key === "Escape" && (newFor = false))}
          />
          <button class="small" onclick={() => createProject(newName)}>Add</button>
          <button class="ghost small" onclick={() => (newFor = false)}>Cancel</button>
        {:else}
          <select aria-label="Project" value={note.project_id === null ? "" : String(note.project_id)} onchange={(e) => fileUnder(e.currentTarget.value)}>
            <option value="">No project</option>
            {#each projects as p (p.id)}<option value={String(p.id)}>{p.name}</option>{/each}
            <option value={NEW}>New project…</option>
          </select>
        {/if}
        <button class="ghost small" aria-label="Copy as Markdown" title="Copy everything as Markdown" onclick={() => app.run(() => api.copy(noteMarkdown(note, meta)), "Copied as Markdown")}><Icon name="copy" size={14} /></button>
        <ConfirmButton small ghost label="Delete note" confirm="Delete this note?" onconfirm={() => change(() => api.noteDelete(note.id), "Note deleted")}><Icon name="trash" size={14} /></ConfirmButton>
      </div>
    </div>
  </header>

  {#if note.suggested_project && note.project_id === null}
    {@const known = projects.find((p) => p.name === note.suggested_project)}
    <div class="suggest">
      <span class="grow">{known ? "File under" : "Create the project"} <strong>{note.suggested_project}</strong>{known ? "?" : " and file this there?"}</span>
      <button class="small primary" onclick={() => createProject(note.suggested_project)}>Yes</button>
      <button class="small ghost" onclick={() => change(() => api.noteSetProject(note.id, null))}>No</button>
    </div>
  {/if}

  {#if note.speakers.length}
    <People
      transcript={note.transcript}
      speakers={note.speakers}
      selected={only}
      onpick={(name) => ((only = name), (layer = "transcript"))}
      onrename={(from, to) => change(() => api.noteRenameSpeaker(note.id, from, to), "Renamed")}
    />
  {/if}

  <div class="layers" role="tablist" aria-label="What to show">
    {#each layerNames as [id, label] (id)}
      <button role="tab" aria-selected={layer === id} class:on={layer === id} onclick={() => (layer = id)}>{label}</button>
    {/each}
    <span class="grow"></span>
    {#if !noSummary}
      <button class="small" disabled={summarizing} onclick={summarize}>
        <Icon name="rewrite" size={14} />{summarizing ? "Writing…" : note.summary ? "Rewrite summary" : "Write summary"}
      </button>
    {/if}
  </div>

  {#if cloudOnly && layer !== "transcript"}
    <p class="small muted">Hams cloud writes the summary. This note's words{note.speakers.length ? " and voice names" : ""} and your project names are sent there when you press the button, and aren't saved.</p>
  {/if}

  {#if layer === "transcript"}
    {#if only}<p class="small muted">Only {only}'s lines. <button class="ghost small" onclick={() => (only = null)}>Show everyone</button></p>{/if}
    <Turns transcript={note.transcript} speakers={note.speakers} {only} />
  {:else if !note.summary}
    {#if aiOff}
      <p class="small muted">No summary. Turn on an AI provider to get an overview, decisions and to-dos. <button class="ghost small" onclick={() => app.openSettings("ai")}>Open AI settings</button></p>
    {:else}
      <p class="small muted">No summary yet. Press “Write summary”.</p>
    {/if}
  {:else if layer === "summary"}
    <section class="summary" aria-label="Summary">
      {#each split.read as part}
        <h3 class="label">{part.heading ?? "Key points"}</h3>
        <ul>
          {#each part.items as item}<li class:plain={!item.point}>{item.text}</li>{/each}
        </ul>
      {/each}
      {#if !split.read.length}<p class="small muted">Everything from this one is under To-dos.</p>{/if}
    </section>
    <button class="ghost small copy" onclick={() => app.run(() => api.copy(note.summary), "Summary copied")}><Icon name="copy" size={14} />Copy summary</button>
  {:else}
    <section class="summary" aria-label="To-dos and decisions">
      {#each split.act as part}
        <h3 class="label">{part.heading}</h3>
        <ul class="tasks">
          {#each part.items as item}
            {@const task = ownerOf(item.text, note.speakers)}
            <li>
              {#if task.owner}<span class="owner" style:--voice="var(--voice-{voiceColour(task.owner, note.speakers)})"><span class="dot"></span>{task.owner}</span>{/if}
              <span>{task.text}</span>
            </li>
          {/each}
        </ul>
      {/each}
      {#if !toDos}<p class="small muted">Nothing to do came out of this one.</p>{/if}
    </section>
  {/if}
</article>

<style>
  .detail { min-width: 0; display: flex; flex-direction: column; gap: 16px; }
  header { display: flex; flex-direction: column; gap: 6px; }
  .title-input {
    border: 1px solid transparent; background: transparent; padding: 2px 6px; margin: -3px -7px;
    font-size: 22px; font-weight: 600; letter-spacing: -0.01em; min-height: 0; width: calc(100% + 14px);
  }
  .title-input:hover { border-color: var(--border); }
  .meta { display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap; }
  select { width: auto; max-width: 200px; }
  .new-name { max-width: 180px; }
  .suggest { display: flex; align-items: center; gap: 8px; padding: 8px 12px; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface); font-size: 13px; }
  .layers { display: flex; align-items: center; gap: 2px; padding-bottom: 10px; border-bottom: 1px solid var(--rule); }
  .layers [role="tab"] { border-color: transparent; background: transparent; color: var(--muted); }
  .layers [role="tab"].on { background: var(--active); color: var(--text); }
  .summary { max-width: 68ch; user-select: text; }
  .summary h3 { margin-top: 18px; }
  .summary h3:first-child { margin-top: 0; }
  .label { font-size: 13px; color: var(--muted); font-weight: 500; margin-bottom: 8px; }
  .summary ul { margin: 0; padding-left: 18px; display: flex; flex-direction: column; gap: 5px; }
  .summary li.plain { list-style: none; margin-left: -18px; }
  .summary li::marker { color: var(--muted); }
  .summary ul.tasks { list-style: none; padding: 0; gap: 0; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface); }
  .tasks li { display: flex; gap: 10px; align-items: baseline; padding: 9px 12px; border-top: 1px solid var(--rule); }
  .tasks li:first-child { border-top: none; }
  .owner { display: flex; align-items: baseline; gap: 6px; flex: none; font-size: 13px; font-weight: 500; }
  .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--voice); }
  .copy { align-self: flex-start; }
</style>
