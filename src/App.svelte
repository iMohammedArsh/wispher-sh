<script lang="ts">
  import { onMount } from "svelte";
  import { app, type Route, type SettingsArea } from "./lib/state.svelte";
  import { duration, shortcutLabel } from "./lib/format";
  import { inTauri } from "./lib/ipc";
  import Icon, { type IconName } from "./components/Icon.svelte";
  import Mark from "./components/Mark.svelte";
  import Home from "./routes/Home.svelte";
  import History from "./routes/History.svelte";
  import Notes from "./routes/Notes.svelte";
  import Dictionary from "./routes/Dictionary.svelte";
  import Snippets from "./routes/Snippets.svelte";
  import Styles from "./routes/Styles.svelte";
  import Rewrite from "./routes/Rewrite.svelte";
  import Settings from "./routes/Settings.svelte";
  import Onboarding from "./routes/Onboarding.svelte";
  import SignIn from "./routes/SignIn.svelte";
  import StylePopups from "./components/StylePopups.svelte";
  import WritingTabs from "./components/WritingTabs.svelte";
  import WhatsNewTour from "./components/WhatsNewTour.svelte";
  import { releases, type Release } from "./lib/whatsnew";

  type Item = { id: Route; label: string; icon: IconName; key: string };
  const items: Item[] = [
    { id: "home", label: "Home", icon: "home", key: "1" },
    { id: "history", label: "History", icon: "history", key: "2" },
    { id: "notes", label: "Notes", icon: "notes", key: "3" },
    // Dictionary, Snippets and Styles: one place for "write it my way".
    { id: "dictionary", label: "Personalise", icon: "sliders", key: "4" },
    { id: "rewrite", label: "Rewrite", icon: "edit", key: "5" },
  ];
  const writing = $derived(app.route === "dictionary" || app.route === "snippets" || app.route === "styles");

  const SIDEBAR = "hams.sidebar";
  let hidden = $state(readHidden());
  function readHidden() {
    try {
      return localStorage.getItem(SIDEBAR) === "hidden";
    } catch {
      return false;
    }
  }
  // While hidden, resting the mouse on the left edge brings it out; leaving puts it back.
  let peeking = $state(false);
  let leaving: ReturnType<typeof setTimeout> | undefined;
  function peek() {
    clearTimeout(leaving);
    peeking = true;
  }
  function unpeek() {
    clearTimeout(leaving);
    // A little grace, so a mouse that strays past the edge doesn't snap it shut.
    leaving = setTimeout(() => (peeking = false), 250);
  }

  // The tour, opened again from the sidebar.
  const tour = releases[0];
  let replay = $state<Release | null>(null);

  function toggleSidebar() {
    clearTimeout(leaving);
    peeking = false;
    hidden = !hidden;
    try {
      localStorage.setItem(SIDEBAR, hidden ? "hidden" : "shown");
    } catch {
      // Private window: it just opens shown next time.
    }
  }

  function go(id: Route) {
    if (id === "dictionary") app.openWriting();
    else app.route = id;
  }

  const mod = $derived(app.platform === "macos" ? "⌘" : "Ctrl+");
  function keydown(event: KeyboardEvent) {
    const held = app.platform === "macos" ? event.metaKey : event.ctrlKey;
    if (!held || event.altKey || event.shiftKey || showSignIn || showOnboarding) return;
    const item = items.find((i) => i.key === event.key);
    if (item) go(item.id);
    else if (event.key === "\\") toggleSidebar();
    else if (event.key === ",") app.route = "settings";
    else if (event.key === "f") app.searchHistory();
    else return;
    event.preventDefault();
  }

  onMount(() => {
    app.init();
    // Browser preview (vite dev without Tauri): open a screen from the URL, e.g. main.html#notes.
    // A Settings view opens as main.html#settings/speech.
    const [route, area] = location.hash.slice(1).split("/") as [Route, SettingsArea | undefined];
    if (!inTauri && route) app.route = route;
    if (!inTauri && area) app.settingsArea = area;
  });

  // A ticking clock, only while recording, for the status line's timer.
  let now = $state(Date.now());
  $effect(() => {
    if (app.status.phase !== "recording") return;
    const timer = setInterval(() => (now = Date.now()), 500);
    return () => clearInterval(timer);
  });

  const showSignIn = $derived(app.accountKnown && app.account === null);
  const showOnboarding = $derived(app.settings !== null && !app.settings.onboarding_done);
  const phase = $derived(app.status.phase);
  const statusText = $derived(
    phase === "recording"
      ? app.status.kind === "note" ? (app.status.meeting ? "Recording a meeting" : "Recording a note") : "Listening"
      : ["transcribing", "polishing", "delivering"].includes(phase)
        ? "Writing…"
        : phase === "error"
          ? "Something went wrong"
          : "Ready",
  );
