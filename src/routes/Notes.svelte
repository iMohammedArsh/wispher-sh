<script lang="ts">
  // Notes and meeting notes, filed under projects. The engine saves a recording
  // as it goes; this screen starts it, shows it arriving and organises the result.
  import { api, errorText, on, type Note, type Project } from "../lib/ipc";
  import { app } from "../lib/state.svelte";
  import { clockTime, dayLabel, duration, groupedNumber, lengthLabel } from "../lib/format";
  import { noteMarkdown, parseSummary } from "../lib/summary";
  import { createReveal } from "../lib/reveal";
  import Icon from "../components/Icon.svelte";
  import ConfirmButton from "../components/ConfirmButton.svelte";

  const NEW = "new";
  const UNFILED = "unfiled";

  let notes = $state.raw<Note[]>([]);
  let projects = $state.raw<Project[]>([]);
  let query = $state("");
  /** Which notes are listed: all, unfiled, or one project's. */
  let filter = $state<number | typeof UNFILED | null>(null);
  /** Which kind is listed: all, meetings or voice notes. */
  let kind = $state<"all" | "meeting" | "voice">("all");
  /** What the open note shows. */
  let view = $state<"summary" | "transcript">("summary");
  let selectedId = $state<number | null>(null);
  let live = $state("");
  // The note is written out a word at a time as the engine hears it.
  const writing = createReveal((text) => (live = text));
  let loaded = $state(false);
  let now = $state(Date.now());

  // The start controls, remembered by the engine between notes.
  let startProject = $state<string>("");
  let newName = $state("");
  let callAudio = $state(true);
  let callAudioAvailable = $state(false);

  let renaming = $state<string | null>(null);
  let summarizing = $state<number | null>(null);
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
    api
      .noteOptions()
      .then((o) => {
        startProject = o.project_id === null ? "" : String(o.project_id);
        // A first-time user has never turned it off.
        callAudio = o.meeting ? o.system_audio : true;
      })
      .catch(() => {});
    api.systemAudioAvailable().then((v) => (callAudioAvailable = v)).catch(() => {});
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
  const recordingNote = $derived(noteActive && status.phase === "recording");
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
  // Hams cloud polish writes dictations and rewrites, not summaries of recordings.
  const cloudOnly = $derived(app.settings?.ai.provider === "hams");
  const noSummary = $derived(aiOff || cloudOnly);
  const projectName = (id: number | null) => projects.find((p) => p.id === id)?.name ?? "";

  // Looking at a project, a new note goes into it.
  $effect(() => {
    if (typeof filter === "number") startProject = String(filter);
  });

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

  async function start(meeting: boolean) {
    writing.clear();
    await app.run(async () => {
      let project: number | null = startProject && startProject !== NEW ? Number(startProject) : null;
      if (startProject === NEW && newName.trim()) {
        project = await api.projectAdd(newName);
        startProject = String(project);
        newName = "";
      }
      await api.noteToggle({ project_id: project, meeting, system_audio: meeting && callAudio && callAudioAvailable });
    });
  }

  async function change(action: () => Promise<unknown>, success?: string) {
    await app.run(action, success);
    await load();
  }

  async function rename(note: Note, title: string) {
    const clean = title.trim();
    if (clean && clean !== note.title) await change(() => api.noteRename(note.id, clean));
  }

  async function fileUnder(note: Note, value: string) {
    if (value === NEW) {
      renaming = null;
      newFor = note.id;
      return;
    }
    await change(() => api.noteSetProject(note.id, value ? Number(value) : null));
  }

  /** The note a new project name is being typed for. */
  let newFor = $state<number | null>(null);
  let newForName = $state("");
  async function createFor(note: Note, name: string) {
    if (!name.trim()) return;
    await change(async () => api.noteSetProject(note.id, await api.projectAdd(name)), "Filed");
    newFor = null;
    newForName = "";
  }

  async function renameProject(project: Project) {
    if (renaming?.trim() && renaming.trim() !== project.name) await change(() => api.projectRename(project.id, renaming!));
    renaming = null;
  }

  function pickProject(value: string) {
    renaming = null;
    filter = value === "" ? null : value === UNFILED ? UNFILED : Number(value);
  }

  async function summarize(note: Note) {
    summarizing = note.id;
    await change(() => api.noteSummarize(note.id), "Summary written");
    summarizing = null;
  }

  const meta = (note: Note) => `${dayLabel(note.created_at)}, ${clockTime(note.created_at)} · ${lengthLabel(note.duration_ms)}`;
</script>

