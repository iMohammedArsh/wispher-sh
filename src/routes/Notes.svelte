<script lang="ts">
  // Notes and meetings, filed under projects. Three places, one at a time: the
  // library, the choices for a new meeting, and the recording itself.
  import { api, errorText, on, type Note, type NoteOptions, type Project } from "../lib/ipc";
  import { app } from "../lib/state.svelte";
  import { clockTime, dayLabel, lengthLabel } from "../lib/format";
  import { createReveal } from "../lib/reveal";
  import Icon from "../components/Icon.svelte";
  import ConfirmButton from "../components/ConfirmButton.svelte";
  import MeetingSetup from "../components/notes/MeetingSetup.svelte";
  import NoteDetail from "../components/notes/NoteDetail.svelte";
  import Recording from "../components/notes/Recording.svelte";

  const UNFILED = "unfiled";

  let notes = $state.raw<Note[]>([]);
  let projects = $state.raw<Project[]>([]);
  let query = $state("");
  /** Which notes are listed: all, unfiled, or one project's. */
  let filter = $state<number | typeof UNFILED | null>(null);
  /** Which kind is listed: all, meetings or voice notes. */
  let kind = $state<"all" | "meeting" | "voice">("all");
  let selectedId = $state<number | null>(null);
  let live = $state("");
  // The note is written out a word at a time as the engine hears it.
  const writing = createReveal((text) => (live = text));
  let loaded = $state(false);
  let now = $state(Date.now());

  /** The choices for a new meeting are showing. */
  let setting = $state(false);
  let renaming = $state<string | null>(null);
  let micLevel = $state(0);
  let callLevel = $state(0);

  async function load() {
    try {
      [notes, projects] = await Promise.all([api.notes(query), api.projects()]);
      if (typeof filter === "number" && !projects.some((p) => p.id === filter)) filter = null;
    } catch (error) {
      app.notify(errorText(error), "error");
    } finally {
      loaded = true;
    }
  }

  $effect(() => {
    void app.dataVersion;
    void query;
    const timer = setTimeout(load, 120);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    const subscriptions = [
      on<string>("note-progress", (text) => writing.set(text)),
      on<number>("level", (level) => (micLevel = level)),
      on<number>("system-level", (level) => (callLevel = level)),
    ];
    const tick = setInterval(() => (now = Date.now()), 500);
    return () => {
      clearInterval(tick);
      subscriptions.forEach((s) => void s.then((off) => off()));
    };
  });

  const status = $derived(app.status);
  const noteActive = $derived(status.kind === "note" && ["recording", "transcribing", "polishing"].includes(status.phase));
  const noteError = $derived(status.kind === "note" && status.phase === "error" ? status.message : null);
  const dictating = $derived(status.kind !== "note" && status.phase !== "idle" && status.phase !== "done" && status.phase !== "error");
  const shown = $derived(
    notes.filter(
      (n) =>
        (kind === "all" || (n.kind === "meeting") === (kind === "meeting")) &&
        (filter === null || (filter === UNFILED ? n.project_id === null : n.project_id === filter)),
    ),
  );
  // One group per day, newest first (the order they arrive in).
  const groups = $derived.by(() => {
    const out: { label: string; notes: Note[] }[] = [];
    for (const note of shown) {
      const label = dayLabel(note.created_at);
      const last = out[out.length - 1];
      if (last?.label === label) last.notes.push(note);
      else out.push({ label, notes: [note] });
    }
    return out;
  });
  const selected = $derived(shown.find((n) => n.id === selectedId) ?? shown[0] ?? null);
  const filtered = $derived(projects.find((p) => p.id === filter) ?? null);
  const totalMs = $derived(notes.reduce((a, n) => a + n.duration_ms, 0));
  const unfiled = $derived(notes.filter((n) => n.project_id === null).length);
  const aiOff = $derived(app.settings?.ai.provider === "off");
  // Hams cloud writes a summary only when asked, never by itself after a recording.
  const cloudOnly = $derived(app.settings?.ai.provider === "hams");
  const projectName = (id: number | null) => projects.find((p) => p.id === id)?.name ?? "";

  // When a note finishes, jump to it.
  let wasActive = false;
  $effect(() => {
    if (wasActive && !noteActive) {
      selectedId = null;
      filter = null;
      kind = "all";
      writing.clear();
      micLevel = callLevel = 0;
      void load();
    }
    wasActive = noteActive;
  });

  async function start(options: NoteOptions) {
    writing.clear();
    setting = false;
    await app.run(() => api.noteToggle(options));
  }

  const voiceNote = () => start({ project_id: typeof filter === "number" ? filter : null, meeting: false, system_audio: false, voices: false });

  async function change(action: () => Promise<unknown>, success?: string) {
    await app.run(action, success);
    await load();
  }

  async function renameProject(project: Project) {
    if (renaming?.trim() && renaming.trim() !== project.name) await change(() => api.projectRename(project.id, renaming!));
    renaming = null;
  }

  function pickProject(value: string) {
    renaming = null;
    filter = value === "" ? null : value === UNFILED ? UNFILED : Number(value);
  }

</script>