</script>

<svelte:window onkeydown={keydown} />

{#if !app.accountKnown}
  <!-- A blank window for the moment it takes to know who is signed in. -->
{:else if showSignIn}
  <SignIn />
  {#if app.toast}
    <div class="toast-lane alone"><div class="toast {app.toast.kind}" role="status">{app.toast.text}</div></div>
  {/if}
{:else if showOnboarding}
  <!-- Setup has the whole window: a sidebar that can't be used yet would only confuse. -->
  <Onboarding />
  {#if app.toast}
    <div class="toast-lane alone"><div class="toast {app.toast.kind}" role="status">{app.toast.text}</div></div>
  {/if}
{:else}
<div class="shell" class:collapsed={hidden} data-platform={app.platform}>
  {#if hidden}
    <div class="titlebar" data-tauri-drag-region></div>
    <div class="edge" onpointerenter={peek} onpointerleave={unpeek} aria-hidden="true"></div>
  {/if}
  <aside class:peeking={hidden && peeking} inert={hidden && !peeking} onpointerenter={() => hidden && peek()} onpointerleave={() => hidden && unpeek()}>
    <div class="side">
      <div class="drag" data-tauri-drag-region>
        <button class="ghost fold" onclick={toggleSidebar} title="{hidden ? "Keep sidebar open" : "Hide sidebar"} ({mod}\\)" aria-label={hidden ? "Keep sidebar open" : "Hide sidebar"}><Icon name="sidebar" /></button>
      </div>
      <div class="brand" data-tauri-drag-region>
        <Mark size={18} />
        <span>Hams</span>
      </div>
      <button class="search" onclick={() => app.searchHistory()}>
        <Icon name="search" size={14} />
        <span class="grow">Search</span>
        <span class="key">{mod}F</span>
      </button>
      <nav aria-label="Main">
        {#each items as item (item.id)}
          {@const active = item.id === "dictionary" ? writing : app.route === item.id}
          <button class:active onclick={() => go(item.id)} aria-current={active ? "page" : undefined}>
            <Icon name={item.icon} />
            <span class="grow">{item.label}</span>
            {#if item.id === "notes" && phase === "recording" && app.status.kind === "note"}<span class="live-dot" title="Recording"></span>{/if}
            {#if item.id === "dictionary" && app.pendingSuggestions}<span class="count num" title="{app.pendingSuggestions} suggestions to review">{app.pendingSuggestions}</span>{:else}<span class="key">{mod}{item.key}</span>{/if}
          </button>
        {/each}
      </nav>

      <div class="foot">
        {#if app.update}
          <div class="update" role="status">
            <span><strong>Update ready</strong><span class="small muted">Hams {app.update.version}</span></span>
            {#if app.updateProgress !== undefined}
              <progress max="1" value={app.updateProgress ?? undefined} aria-label="Installing update"></progress>
            {:else}
              <button class="small primary" onclick={() => app.installUpdate()}>Install</button>
            {/if}
          </div>
        {/if}
        <button onclick={() => (replay = tour)}>
          <Icon name="rewrite" />
          <span class="grow">What's new</span>
        </button>
        <button class:active={app.route === "settings"} onclick={() => (app.route = "settings")} aria-current={app.route === "settings" ? "page" : undefined}>
          <Icon name="settings" />
          <span class="grow">Settings</span>
          <span class="key">{mod},</span>
        </button>
        <div class="state" title="Dictation status" aria-live="polite">
          <span class="dot {phase}"></span>
          <span class="grow">{statusText}</span>
          {#if phase === "recording" && app.status.started_at}<span class="num">{duration(Math.max(0, now - app.status.started_at))}</span>{/if}
          {#if phase === "idle" && app.settings}<kbd>{shortcutLabel(app.settings.dictate_shortcut, app.platform)}</kbd>{/if}
        </div>
      </div>
    </div>
  </aside>

  <main>
    <div class="drag top" data-tauri-drag-region></div>
    {#if hidden}
      <button class="ghost unfold" onclick={toggleSidebar} title="Show sidebar ({mod}\\)" aria-label="Show sidebar"><Icon name="sidebar" /></button>
    {/if}
    {#key writing ? "writing" : app.route}
      <div class="view">
        {#if writing}<WritingTabs />{/if}
        {#if app.route === "home"}
          <Home />
        {:else if app.route === "history"}
          <History />
        {:else if app.route === "notes"}
          <Notes />
        {:else if app.route === "dictionary"}
          <Dictionary />
        {:else if app.route === "snippets"}
          <Snippets />
        {:else if app.route === "styles"}
          <Styles />
        {:else if app.route === "rewrite"}
          <Rewrite />
        {:else}
          <Settings />
        {/if}
      </div>
    {/key}
  </main>

  {#if replay}
    <WhatsNewTour release={replay} onclose={() => (replay = null)} />
  {:else if app.whatsNew}
    <WhatsNewTour release={app.whatsNew} onclose={() => app.dismissWhatsNew()} />
  {:else}
    <StylePopups inApp={app.account !== null} />
  {/if}

  {#if app.toast}
    <div class="toast-lane"><div class="toast {app.toast.kind}" role="status">{app.toast.text}</div></div>
  {/if}
</div>
{/if}

<style>
  .shell { --sidebar: 220px; display: grid; grid-template-columns: var(--sidebar) minmax(0, 1fr); height: 100vh; transition: grid-template-columns 220ms cubic-bezier(0.3, 0.7, 0.2, 1); }
  .shell.collapsed { --sidebar: 0px; }
  aside { grid-column: 1; grid-row: 1; min-width: 0; min-height: 0; overflow: hidden; }
  /* Hidden: it floats over the page instead of taking a column. */
  .collapsed aside {
    position: fixed; inset: 8px auto 8px 8px; width: 222px; z-index: 40; background: var(--ground);
    border: 1px solid var(--border); border-radius: 16px; transform: translateX(calc(-100% - 12px));
    transition: transform 260ms cubic-bezier(0.25, 1.15, 0.4, 1), box-shadow 200ms;
  }
  .collapsed aside.peeking { transform: none; box-shadow: 0 12px 36px rgb(0 0 0 / 0.28); }
  .edge { position: fixed; left: 0; top: 44px; bottom: 0; width: 14px; z-index: 35; }
  .titlebar { position: fixed; top: 0; left: 0; right: 0; height: 44px; z-index: 20; background: var(--surface); }
  /* Keeps its width while the column closes, so nothing inside squashes. */
  .side { width: 220px; height: 100%; display: flex; flex-direction: column; padding: 0 10px 12px; }
  .drag { height: 40px; flex: none; display: flex; align-items: center; justify-content: flex-end; }
  main .drag.top { position: sticky; top: 0; height: 0; }
  .fold, .unfold { width: 30px; height: 28px; padding: 0; }
  .unfold { position: fixed; top: 8px; left: 12px; z-index: 30; }
  [data-platform="macos"] .unfold { left: 80px; }
  .brand { display: flex; align-items: center; gap: 8px; font-weight: 600; font-size: 16px; letter-spacing: -0.01em; padding: 0 10px 14px; }
  .search { justify-content: flex-start; gap: 8px; margin-bottom: 14px; padding: 0 10px; font-weight: 400; color: var(--muted); border-color: var(--border); text-align: left; }
  nav { display: flex; flex-direction: column; gap: 2px; }
  nav button, .foot > button {
    height: 32px; justify-content: flex-start; gap: 10px; text-align: left;
    border: none; background: transparent; padding: 0 10px;
    font-size: 14px; font-weight: 400; color: var(--text);
  }
  nav button :global(.icon), .foot > button :global(.icon) { color: var(--muted); }
  nav button:hover:not(.active), .foot > button:hover:not(.active) { background: color-mix(in srgb, var(--active) 60%, transparent); }
  nav button.active, .foot > button.active { background: var(--active); font-weight: 500; }
  nav button.active :global(.icon), .foot > button.active :global(.icon) { color: var(--text); }
  .key { font-size: 12px; color: var(--faint); font-weight: 400; }
  nav .key, .foot .key { opacity: 0; transition: opacity 140ms; }
  .side:hover .key { opacity: 1; }
  .search .key { opacity: 1; }
  nav .count { font-size: 12px; color: var(--muted); min-width: 20px; height: 18px; padding: 0 6px; border-radius: 999px; background: var(--pill-neutral-bg); display: inline-flex; align-items: center; justify-content: center; }
  .foot { margin-top: auto; display: flex; flex-direction: column; gap: 6px; }
  .update { display: flex; align-items: center; justify-content: space-between; gap: 8px; margin: 0 2px 4px; padding: 10px 10px 10px 12px; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface); font-size: 13px; }
  .update strong { display: block; font-weight: 600; }
  .update .small { display: block; }
  .update progress { width: 56px; }
  .state { display: flex; align-items: center; gap: 8px; padding: 10px 10px 2px; font-size: 12px; color: var(--muted); border-top: 1px solid var(--border); }
  .state kbd { height: 20px; font-size: 12px; }
  .dot { width: 7px; height: 7px; border-radius: 50%; background: var(--data); flex: none; }
  .dot.recording { background: var(--live); animation: pulse 1.2s ease-in-out infinite; }
  .dot.transcribing, .dot.polishing, .dot.delivering { background: var(--faint); animation: pulse 1s ease-in-out infinite; }
  .dot.error { background: var(--negative); }
  main {
    grid-column: 2;
    grid-row: 1;
    position: relative;
    overflow-y: auto; padding: 36px 36px 48px; min-width: 0;
    background: var(--surface);
    border-left: 1px solid var(--border);
    transition: padding-top 220ms;
  }
  /* Below the strip the window is dragged by. */
  .collapsed main { border-left: none; margin-top: 44px; padding-top: 8px; }
  .view { display: flex; flex-direction: column; gap: 24px; animation: arrive 220ms ease-out; }
  @keyframes arrive { from { opacity: 0; transform: translateY(6px); } }
  .toast-lane { position: fixed; bottom: 20px; left: var(--sidebar, 0px); right: 0; display: flex; justify-content: center; pointer-events: none; z-index: 70; }
  .toast-lane.alone { left: 0; }
  .toast {
    pointer-events: auto;
    background: var(--primary); color: var(--primary-ink);
    padding: 9px 16px; border-radius: 8px; font-size: 13px; max-width: 60vw;
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.18);
    animation: rise 160ms ease-out;
  }
  .toast.error { background: var(--negative); color: #fff; }
  @keyframes rise { from { transform: translateY(6px); opacity: 0; } }
</style>