<div class="page wide">
  <header class="title-row">
    <div>
      <h1>Notes</h1>
      <p class="sub">
        {#if notes.length}{notes.length} {notes.length === 1 ? "note" : "notes"} · {lengthLabel(totalMs)} recorded.{" "}{/if}Hams writes down what you record. It is never typed into another app.
      </p>
    </div>
    {#if recordingNote}
      <div class="actions">
        <ConfirmButton onconfirm={() => app.run(api.cancel, "Note discarded")} confirm="Discard the recording?">Discard</ConfirmButton>
        <button class="primary" onclick={() => app.run(() => api.noteToggle())}><Icon name="check" />Finish {status.meeting ? "meeting" : "note"}</button>
      </div>
    {/if}
  </header>

  {#if !noteActive}
    <div class="kinds">
      <section class="panel kind-card" aria-labelledby="voice-title">
        <h2 id="voice-title"><Icon name="mic" size={16} />Voice note</h2>
        <p><strong>Just you.</strong> An idea, a reminder, a long thought.</p>
        <p class="small muted">{noSummary ? "You get the transcript." : "You get a title, key points and any to-dos."}</p>
        <div class="go"><button onclick={() => start(false)} disabled={dictating}>Record voice note</button></div>
      </section>
      <section class="panel kind-card" aria-labelledby="meeting-title">
        <h2 id="meeting-title"><Icon name="people" size={16} />Meeting</h2>
        <p><strong>You and others.</strong> A call, or a room of people.</p>
        <p class="small muted">{noSummary ? "You get the transcript." : "You get an overview, decisions, action items and open questions."}</p>
        <div class="go">
          <button class="primary" onclick={() => start(true)} disabled={dictating}>Start meeting</button>
          {#if callAudioAvailable}
            <label class="call" title="Records what your {app.words.computer} plays, so the other people on a call are in the note">
              <input class="switch" type="checkbox" role="switch" bind:checked={callAudio} />
              <span class="small">With call audio</span>
            </label>
          {/if}
        </div>
      </section>
    </div>
    <div class="file-into">
      <label class="row">
        <span class="small muted">Save the new one in</span>
        <select bind:value={startProject}>
          <option value="">No project</option>
          {#each projects as p (p.id)}<option value={String(p.id)}>{p.name}</option>{/each}
          <option value={NEW}>New project…</option>
        </select>
      </label>
      {#if startProject === NEW}
        <input class="new-name" type="text" placeholder="Project name" aria-label="New project name" bind:value={newName} />
      {/if}
      {#if callAudioAvailable && callAudio}<span class="small muted">Tell people before you record them.</span>{/if}
    </div>
  {/if}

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

      {#if noteActive}
        <ul class="items">
          <li>
            <button class="selected row-item" aria-current="true">
              <span class="name"><span class="live-dot"></span>{recordingNote ? "Recording" : "Finishing…"}</span>
              <span class="small muted num">Now{recordingNote ? ` · ${duration(now - status.started_at)}` : ""}</span>
            </button>
          </li>
        </ul>
      {/if}
      {#if loaded && shown.length === 0 && !noteActive}
        <p class="empty small">{query ? "No note matches that search." : filter !== null || kind !== "all" ? "No notes here yet." : "Notes you record appear here."}</p>
      {/if}
      {#each groups as group (group.label)}
        <h3 class="day">{group.label}</h3>
        <ul class="items">
          {#each group.notes as note (note.id)}
            <li>
              <button class="row-item" class:selected={note.id === selected?.id && !noteActive} onclick={() => (selectedId = note.id)}>
                <span class="name"><Icon name={note.kind === "meeting" ? "people" : "mic"} size={13} />{note.title || "Untitled note"}</span>
                <span class="small muted num">
                  {clockTime(note.created_at)} · {lengthLabel(note.duration_ms)}{note.project_id !== null && filter === null ? ` · ${projectName(note.project_id)}` : ""}
                </span>
              </button>
            </li>
          {/each}
        </ul>
      {/each}
    </aside>

    <article class="detail" aria-live={noteActive ? "polite" : undefined}>
      {#if noteActive}
        <div class="live-head">
          {#if recordingNote}
            <span class="live-dot"></span>
            <h2>{status.meeting ? "Recording the meeting" : "Recording"}</h2>
            <span class="num muted clock">{duration(now - status.started_at)}</span>
          {:else}
            <h2>{status.phase === "polishing" ? "Writing the summary…" : "Finishing the transcript…"}</h2>
          {/if}
        </div>
        {#if recordingNote}
          <div class="meters" aria-hidden="true">
            <span class="small muted">Your mic</span>
            <span class="meter"><span style:width="{Math.min(100, micLevel * 100)}%"></span></span>
            {#if status.system_audio}
              <span class="small muted">Call audio</span>
              <span class="meter"><span style:width="{Math.min(100, callLevel * 100)}%"></span></span>
            {/if}
          </div>
        {/if}
        {#if status.message && recordingNote}
          <div class="notice bad"><span class="grow">{status.message}</span><button class="small" onclick={() => api.openPermissionSettings("system_audio")}>Open {app.words.settings}</button></div>
        {/if}
        <p class="muted small">
          Saved as you go: if Hams closes, what's here is kept.{noSummary ? "" : " When you finish, only the text is sent for the summary."}
        </p>
        <div class="transcript live-text">
          {#if live}
            {#each live.split("\n\n") as paragraph}<p>{paragraph}</p>{/each}
          {:else}
            <p class="muted">The first words appear after about 10 seconds of talking.</p>
          {/if}
        </div>
      {:else if selected}
        {@const note = selected}
        <input
          class="title-input"
          type="text"
          value={note.title}
          placeholder="Untitled note"
          aria-label="Note title"
          onchange={(e) => rename(note, e.currentTarget.value)}
          onkeydown={(e) => e.key === "Enter" && e.currentTarget.blur()}
        />
        <div class="meta">
          <span class="small muted num">{meta(note)} · {groupedNumber(note.words)} words{note.audio_sources === "mic+system" ? " · with call audio" : ""}</span>
          <div class="row">
            {#if newFor === note.id}
              <input
                class="new-name"
                type="text"
                placeholder="Project name"
                aria-label="New project name"
                bind:value={newForName}
                onkeydown={(e) => (e.key === "Enter" ? createFor(note, newForName) : e.key === "Escape" && (newFor = null))}
              />
              <button class="small" onclick={() => createFor(note, newForName)}>Add</button>
              <button class="ghost small" onclick={() => (newFor = null)}>Cancel</button>
            {:else}
              <select aria-label="Project" value={note.project_id === null ? "" : String(note.project_id)} onchange={(e) => fileUnder(note, e.currentTarget.value)}>
                <option value="">No project</option>
                {#each projects as p (p.id)}<option value={String(p.id)}>{p.name}</option>{/each}
                <option value={NEW}>New project…</option>
              </select>
            {/if}
          </div>
        </div>

        {#if note.suggested_project && note.project_id === null}
          {@const known = projects.find((p) => p.name === note.suggested_project)}
          <div class="suggest">
            <span class="grow">{known ? "File under" : "Create the project"} <strong>{note.suggested_project}</strong>{known ? "?" : " and file this there?"}</span>
            <button class="small primary" onclick={() => createFor(note, note.suggested_project)}>Yes</button>
            <button class="small ghost" onclick={() => change(() => api.noteSetProject(note.id, null))}>No</button>
          </div>
        {/if}

        <div class="row tools">
          {#if note.summary}
            <button class="small" onclick={() => app.run(() => api.copy(note.summary), "Summary copied")}><Icon name="copy" size={14} />Copy summary</button>
          {/if}
          <button class="small" onclick={() => app.run(() => api.copy(noteMarkdown(note, meta(note))), "Copied as Markdown")}><Icon name="copy" size={14} />Copy as Markdown</button>
          {#if !noSummary}
            <button class="small" disabled={summarizing !== null} onclick={() => summarize(note)}>
              <Icon name="rewrite" size={14} />{summarizing === note.id ? "Writing…" : note.summary ? "Rewrite summary" : "Write summary"}
            </button>
          {/if}
          <span class="grow"></span>
          <ConfirmButton small ghost label="Delete note" confirm="Delete this note?" onconfirm={() => change(() => api.noteDelete(note.id), "Note deleted")}><Icon name="trash" size={14} /></ConfirmButton>
        </div>

        <div class="views" role="tablist" aria-label="What to show">
          <button role="tab" aria-selected={view === "summary"} class:on={view === "summary"} onclick={() => (view = "summary")}>Summary</button>
          <button role="tab" aria-selected={view === "transcript"} class:on={view === "transcript"} onclick={() => (view = "transcript")}>Transcript</button>
        </div>

        {#if view === "transcript"}
          <div class="transcript">
            {#each note.transcript.split("\n\n") as paragraph}<p>{paragraph}</p>{/each}
          </div>
        {:else if note.summary}
          <section class="summary" aria-label="Summary">
            {#each parseSummary(note.summary) as part}
              <h3 class="label">{part.heading ?? "Key points"}</h3>
              <ul>
                {#each part.items as item}<li class:plain={!item.point}>{item.text}</li>{/each}
              </ul>
            {/each}
          </section>
        {:else if aiOff}
          <p class="small muted">No summary. Turn on an AI provider to get a title, key points, decisions and action items. <button class="ghost small" onclick={() => app.openSettings("ai")}>Open AI settings</button></p>
        {:else if cloudOnly}
          <p class="small muted">Hams cloud polishes dictations but doesn't write summaries. Use your own AI provider to get one. <button class="ghost small" onclick={() => app.openSettings("ai")}>Open AI settings</button></p>
        {:else}
          <p class="small muted">No summary yet. Press “Write summary” above.</p>
        {/if}
      {:else if loaded}
        <div class="first">
          <h2>{notes.length ? "Nothing here yet" : "Record your first note"}</h2>
          <p class="muted">Choose Voice note or Meeting above. Hams saves the transcript while you talk, so nothing is lost if it closes.</p>
          <p class="small muted">You can also start a note from the Hams menu in the {app.words.tray}, or with a key set in Settings → Shortcuts.</p>
        </div>
      {/if}
    </article>
  </div>
</div>

<style>
  .wide { max-width: 1040px; }
  .kinds { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }
  .kind-card { display: flex; flex-direction: column; gap: 4px; padding: 14px 16px; }
  .kind-card h2 { display: flex; align-items: center; gap: 8px; }
  .go { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; margin-top: auto; padding-top: 8px; }
  .call { display: flex; align-items: center; gap: 8px; cursor: pointer; }
  .file-into { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; margin-top: -12px; }
  .file-into select, .meta select { width: auto; max-width: 220px; }
  .new-name { max-width: 200px; }

  .layout { display: grid; grid-template-columns: 250px minmax(0, 1fr); gap: 28px; align-items: start; border-top: 1px solid var(--border); padding-top: 24px; }
  .list { display: flex; flex-direction: column; gap: 10px; }
  .search { position: relative; display: block; color: var(--muted); }
  .search :global(.icon) { position: absolute; left: 10px; top: 10px; }
  .search input { padding-left: 30px; }
  .kinds-filter { display: flex; gap: 2px; }
  .kinds-filter button, .views button { border-color: transparent; background: transparent; color: var(--muted); }
  .kinds-filter button.on, .views button.on { background: var(--active); color: var(--text); }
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
  .views { display: flex; gap: 2px; padding-bottom: 10px; border-bottom: 1px solid var(--rule); }
  .detail { min-width: 0; display: flex; flex-direction: column; gap: 16px; }
  .title-input {
    border: 1px solid transparent; background: transparent; padding: 2px 6px; margin: -3px -7px;
    font-size: 22px; font-weight: 600; letter-spacing: -0.01em; min-height: 0; width: calc(100% + 14px);
  }
  .title-input:hover { border-color: var(--border); }
  .meta { display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap; }
  .suggest { display: flex; align-items: center; gap: 8px; padding: 8px 12px; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface); font-size: 13px; }
  .tools { flex-wrap: wrap; }
  .summary { max-width: 68ch; user-select: text; }
  .summary h3 { margin-top: 14px; }
  .summary h3:first-child { margin-top: 0; }
  .summary ul { margin: 0; padding-left: 18px; display: flex; flex-direction: column; gap: 5px; }
  .summary li.plain { list-style: none; margin-left: -18px; }
  .summary li::marker { color: var(--muted); }
  .label { font-size: 13px; color: var(--muted); font-weight: 500; margin-bottom: 8px; }
  .transcript { display: flex; flex-direction: column; gap: 12px; line-height: 1.6; max-width: 68ch; user-select: text; }
  .live-head { display: flex; align-items: center; gap: 10px; }
  .clock { font-size: 16px; }
  .meters { display: grid; grid-template-columns: auto minmax(0, 220px); gap: 6px 12px; align-items: center; }
  .meter { height: 6px; border-radius: 999px; background: var(--active); overflow: hidden; }
  .meter span { display: block; height: 100%; background: var(--live); transition: width 80ms linear; }
  .live-text { padding: 16px 18px; border-radius: var(--radius-card); background: var(--raised); min-height: 120px; }
  .first { display: flex; flex-direction: column; align-items: flex-start; gap: 12px; padding: 24px; border: 1px dashed var(--control); border-radius: var(--radius-card); }
  .first p { max-width: 56ch; }
  @media (max-width: 820px) {
    .layout { grid-template-columns: 1fr; }
  }
</style>