<div class="page wide">
  {#if noteActive}
    <Recording {live} {now} {micLevel} {callLevel} noSummary={aiOff || cloudOnly} />
  {:else if setting}
    <MeetingSetup {projects} project={typeof filter === "number" ? filter : null} onstart={start} onclose={() => (setting = false)} />
  {:else}
    <header class="title-row">
      <div>
        <h1>Notes</h1>
        <p class="sub">
          {#if notes.length}{notes.length} {notes.length === 1 ? "note" : "notes"} · {lengthLabel(totalMs)} recorded.{" "}{/if}Never typed into another app.
        </p>
      </div>
      <div class="actions">
        <button onclick={voiceNote} disabled={dictating}><Icon name="mic" />Voice note</button>
        <button class="primary" onclick={() => (setting = true)} disabled={dictating}><Icon name="people" />New meeting</button>
      </div>
    </header>

    {#if noteError}
      <div class="notice bad"><span class="grow">{noteError}</span></div>
    {/if}

    <div class="layout">
      <aside class="list" aria-label="Your notes">
        <label class="search">
          <Icon name="search" size={14} />
          <input type="search" placeholder="Search notes" bind:value={query} aria-label="Search notes" />
        </label>
        <div class="kinds-filter" role="group" aria-label="Kind of note">
          {#each [["all", "All"], ["meeting", "Meetings"], ["voice", "Voice notes"]] as const as [id, label] (id)}
            <button class="small" class:on={kind === id} aria-pressed={kind === id} onclick={() => (kind = id)}>{label}</button>
          {/each}
        </div>
        {#if projects.length}
          <select aria-label="Show project" value={filter === null ? "" : String(filter)} onchange={(e) => pickProject(e.currentTarget.value)}>
            <option value="">All projects</option>
            {#each projects as p (p.id)}<option value={String(p.id)}>{p.name} ({p.notes})</option>{/each}
            <option value={UNFILED}>Not in a project ({unfiled})</option>
          </select>
          {#if filtered}
            <div class="manage">
              {#if renaming !== null}
                <input
                  type="text"
                  aria-label="Project name"
                  bind:value={renaming}
                  onkeydown={(e) => (e.key === "Enter" ? renameProject(filtered) : e.key === "Escape" && (renaming = null))}
                />
                <button class="small" onclick={() => renameProject(filtered)}>Save</button>
              {:else}
                <button class="ghost small" onclick={() => (renaming = filtered.name)}>Rename</button>
                <ConfirmButton small ghost confirm="Delete? Its notes are kept." onconfirm={() => change(() => api.projectDelete(filtered.id), "Project deleted")}>Delete project</ConfirmButton>
              {/if}
            </div>
          {/if}
        {/if}

        {#if loaded && shown.length === 0}
          <p class="empty small">{query ? "No note matches that search." : filter !== null || kind !== "all" ? "No notes here yet." : "Notes you record appear here."}</p>
        {/if}
        {#each groups as group (group.label)}
          <h3 class="day">{group.label}</h3>
          <ul class="items">
            {#each group.notes as note (note.id)}
              <li>
                <button class="row-item" class:selected={note.id === selected?.id} onclick={() => (selectedId = note.id)}>
                  <span class="name"><Icon name={note.kind === "meeting" ? "people" : "mic"} size={13} />{note.title || "Untitled note"}</span>
                  <span class="small muted num">
                    {clockTime(note.created_at)} · {lengthLabel(note.duration_ms)}{note.speakers.length > 1 ? ` · ${note.speakers.length} people` : ""}{note.project_id !== null && filter === null ? ` · ${projectName(note.project_id)}` : ""}
                  </span>
                </button>
              </li>
            {/each}
          </ul>
        {/each}
      </aside>

      {#if selected}
        <NoteDetail note={selected} {projects} {aiOff} {cloudOnly} onchange={load} />
      {:else if loaded}
        <div class="first">
          <h2>{notes.length ? "Nothing here yet" : "Record your first meeting"}</h2>
          <p class="muted">Press New meeting, or Voice note for a thought of your own. Hams saves the words while you talk, so nothing is lost if it closes.</p>
          <p class="small muted">You can also start one from the Hams menu in the {app.words.tray}, or with a key set in Settings → Shortcuts.</p>
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .wide { max-width: 1040px; }
  .layout { display: grid; grid-template-columns: 250px minmax(0, 1fr); gap: 28px; align-items: start; border-top: 1px solid var(--border); padding-top: 24px; }
  .list { display: flex; flex-direction: column; gap: 10px; }
  .search { position: relative; display: block; color: var(--muted); }
  .search :global(.icon) { position: absolute; left: 10px; top: 10px; }
  .search input { padding-left: 30px; }
  .kinds-filter { display: flex; gap: 2px; }
  .kinds-filter button { border-color: transparent; background: transparent; color: var(--muted); }
  .kinds-filter button.on { background: var(--active); color: var(--text); }
  .list ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 2px; }
  .day { font-size: 12px; font-weight: 500; color: var(--muted); padding: 6px 10px 0; }
  .manage { display: flex; gap: 6px; align-items: center; }
  .row-item {
    width: 100%; height: auto; padding: 8px 10px; border: none; background: transparent;
    flex-direction: column; align-items: flex-start; gap: 2px; text-align: left;
  }
  .row-item:hover:not(.selected) { background: var(--raised); }
  .row-item.selected { background: var(--active); }
  .name { display: flex; align-items: center; gap: 8px; font-weight: 500; font-size: 14px; width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .name :global(.icon) { color: var(--muted); }
  .first { display: flex; flex-direction: column; align-items: flex-start; gap: 12px; padding: 24px; border: 1px dashed var(--control); border-radius: var(--radius-card); }
  .first p { max-width: 56ch; }
  @media (max-width: 820px) {
    .layout { grid-template-columns: 1fr; }
  }
</style>
