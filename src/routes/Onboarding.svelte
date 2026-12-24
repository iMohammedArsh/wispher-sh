<script lang="ts">
  import { untrack } from "svelte";
  import { api, errorText, on, type HistoryItem, type ModelStatus } from "../lib/ipc";
  import { app } from "../lib/state.svelte";
  import { shortcutLabel } from "../lib/format";
  import { LANGUAGES, languageName, spokenSettings } from "../lib/languages";
  import HeardWritten from "../components/HeardWritten.svelte";
  import { markAutoEngineSeen, speechReady } from "../lib/speech";

  let step = $state(0);
  let models = $state<ModelStatus[]>([]);
  /** Download progress by model id, 0..1. */
  let progress = $state<Record<string, number>>({});
  let downloading = $state<string | null>(null);
  let downloadError = $state<string | null>(null);
  /** The size the model note recommends: handles accents and mixed speech. */
  const RECOMMENDED = "small-q5_1";

  const s = $derived(app.settings);
  const permissions = $derived(app.permissions);
  // Decided once: answering must not take the step away and shift the ones after it.
  const askUsage = untrack(() => !!app.view?.usage_available && app.settings?.share_usage == null);
  const steps = $derived([
    "Welcome",
    ...(askUsage ? ["Sharing"] : []),
    ...(permissions?.applicable === false ? [] : ["Permissions"]),
    "Speech",
    "Try it",
  ]);
  const cloud = $derived(s?.speech.engine === "cloud");
  const automatic = $derived(s?.speech.engine === "auto");
  const ready = $derived(speechReady(s, models));
  function chooseEngine(engine: "local" | "cloud" | "auto") {
    if (!s) return;
    // Picking Hams cloud makes the download pointless: stop it quietly.
    if (engine === "cloud" && downloading) {
      quiet = true;
      void api.cancelModelDownload(downloading).catch(() => {});
    }
    void app.save({ speech: { ...s.speech, engine } });
  }
  const current = $derived(steps[step]);
  const chosen = $derived(models.find((m) => m.id === s?.model));

  // Which screens people reach, so we can see where setup loses them. Sent only after a yes.
  const STEP_NAMES: Record<string, string> = { Permissions: "permissions", Speech: "speech", "Try it": "try" };
  $effect(() => {
    const name = STEP_NAMES[current];
    if (name) void api.setupStep(name).catch(() => {});
  });
  async function answerUsage(share: boolean) {
    if (await app.save({ share_usage: share })) step++;
  }

  // The test dictation: the first one made after reaching the last step.
  let tryFrom = 0;
  let attempt = $state.raw<HistoryItem | null>(null);
  $effect(() => {
    if (current !== "Try it") return;
    if (!tryFrom) tryFrom = Date.now();
    void app.dataVersion;
    void app.status.phase;
    api.historyRecent(1).then(([item]) => { if (item && item.created_at >= tryFrom - 1000) attempt = item; }).catch(() => {});
  });

  $effect(() => {
    api.models().then((m) => (models = m)).catch(() => {});
    const off = on<{ id: string; progress: number }>("model-progress", (p) => (progress = { ...progress, [p.id]: p.progress }));
    // Granting a permission happens in System Settings: keep looking, and the
    // store re-arms the shortcut the moment Accessibility is allowed.
    const poll = setInterval(() => void app.refreshPermissions(), 1500);
    void app.refreshPermissions();
    return () => {
      clearInterval(poll);
      void off.then((f) => f());
    };
  });

  /** Set when Hams itself stops a download (the person chose Hams cloud): no error to show. */
  let quiet = false;
  async function download() {
    if (!s) return;
    const id = s.model;
    downloading = id;
    downloadError = null;
    progress = { ...progress, [id]: progress[id] ?? 0 };
    try {
      await api.downloadModel(id);
      models = await api.models();
    } catch (error) {
      if (!quiet) downloadError = errorText(error);
    } finally {
      quiet = false;
      downloading = null;
    }
  }

  // Start the download the moment Hams opens, so the model is usually there by the time
  // the permissions are done. Only for "on this computer", only once: if it fails the
  // person sees the error and a Try again button instead of a silent retry loop.
  let autoStarted = false;
  $effect(() => {
    if (autoStarted || !s || models.length === 0) return;
    if (s.speech.engine !== "local" && s.speech.engine !== "auto") return;
    const model = models.find((m) => m.id === s.model);
    if (!model || model.installed) return;
    autoStarted = true;
    void untrack(download);
  });

  // Automatic is picked for a new person on the Speech step, where it says what it sends.
  // Only there, so it is never on before they have seen it.
  let preselected = false;
  $effect(() => {
    if (preselected || current !== "Speech" || !s || s.onboarding_done) return;
    preselected = true;
    if (untrack(() => s.speech.engine) === "local") untrack(() => chooseEngine("auto"));
  });

  /** Languages ticked on the Languages step, main language first. */
  let spoken = $state<string[] | null>(null);
  const picked = $derived(spoken ?? (s ? (s.language === "auto" ? s.languages : [s.language]) : []));
  function toggleSpoken(id: string) {
    spoken = picked.includes(id) ? picked.filter((l) => l !== id) : [...picked, id];
  }
  async function saveSpoken() {
    if (spoken && spoken.length > 0) await app.save(spokenSettings(spoken));
    step++;
  }

  const micOk = $derived(permissions?.microphone === "granted" || permissions?.microphone === "unknown");
  const shortcutOk = $derived(permissions?.hotkeys === "active");
  const mac = $derived(app.platform === "macos");

  async function finish() {
    markAutoEngineSeen();
    await app.save({ onboarding_done: true });
    void api.setupStep("done").catch(() => {});
    app.route = "home";
  }
</script>

<div class="wrap">
  <ol class="steps" aria-label="Setup steps">
    {#each steps as name, i}
      <li class:done={i < step} class:active={i === step} aria-current={i === step ? "step" : undefined}>{name}</li>
    {/each}
  </ol>

  <section class="panel stack">
    {#if current === "Welcome"}
      <h1>Write at the speed you talk</h1>
      <p>Hold a shortcut in any app, talk naturally, let go. Hams writes clean text right where your cursor is.</p>
      <div class="example">
        <HeardWritten raw="um so can we uh move the review to thursday" text="So, can we move the review to Thursday?" />
      </div>
      <strong class="models">Which languages do you speak?</strong>
      <p class="small muted">Tick every one you dictate in, not only English. Hams only writes in what you tick, which also stops Malayalam being mistaken for Hindi or Tamil.</p>
      <div class="chips" role="group" aria-label="Languages you speak">
        {#each LANGUAGES as [id, label] (id)}
          {@const on = picked.includes(id)}
          <button class="chip" class:on aria-pressed={on} onclick={() => toggleSpoken(id)}>{label}</button>
        {/each}
      </div>
      {#if picked.length > 1}
        <p class="small muted">When Hams can't tell, it uses {languageName(picked[0])}. You can change this in Settings → Speech.</p>
      {:else if picked.length === 1}
        <p class="small muted">Everything will be written in {languageName(picked[0])}.</p>
      {:else}
        <p class="small muted">With nothing ticked, Hams guesses from every language, which gets similar-sounding ones wrong.</p>
      {/if}
      <p class="small muted">Speech can be recognised on this computer, so it works offline and stays private.{#if downloading} Hams is already getting it ready.{/if}</p>
      <div class="actions"><button class="primary" onclick={saveSpoken}>Get started</button></div>
    {:else if current === "Sharing"}
      <h1>Help improve Hams?</h1>
      <p>Share anonymous counts, so we can see where Hams works and where people get stuck: which setup screen you reach, how often you dictate and in which language, and which features you use.</p>
      <p class="small muted">Never your voice, what you say or type, or your email. You can change this any time in Settings → Your data.</p>
      <div class="actions">
        <button onclick={() => answerUsage(false)}>No thanks</button>
        <button onclick={() => answerUsage(true)}>Share</button>
      </div>
    {:else if current === "Permissions"}
      <h1>{mac ? "Two quick permissions" : "Your microphone"}</h1>
      {#if mac}
      <div class="perm">
        <div class="grow">
          <strong>Accessibility</strong>
          <p class="small muted">Lets Hams see its shortcut and paste text for you.</p>
        </div>
        {#if permissions?.accessibility && shortcutOk}
          <span class="pill ok">Allowed</span>
        {:else if permissions?.accessibility && app.needsRestart}
          <button class="primary" onclick={() => api.restartApp()}>Restart Hams</button>
        {:else if permissions?.accessibility}
          <span class="pill">Starting the shortcut…</span>
        {:else}
          <button class="primary" onclick={() => api.requestAccessibility()}>Allow</button>
        {/if}
      </div>
      {/if}
      <div class="perm">
        <div class="grow">
          <strong>Microphone</strong>
          <p class="small muted">
            {#if permissions?.microphone === "denied"}Microphone access is off for Hams. Turn it on in {app.words.micPath}.
            {:else}Hams only listens while you hold the shortcut.{/if}
          </p>
        </div>
        {#if permissions?.microphone === "granted"}
          <span class="pill ok">Allowed</span>
        {:else if permissions?.microphone === "denied"}
          <button class="primary" onclick={() => api.openPermissionSettings("microphone")}>Open {app.words.settings}</button>
        {:else if permissions?.microphone === "undetermined"}
          <button class="primary" onclick={() => api.requestMicrophone()}>Allow</button>
        {:else}
          <span class="pill">On first use</span>
        {/if}
      </div>
      {#if app.needsRestart}
        <p class="small muted">macOS hasn't applied the Accessibility permission to the running Hams yet. Restarting fixes that.</p>
      {:else if mac && permissions && !permissions.accessibility}
        <p class="small muted">Switch Hams on in System Settings → Privacy &amp; Security → Accessibility. This screen updates by itself.</p>
      {/if}
      <div class="actions">
        <button class="ghost" onclick={() => step++}>Skip for now</button>
        <button class="primary" disabled={(mac && !permissions?.accessibility) || !micOk} onclick={() => step++}>Continue</button>
      </div>
    {:else if current === "Speech"}
      <h1>Choose how to start</h1>
      <p class="muted">You can change this later in Settings → Speech.</p>
      <div class="stack" role="radiogroup" aria-label="Where speech becomes text">
        <label class="perm pick" class:picked={automatic}>
          <input type="radio" name="engine" checked={automatic} onchange={() => chooseEngine("auto")} />
          <span class="grow">
            <strong>Automatic</strong> <span class="small muted">· Recommended</span>
            <span class="small muted block">Written on this computer once the model below is downloaded. Until then, or for a language it can't write, the recording is sent to Hams' server and isn't saved there.</span>
          </span>
        </label>
        <label class="perm pick" class:picked={!cloud && !automatic}>
          <input type="radio" name="engine" checked={!cloud && !automatic} onchange={() => chooseEngine("local")} />
          <span class="grow">
            <strong>On this computer</strong>
            <span class="small muted block">One download. Works offline, and your voice never leaves this computer.</span>
          </span>
        </label>
        <label class="perm pick" class:picked={cloud}>
          <input type="radio" name="engine" checked={cloud} onchange={() => chooseEngine("cloud")} />
          <span class="grow">
            <strong>Hams cloud</strong>
            <span class="small muted block">Nothing to download. Each recording is sent to Hams' server to be written and isn't saved there. Needs internet.</span>
          </span>
        </label>
      </div>
      {#if !cloud}
      <strong class="models">Speech model to download</strong>
      <div class="stack" role="radiogroup" aria-label="Speech model">
        {#each models as m (m.id)}
          <label class="perm pick" class:picked={m.id === s?.model}>
            <input type="radio" name="model" checked={m.id === s?.model} disabled={downloading !== null} onchange={() => app.save({ model: m.id })} />
            <span class="grow">
              <strong>{m.label}</strong> <span class="small muted">· {m.size_mb} MB{m.id === RECOMMENDED ? " · Recommended" : ""}</span>
              <span class="small muted block">{m.note}</span>
            </span>
            {#if m.installed}<span class="pill ok">Ready</span>{/if}
          </label>
        {/each}
      </div>
      {#if chosen && !chosen.installed}
        <div class="download">
          {#if downloading}
            <progress max="1" value={progress[downloading] ?? 0} aria-label="Downloading the speech model"></progress>
            <span class="small muted num">{Math.round((progress[downloading] ?? 0) * 100)}% of {chosen.size_mb} MB</span>
            <button onclick={() => api.cancelModelDownload(downloading!)}>Cancel</button>
          {:else}
            <button class="primary" onclick={download}>{downloadError ? "Try again" : `Download ${chosen.size_mb} MB`}</button>
            {#if downloadError}
              <span class="small error">{downloadError} Hams continues where it stopped.</span>
            {:else if progress[chosen.id]}
              <span class="small muted">Stopped at {Math.round(progress[chosen.id] * 100)}%. Hams continues where it stopped.</span>
            {/if}
          {/if}
        </div>
      {/if}
      {/if}
      {#if downloading}
        <p class="small muted">You can carry on: the download keeps going and the last screen waits for it.</p>
      {/if}
      <div class="actions">
        <button class="ghost" onclick={() => step--}>Back</button>
        <button class="primary" disabled={!cloud && !chosen?.installed && downloading === null} onclick={() => step++}>Continue</button>
      </div>
    {:else if s}
      <h1>Try it</h1>
      <p>Hold <kbd>{shortcutLabel(s.dictate_shortcut, app.platform)}</kbd>, say a sentence, and let go.</p>
      <div class="try" class:live={app.status.phase === "recording"} class:result={attempt && app.status.phase === "idle"} aria-live="polite">
        {#if app.status.phase === "recording"}
          <span class="listening"><span class="live-dot"></span>Listening…</span>
        {:else if ["transcribing", "polishing", "delivering"].includes(app.status.phase)}
          <span class="muted">Writing…</span>
        {:else if app.status.phase === "error"}
          <span class="error">{app.status.message}</span>
        {:else if attempt}
          <HeardWritten raw={attempt.raw} text={attempt.text} summary />
        {:else}
          <span class="muted">What Hams heard, and what it wrote, will appear here.</span>
        {/if}
      </div>
      <p class="small muted">In other apps the text is pasted at your cursor. Here it's just shown.</p>
      {#if s.double_tap_lock}
        <p class="small muted">Long thought? Press it twice quickly and let go: Hams keeps listening until you press it again. You can change the key in Settings.</p>
      {/if}
      {#if !ready && downloading}
        <div class="download" aria-live="polite">
          <progress max="1" value={progress[downloading] ?? 0} aria-label="Getting the speech model ready"></progress>
          <span class="small muted num">Getting speech ready: {Math.round((progress[downloading] ?? 0) * 100)}%. You can try it as soon as this is done.</span>
        </div>
      {:else if !ready}
        <div class="notice">
          <span class="grow">{downloadError ?? "The speech model isn't downloaded yet, so there's nothing to hear you with."}</span>
          <button onclick={() => (step = steps.indexOf("Speech"))}>Set it up</button>
        </div>
      {/if}
      {#if permissions?.applicable && !shortcutOk}
        <div class="notice bad">
          <span class="grow">The shortcut isn't running yet{permissions.accessibility ? "." : ", because Hams doesn't have Accessibility access."}</span>
          {#if app.needsRestart}
            <button onclick={() => api.restartApp()}>Restart Hams</button>
          {:else if !permissions.accessibility}
            <button onclick={() => api.openPermissionSettings("accessibility")}>Open {app.words.settings}</button>
          {/if}
        </div>
      {/if}
      <div class="talk">
        {#if app.status.phase === "recording"}
          <button class="primary" onclick={() => api.stop()}>Finish</button>
          <button onclick={() => api.cancel()}>Cancel</button>
        {:else}
          <button onclick={() => api.toggle()} disabled={app.status.phase !== "idle" && app.status.phase !== "done" && app.status.phase !== "error"}>Or click here to talk</button>
          <span class="small muted">Handy if the shortcut isn't working yet.</span>
        {/if}
      </div>
      <div class="actions">
        <button class="ghost" onclick={() => step--}>Back</button>
        <button class="primary" onclick={finish}>Finish</button>
      </div>
    {/if}
  </section>
</div>

<style>
  .wrap { max-width: 560px; margin: 8px auto 0; display: flex; flex-direction: column; gap: 18px; }
  .steps { display: grid; grid-template-columns: repeat(auto-fit, minmax(0, 1fr)); gap: 6px; list-style: none; padding: 0; margin: 0; }
  .steps li { font-size: 12px; color: var(--muted); padding-top: 8px; position: relative; }
  .steps li::before { content: ""; position: absolute; inset: 0 0 auto; height: 3px; border-radius: 2px; background: var(--rule); }
  .steps li.done::before, .steps li.active::before { background: var(--data); }
  .steps li.active { color: var(--text); font-weight: 500; }
  .panel { padding: 28px; gap: 16px; }
  .panel :global(h1) { font-size: 22px; }
  .perm { display: flex; align-items: center; gap: 12px; padding: 12px 14px; background: var(--raised); border-radius: var(--radius-card); }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 8px; }
  .try { min-height: 84px; border: 1px dashed var(--control); border-radius: var(--radius-card); padding: 16px; display: grid; place-items: center; text-align: center; font-size: 16px; }
  .try.live { border-color: var(--live); }
  .try.result { display: block; text-align: left; border-style: solid; border-color: var(--border); }
  .listening { display: inline-flex; align-items: center; gap: 8px; }
  .example { padding: 16px; background: var(--raised); border-radius: var(--radius-card); }
  .error { color: var(--negative); }
  .talk { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  progress { flex: 1; min-width: 120px; max-width: 240px; }
  .pick { cursor: pointer; border: 1px solid transparent; }
  .pick.picked { border-color: var(--control); background: var(--surface); }
  .pick input { accent-color: var(--primary); margin: 0; }
  .download { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  .block { display: block; }
  .models { margin-top: 8px; font-weight: 600; }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; }
  .chip { height: 28px; padding: 0 12px; border-radius: 999px; font-size: 13px; font-weight: 400; color: var(--muted); border-color: var(--border); }
  .chip.on { background: var(--active); border-color: var(--active); color: var(--text); font-weight: 500; }
</style>
