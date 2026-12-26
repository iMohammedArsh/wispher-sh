<script lang="ts">
  import { unprotected } from "../lib/address";
  // Settings: one view per area, picked from the list on the left. Every control saves itself.
  import { speechReady } from "../lib/speech";
  import { api, errorText, on, type AiProvider, type DeliveryMode, type ModelProgress, type ModelStatus, type RestyleResult, type SpeechProbe, type SpeechStatus } from "../lib/ipc";
  import { app, type SettingsArea } from "../lib/state.svelte";
  import { shortcutLabel } from "../lib/format";
  import { LANGUAGES, languageName } from "../lib/languages";
  import AccountSettings from "./AccountSettings.svelte";
  import ConfirmButton from "../components/ConfirmButton.svelte";
  import HeardWritten from "../components/HeardWritten.svelte";
  import UsageMeter from "../components/UsageMeter.svelte";
  import ShortcutPicker from "../components/ShortcutPicker.svelte";
  import Icon from "../components/Icon.svelte";

  let models = $state.raw<ModelStatus[]>([]);
  let progress = $state<Record<string, number>>({});
  let microphones = $state.raw<string[]>([]);
  const permissions = $derived(app.permissions);
  let apiKey = $state("");
  let speechToken = $state("");
  let speechUrl = $state("");
  let speechStatus = $state<SpeechStatus>({ has_token: false, fallback_note: null });
  let probe = $state<{ ok: true; result: SpeechProbe } | { ok: false; text: string } | null>(null);
  let probing = $state(false);
  let defaultModel = $state("");
  let trial = $state<{ ok: true; result: RestyleResult } | { ok: false; text: string } | null>(null);
  let trying = $state(false);
  let openAtLogin = $state(false);
  let version = $state("");
  let rulesVersion = $state(0);
  let checking = $state(false);
  let checkedAt = $state<number | null>(null);

  const s = $derived(app.settings);
  const mac = $derived(app.platform === "macos");
  const key = (v: string) => shortcutLabel(v, app.platform);

  $effect(() => {
    api.models().then((m) => (models = m)).catch(() => {});
    api.microphones().then((m) => (microphones = m)).catch(() => {});
    void app.refreshPermissions();
    api.autostartEnabled().then((v) => (openAtLogin = v)).catch(() => {});
    api.appVersion().then((v) => (version = v)).catch(() => {});
    api.rulesVersion().then((v) => (rulesVersion = v)).catch(() => {});
    const off = on<ModelProgress>("model-progress", (p) => (progress = { ...progress, [p.id]: p.progress ?? 0 }));
    return () => void off.then((f) => f());
  });

  $effect(() => {
    if (s) speechUrl = s.speech.remote_url;
  });

  $effect(() => {
    api.speechStatus().then((v) => (speechStatus = v)).catch(() => {});
  });

  $effect(() => {
    const provider = s?.ai.provider;
    if (provider) api.defaultAiModel(provider).then((m) => (defaultModel = m)).catch(() => {});
  });

  const areas = $derived(
    (
      [
        { id: "account", label: "Account", sub: "Who is signed in, on which devices, and what we email you." },
        { id: "general", label: "General", sub: "How Hams starts and where it lives." },
        { id: "shortcuts", label: "Shortcuts", sub: "The keys you hold to talk." },
        { id: "speech", label: "Speech", sub: "Where your voice is turned into text. On this computer, it works offline and your voice never leaves it." },
        { id: "output", label: "Output", sub: "What happens to the text once it's written." },
        { id: "ai", label: "AI polish", sub: "Optional. Fixes grammar, follows each app's style, edits selected text and summarises notes. Only text is sent, never audio." },
        { id: "learning", label: "Learning", sub: "Hams learns your words from corrections. It only suggests; you approve each one in Dictionary." },
        { id: "privacy", label: "Your data", sub: "How long History is kept, a copy of what Hams holds, and deleting it all. What you dictate is kept on this computer only." },
        { id: "updates", label: "Updates", sub: "New versions are signed, and Hams checks the signature before installing anything." },
        { id: "health", label: "Health", sub: "Whether everything Hams needs is working, with a fix for each thing that isn't." },
      ] satisfies { id: SettingsArea; label: string; sub: string }[]
    ),
  );
  const area = $derived(areas.find((a) => a.id === app.settingsArea) ?? areas.find((a) => a.id === "general")!);

  // Health: one row per thing Hams needs, each with its fix.
  const modelReady = $derived(speechReady(s, models));
  const accessOk = $derived(!permissions?.applicable || permissions.accessibility);
  const micState = $derived(permissions?.microphone ?? "unknown");
  const shortcutRunning = $derived(permissions?.hotkeys === "active" || permissions === null);
  const needsAttention = $derived(!accessOk || micState === "denied" || !shortcutRunning || !modelReady);
  let testingAi = $state(false);
  // An English-only model can't write another language, so say so where it's chosen.
  const englishOnlyMismatch = $derived.by(() => {
    if (!s || models.find((m) => m.id === s.model)?.multilingual !== false) return false;
    return s.language === "auto" ? s.languages.some((l) => l !== "en") : s.language !== "en";
  });

  // Ollama: ask what's installed, so a wrong or missing model shows up here and not as a failed dictation.
  let ollama = $state<{ models: string[] } | { error: string } | null>(null);
  async function checkOllama() {
    ollama = null;
    try {
      ollama = { models: await api.ollamaModels() };
    } catch (error) {
      ollama = { error: errorText(error) };
    }
  }
  $effect(() => {
    if (app.settingsArea === "ai" && s?.ai.provider === "ollama") void checkOllama();
  });
  const ollamaModel = $derived(s?.ai.model.trim() || defaultModel);
  // `llama3.2` matches an installed `llama3.2:latest`.
  const ollamaHas = (models: string[], name: string) => models.some((m) => m === name || m.split(":")[0] === name);

  async function testAi() {
    testingAi = true;
    try {
      await api.testAi();
      app.notify("AI polish works");
    } catch (error) {
      app.notify(errorText(error), "error");
    } finally {
      testingAi = false;
    }
  }

  async function exportCopy(json: boolean) {
    await app.run(async () => void (await api.exportData(json)), "Saved to Downloads");
  }

  async function eraseAll() {
    await app.run(() => api.eraseEverything(), `Everything on this ${app.words.computer} was deleted`);
    models = await api.models().catch(() => models);
  }

  async function copyReport() {
    await app.run(async () => api.copy(await api.diagnosticReport()), "Copied. Paste it into your bug report.");
  }

  const providers: { id: AiProvider; label: string; key: boolean }[] = [
    { id: "off", label: "Off (local only)", key: false },
    { id: "gemini", label: "Google Gemini", key: true },
    { id: "open_ai", label: "OpenAI", key: true },
    { id: "anthropic", label: "Anthropic Claude", key: true },
    { id: "groq", label: "Groq (very fast)", key: true },
    { id: "open_router", label: "OpenRouter", key: true },
    { id: "ollama", label: "Ollama (on this computer)", key: false },
    { id: "custom", label: "Custom OpenAI-compatible", key: true },
  ];
  const languages: [string, string][] = [["auto", "Detect automatically"], ...LANGUAGES];
  /** Tick or untick a language detection may choose; the first one stays the main language. */
  function toggleLanguage(id: string) {
    const current = s?.languages ?? [];
    app.save({ languages: current.includes(id) ? current.filter((l) => l !== id) : [...current, id] });
  }
  function setMainLanguage(id: string) {
    const current = s?.languages ?? [];
    app.save({ languages: [id, ...current.filter((l) => l !== id)] });
  }
  // Each delivery mode, and what's true once a dictation has been delivered.
  const deliveries: { id: DeliveryMode; label: string; pasted: boolean; clipboard: string }[] = [
    { id: "paste_restore", label: "Paste, keep my clipboard", pasted: true, clipboard: "What you had copied before" },
    { id: "paste", label: "Paste and keep it copied", pasted: true, clipboard: "The dictation, to paste again" },
    { id: "copy_only", label: "Copy only", pasted: false, clipboard: "The dictation, for you to paste" },
  ];
  const delivery = $derived(deliveries.find((d) => d.id === s?.delivery) ?? deliveries[0]);

  const SAMPLE = "um so i think we should uh move the review to thursday if that works for everyone";

  const providerInfo = $derived(providers.find((p) => p.id === s?.ai.provider));

  // Three ways to run polish: not at all, on Hams' server, or with a provider the person picks.
  // The provider they last used comes back when they switch from Hams cloud to their own.
  type AiChoice = "off" | "hams" | "own";
  let ownProvider = $state<AiProvider>("gemini");
  $effect(() => {
    const p = s?.ai.provider;
    if (p && p !== "off" && p !== "hams") ownProvider = p;
  });
  const aiChoice = $derived<AiChoice>(!s || s.ai.provider === "off" ? "off" : s.ai.provider === "hams" ? "hams" : "own");
  function chooseAi(choice: AiChoice) {
    if (!s) return;
    trial = null;
    const provider: AiProvider = choice === "off" ? "off" : choice === "hams" ? "hams" : ownProvider;
    app.save({ ai: { ...s.ai, provider, model: "" } });
  }

  async function toggleAutostart(enabled: boolean) {
    await app.run(() => api.setAutostart(enabled), enabled ? "Hams will open at login" : "Hams won’t open at login");
    openAtLogin = await api.autostartEnabled().catch(() => enabled);
  }

  async function download(id: string) {
    progress = { ...progress, [id]: 0 };
    try {
      await api.downloadModel(id);
      models = await api.models();
      app.notify("Model ready");
    } catch (error) {
      app.notify(errorText(error), "error");
    } finally {
      const { [id]: _, ...rest } = progress;
      progress = rest;
    }
  }

  async function remove(id: string) {
    await app.run(() => api.deleteModel(id), "Model deleted");
    models = await api.models();
  }

  async function saveKey() {
    if (!s) return;
    await app.run(() => api.setApiKey(s.ai.provider, apiKey), apiKey ? `Key saved to ${app.words.secrets}` : "Key removed");
    apiKey = "";
    await app.reloadSettings();
  }

  const remote = $derived(s?.speech.engine === "remote");
  const cloud = $derived(s?.speech.engine === "cloud");
  const automatic = $derived(s?.speech.engine === "auto");

  async function saveSpeechAddress() {
    if (!s) return;
    probe = null;
    // Saved as typed: validation (https, no password) happens in Rust and the reason is shown.
    await app.save({ speech: { ...s.speech, remote_url: speechUrl.trim() } });
  }

  async function saveSpeechToken() {
    await app.run(() => api.setSpeechToken(speechToken), speechToken ? `Token saved to ${app.words.secrets}` : "Token removed");
    speechToken = "";
    speechStatus = await api.speechStatus();
  }

  async function testSpeechServer() {
    if (!s) return;
    probing = true;
    probe = null;
    try {
      probe = { ok: true, result: await api.testSpeechServer(speechUrl.trim(), s.speech.remote_model, speechToken || null) };
    } catch (error) {
      probe = { ok: false, text: errorText(error) };
    } finally {
      probing = false;
    }
  }

  async function tryPolish() {
    trying = true;
    trial = null;
    try {
      trial = { ok: true, result: await api.styleTry("default", SAMPLE) };
    } catch (error) {
      trial = { ok: false, text: errorText(error) };
    } finally {
      trying = false;
    }
  }

  async function checkForUpdate() {
    checking = true;
    try {
      app.update = await api.updateCheck();
      checkedAt = Date.now();
    } catch (error) {
      app.notify(errorText(error), "error");
    } finally {
      checking = false;
    }
  }
</script>

{#snippet toggle(title: string, detail: string, checked: boolean, onchange: (on: boolean) => void, disabled = false)}
  <label class="switch-row">
    <span class="text"><strong>{title}</strong><span>{detail}</span></span>
    <input class="switch" type="checkbox" role="switch" {checked} {disabled} onchange={(e) => onchange(e.currentTarget.checked)} />
  </label>
{/snippet}

{#if s}
  <div class="settings">
    <nav class="areas" aria-label="Settings">
      <p class="areas-title">Settings</p>
      {#each areas as a (a.id)}
        <button class:active={a.id === area.id} aria-current={a.id === area.id ? "page" : undefined} onclick={() => (app.settingsArea = a.id)}>
          {a.label}
          {#if a.id === "updates" && app.update}<span class="dot" title="Update ready"></span>{/if}
          {#if a.id === "health" && needsAttention}<span class="dot warn" title="Needs attention"></span>{/if}
        </button>
      {/each}
    </nav>

    <div class="page view">
      <header class="title-row">
        <div>
          <h1>{area.label}</h1>
          <p class="sub">{area.sub}</p>
        </div>
      </header>

      {#if area.id === "account"}
        <AccountSettings />

      {:else if area.id === "general"}
        <div class="panel">
          {@render toggle("Open Hams at login", `Starts quietly in the ${app.words.tray}, ready for your shortcut.`, openAtLogin, toggleAutostart)}
          {@render toggle("Sounds", "A soft sound when Hams starts and stops listening.", s.sounds, (v) => app.save({ sounds: v }))}
          <div class="switch-row">
            <span class="text"><strong>Closing the window</strong><span>Keeps Hams running in the {app.words.tray}. Quit from the {app.words.tray} icon.</span></span>
          </div>
        </div>

      {:else if area.id === "shortcuts"}
        <div class="panel flush">
          <ul class="rows keys">
            <li>
              <div class="field">
                <span>Dictate</span>
                <ShortcutPicker label="dictation" value={s.dictate_shortcut} onchange={(v) => app.save({ dictate_shortcut: v })} />
              </div>
              <dl class="does">
                <div><dt>Hold <kbd>{key(s.dictate_shortcut)}</kbd></dt><dd>Talk, let go to paste</dd></div>
                {#if s.double_tap_lock}<div><dt>Double-tap it</dt><dd>Hands-free until you press it again</dd></div>{/if}
                <div><dt><kbd>Esc</kbd></dt><dd>Cancel while recording</dd></div>
              </dl>
            </li>
            <li>
              <div class="field">
                <span>Hands-free key</span>
                <ShortcutPicker label="hands-free" optional value={s.hands_free_shortcut} onchange={(v) => app.save({ hands_free_shortcut: v })} />
              </div>
              <dl class="does">
                <div><dt>Press once</dt><dd>Start talking without holding anything</dd></div>
                <div><dt>Press again</dt><dd>Paste what you said</dd></div>
              </dl>
            </li>
            <li>
              <div class="field">
                <span>Edit selected text</span>
                <ShortcutPicker label="edit selected text" value={s.command_shortcut} onchange={(v) => app.save({ command_shortcut: v })} />
              </div>
              <dl class="does">
                <div><dt>Select, hold <kbd>{key(s.command_shortcut)}</kbd></dt><dd>Say what to change: “make it formal”</dd></div>
                <div><dt>Nothing selected</dt><dd>Say what to write: “reply that I'll be late”</dd></div>
              </dl>
            </li>
            <li>
              <div class="field">
                <span>Meeting or voice note</span>
                <ShortcutPicker label="note" optional value={s.note_shortcut} onchange={(v) => app.save({ note_shortcut: v })} />
              </div>
              <dl class="does">
                <div><dt>Press once</dt><dd>Start a note with your last note settings</dd></div>
                <div><dt>Press again</dt><dd>Finish and save it</dd></div>
              </dl>
            </li>
            <li>
              <div class="field">
                <span>Paste last dictation</span>
                <ShortcutPicker label="paste last" optional value={s.paste_last_shortcut} onchange={(v) => app.save({ paste_last_shortcut: v })} />
              </div>
              <dl class="does">
                <div><dt>{#if s.paste_last_shortcut}Press <kbd>{key(s.paste_last_shortcut)}</kbd>{:else}Off{/if}</dt><dd>Pastes your last dictation again</dd></div>
              </dl>
            </li>
          </ul>
          {#if mac}
            <div class="panel-foot">
              <span class="muted small grow">To use Fn, first set “Press 🌐 key to” to “Do Nothing” in System Settings → Keyboard.</span> <!-- taste-skill-ignore: 🌐 is how macOS names this key setting -->
            </div>
          {/if}
        </div>
        <div class="panel">
          {@render toggle("Double-tap for hands-free", "Tap the dictate shortcut twice to keep recording without holding it.", s.double_tap_lock, (v) => app.save({ double_tap_lock: v }))}
        </div>

      {:else if area.id === "speech"}
        <section aria-labelledby="engine-title">
          <div class="section-head"><h2 id="engine-title">Engine</h2><span class="aside">Where speech becomes text</span></div>
          <div class="choices" role="radiogroup" aria-label="Speech engine">
            <label class="choice" class:selected={automatic}>
              <input type="radio" name="engine" checked={automatic} onchange={() => app.save({ speech: { ...s.speech, engine: "auto" } })} />
              <strong>Automatic</strong>
            </label>
            <label class="choice" class:selected={!remote && !cloud && !automatic}>
              <input type="radio" name="engine" checked={!remote && !cloud && !automatic} onchange={() => app.save({ speech: { ...s.speech, engine: "local" } })} />
              <strong>This computer</strong>
            </label>
            <label class="choice" class:selected={cloud}>
              <input type="radio" name="engine" checked={cloud} onchange={() => app.save({ speech: { ...s.speech, engine: "cloud" } })} />
              <strong>Hams cloud</strong>
            </label>
            <label class="choice" class:selected={remote}>
              <input type="radio" name="engine" checked={remote} onchange={() => app.save({ speech: { ...s.speech, engine: "remote" } })} />
              <strong>Your server</strong>
            </label>
          </div>
          {#if automatic}
            <div class="panel stack">
              <p class="small"><strong>This computer writes when it can.</strong> When no downloaded model can write what you speak, the recording is sent to Hams' server over HTTPS, written there and not saved.</p>
              <p class="small muted">Malayalam, Tamil, Telugu, Kannada and Sinhala need a language pack on this computer. Without one, everything goes to Hams cloud.</p>
              {#if app.account}<UsageMeter />{/if}
            </div>
          {:else if cloud}
            <div class="panel stack">
              <p class="small"><strong>Your recordings are sent to Hams' server</strong>, over HTTPS, written there and not saved. Nothing to download or type. Needs internet, and has a daily limit.</p>
              <p class="small muted">If the model below is downloaded, it takes over when the cloud can't. Live preview is off with Hams cloud.</p>
              {#if speechStatus.fallback_note}
                <p class="small error">The last dictation ran on this computer instead: {speechStatus.fallback_note}</p>
              {/if}
              {#if app.account}<UsageMeter />{/if}
            </div>
          {:else if !remote}
            <p class="small muted">Audio never leaves this computer. Works offline.</p>
          {:else}
            <div class="panel stack">
              <p class="small"><strong>Your recordings are sent to the server below.</strong> Use a server you run or trust. Hams sends only the audio of a dictation, over HTTPS, with the token you set.</p>
              <label class="field">
                <span>Server address <span class="hint">Any server with the OpenAI transcription API: whisper.cpp, faster-whisper-server, Groq…</span></span>
                <input type="text" bind:value={speechUrl} placeholder="https://stt.example.com" autocomplete="off" spellcheck="false" onchange={saveSpeechAddress} />
              </label>
              <div class="field">
                <span>Token <span class="hint">{speechStatus.has_token ? `Saved in ${app.words.secrets}` : `Kept in ${app.words.secrets}, never in a file`}</span></span>
                <div class="joined">
                  <input type="password" bind:value={speechToken} placeholder={speechStatus.has_token ? "••••••••••••" : "Paste the server's token (if it has one)"} aria-label="Server token" autocomplete="off" />
                  <button onclick={saveSpeechToken} disabled={!speechToken && !speechStatus.has_token}>{speechToken ? "Save token" : speechStatus.has_token ? "Remove token" : "Save token"}</button>
                </div>
              </div>
              <label class="field">
                <span>Model name <span class="hint">Only some servers need it. Empty sends “whisper-1”.</span></span>
                <input type="text" value={s.speech.remote_model} placeholder="whisper-1" onchange={(e) => app.save({ speech: { ...s.speech, remote_model: e.currentTarget.value } })} />
              </label>
              {@render toggle("Use this computer if the server is down", "Falls back to the model below, only when the server can't be reached. A wrong token or address is always shown, never hidden.", s.speech.fallback_local, (v) => app.save({ speech: { ...s.speech, fallback_local: v } }))}
              <div class="row">
                <button onclick={testSpeechServer} disabled={probing || !speechUrl.trim()}>{probing ? "Testing…" : "Test connection"}</button>
                <span class="muted small">Sends one second of silence. None of your speech.</span>
              </div>
              <div aria-live="polite">
                {#if probe?.ok}
                  <p class="small"><span class="pill ok">Connected</span> answered in {probe.result.millis} ms</p>
                {:else if probe}
                  <p class="small error">{probe.text}</p>
                {/if}
                {#if speechStatus.fallback_note}
                  <p class="small error">The last dictation ran on this computer instead: {speechStatus.fallback_note}</p>
                {/if}
              </div>
              <p class="small muted">Live preview is off with a hosted engine (it would upload your voice every second).</p>
            </div>
          {/if}
        </section>
        <section aria-labelledby="models-title">
          <div class="section-head"><h2 id="models-title">{remote || cloud ? "Model on this computer" : "Model"}</h2><span class="aside">Bigger is more accurate and slower</span></div>
          {#if remote}
            <p class="small"><strong>These don't affect the server.</strong> Your server uses its own model. The one picked here only runs if the server can't be reached.</p>
          {:else if cloud}
            <p class="small"><strong>Optional with Hams cloud.</strong> The model picked here only runs if the cloud can't.</p>
          {/if}
          {#if englishOnlyMismatch}
            <div class="notice" role="status">
              <span class="grow">This model only writes English, but you speak other languages. Hams uses an installed multilingual model instead; download Small if there isn't one.</span>
            </div>
          {/if}
          <table class="panel models">
            <thead><tr><th>Name</th><th class="num">Size</th><th></th></tr></thead>
            <tbody>
              {#each models as m (m.id)}
                <tr class:selected={s.model === m.id}>
                  <td>
                    <label class="model">
                      <input type="radio" name="model" checked={s.model === m.id} disabled={!m.installed} onchange={() => app.save({ model: m.id })} />
                      <span><strong>{m.label}</strong><span class="muted small block">{m.note}</span></span>
                    </label>
                  </td>
                  <td class="num muted">{m.size_mb} MB</td>
                  <td class="act">
                    {#if progress[m.id] !== undefined}
                      <span class="progress"><progress max="1" value={progress[m.id]} aria-label="Downloading {m.label}"></progress><span class="small muted num">{Math.round(progress[m.id] * 100)}%</span></span>
                    {:else if s.model === m.id && m.installed}
                      <span class="pill ok">In use</span>
                    {:else if m.installed}
                      <ConfirmButton small ghost confirm="Delete from disk?" onconfirm={() => remove(m.id)}>Delete</ConfirmButton>
                    {:else}
                      <button class="small" onclick={() => download(m.id)}>Download</button>
                    {/if}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </section>
        <div class="fields">
          <label class="field">
            <span>Language</span>
            <select value={s.language} onchange={(e) => app.save({ language: e.currentTarget.value })}>
              {#each languages as [id, label] (id)}<option value={id}>{label}</option>{/each}
            </select>
          </label>
          <label class="field">
            <span>Microphone</span>
            <select value={s.microphone ?? ""} onchange={(e) => app.save({ microphone: e.currentTarget.value || null })}>
              <option value="">System default</option>
              {#each microphones as mic (mic)}<option value={mic}>{mic}</option>{/each}
            </select>
          </label>
        </div>
        {#if s.language === "auto"}
          <section class="spoken" aria-labelledby="spoken-title">
            <div class="section-head">
              <h2 id="spoken-title">Languages you speak</h2>
              <span class="aside">Detection only picks from these</span>
            </div>
            <div class="chips" role="group" aria-labelledby="spoken-title">
              {#each LANGUAGES as [id, label] (id)}
                {@const on = s.languages.includes(id)}
                <button class="chip" class:on aria-pressed={on} onclick={() => toggleLanguage(id)}>{label}</button>
              {/each}
            </div>
            {#if s.languages.length === 0}
              <p class="small muted">With nothing ticked, Whisper guesses from all 99 languages. It often mixes up ones that sound alike (Malayalam with Tamil or Hindi, accented English with Malay). Tick the languages you speak.</p>
            {:else}
              <p class="small muted">
                A strong accent can't switch you to a language that isn't ticked. Speech in an unticked language comes out in one of these.
                {#if s.languages.length === 1}With one language ticked, everything is written in {languageName(s.languages[0])}.{/if}
              </p>
              {#if s.languages.length > 1}
                <label class="field main-language">
                  <span>When unsure, use</span>
                  <select value={s.languages[0]} onchange={(e) => setMainLanguage(e.currentTarget.value)}>
                    {#each s.languages as id (id)}<option value={id}>{languageName(id)}</option>{/each}
                  </select>
                </label>
              {/if}
            {/if}
          </section>
        {/if}
        <div class="panel">
          <label class="field">
            <span>Write while I speak</span>
            <select value={s.pause_pieces == null ? "auto" : s.pause_pieces ? "on" : "off"} onchange={(e) => app.save({ pause_pieces: e.currentTarget.value === "auto" ? null : e.currentTarget.value === "on" })}>
              <option value="auto">Automatic (on with a Hams server)</option>
              <option value="on">On</option>
              <option value="off">Off</option>
            </select>
          </label>
          <p class="small muted">Writes each sentence when you pause and shows it, so there's less to wait for at the end. The text is still pasted once. On this computer's own engine it adds work for little gain.</p>
          {@render toggle("Live preview", remote ? "Not available with a hosted engine." : "Shows your words in the overlay while you speak. Uses more battery.", s.live_preview && !remote, (v) => app.save({ live_preview: v }), remote)}
        </div>

      {:else if area.id === "output"}
        <div class="output">
          <div class="choices" role="radiogroup" aria-label="Delivery">
            {#each deliveries as d (d.id)}
              <label class="choice" class:selected={s.delivery === d.id}>
                <input type="radio" name="delivery" checked={s.delivery === d.id} onchange={() => app.save({ delivery: d.id })} />
                <strong>{d.label}</strong>
              </label>
            {/each}
          </div>
          <dl class="panel result" aria-label="After a dictation">
            <p class="result-title">After a dictation</p>
            <div><dt>In the app you were using</dt><dd>{#if delivery.pasted}<Icon name="check" size={14} /> The text is pasted{:else}Nothing is pasted{/if}</dd></div>
            <div><dt>On your clipboard</dt><dd>{delivery.clipboard}</dd></div>
          </dl>
        </div>
        <div class="panel">
          {@render toggle("Remove filler words", "Drops “um”, “uh” and stutters.", s.remove_fillers, (v) => app.save({ remove_fillers: v }))}
          {@render toggle("Voice commands", "“New line”, “new paragraph” and “scratch that” edit as you speak. “Fire emoji” writes 🔥.", s.voice_commands, (v) => app.save({ voice_commands: v }))}
        </div>

      {:else if area.id === "ai"}
        <section aria-labelledby="polish-title">
          <div class="section-head"><h2 id="polish-title">Polish</h2><span class="aside">Tidies what you said before it is pasted</span></div>
          <div class="choices" role="radiogroup" aria-label="AI polish">
            <label class="choice" class:selected={aiChoice === "off"}>
              <input type="radio" name="polish" checked={aiChoice === "off"} onchange={() => chooseAi("off")} />
              <strong>Off</strong>
            </label>
            <label class="choice" class:selected={aiChoice === "hams"}>
              <input type="radio" name="polish" checked={aiChoice === "hams"} onchange={() => chooseAi("hams")} />
              <strong>Hams cloud</strong>
            </label>
            <label class="choice" class:selected={aiChoice === "own"}>
              <input type="radio" name="polish" checked={aiChoice === "own"} onchange={() => chooseAi("own")} />
              <strong>Your own provider</strong>
            </label>
          </div>
          {#if aiChoice === "off"}
            <p class="small muted">Everything stays on this computer. Hams still tidies fillers and punctuation by itself.</p>
          {/if}
        </section>

        {#if aiChoice !== "off"}
        <div class="panel stack">
          {#if aiChoice === "hams"}
            <p class="small"><strong>The words you dictated are sent to Hams' server</strong>, over HTTPS, as text and never audio. They are tidied there and not saved. Nothing to set up. Needs internet, and has a daily limit.</p>
            <p class="small muted">Writes dictations and rewrites. Note and meeting summaries need your own provider, because they are long and can hold what other people said on a call. If the cloud can't be reached, Hams pastes your own words.</p>
            {#if !app.account}
              <p class="small error" role="alert">Sign in to use Hams cloud.</p>
            {:else}
              <UsageMeter />
            {/if}
          {:else}
          <div class="fields">
            <label class="field">
              <span>Provider</span>
              <select value={s.ai.provider} onchange={(e) => { trial = null; app.save({ ai: { ...s.ai, provider: e.currentTarget.value as AiProvider, model: "" } }); }}>
                {#each providers.filter((p) => p.id !== "off") as p (p.id)}<option value={p.id}>{p.label}</option>{/each}
              </select>
            </label>
            <label class="field">
              <span>Model</span>
              <input type="text" value={s.ai.model} placeholder={defaultModel || "model name"} onchange={(e) => app.save({ ai: { ...s.ai, model: e.currentTarget.value } })} />
            </label>
          </div>
          {#if s.ai.provider === "custom" || s.ai.provider === "ollama"}
            <label class="field">
              <span>Endpoint URL</span>
              <input type="text" value={s.ai.base_url} placeholder={s.ai.provider === "ollama" ? "http://127.0.0.1:11434/v1" : "https://…/v1"}
                onchange={(e) => app.save({ ai: { ...s.ai, base_url: e.currentTarget.value } })} />
            </label>
            {#if unprotected(s.ai.base_url)}
              <p class="small unsafe" role="alert">Hams won't send your words to this address. Start it with https://, unless the server is on this computer or your own network.</p>
            {/if}
          {/if}
          {#if s.ai.provider === "ollama"}
            <div class="ollama" aria-live="polite">
              {#if ollama === null}
                <span class="muted small">Looking for Ollama…</span>
              {:else if "error" in ollama}
                <p class="small error">{ollama.error}</p>
                <div class="row">
                  <button class="small" onclick={checkOllama}>Check again</button>
                  <span class="muted small">Then run <kbd>ollama pull {ollamaModel || "llama3.2"}</kbd> once.</span>
                </div>
              {:else if ollama.models.length === 0}
                <p class="small">Ollama is running, but has no models yet.</p>
                <span class="muted small">Run <kbd>ollama pull {ollamaModel || "llama3.2"}</kbd> in a terminal, then check again.</span>
                <div><button class="small" onclick={checkOllama}>Check again</button></div>
              {:else}
                <p class="small">Ollama is running. Pick a model it has:</p>
                <div class="row wrap">
                  {#each ollama.models as m (m)}
                    <button class="small" class:chosen={m === s.ai.model || (!s.ai.model.trim() && ollamaHas([m], defaultModel))} onclick={() => app.save({ ai: { ...s.ai, model: m } })}>{m}</button>
                  {/each}
                </div>
                {#if ollamaModel && !ollamaHas(ollama.models, ollamaModel)}
                  <p class="small error">“{ollamaModel}” isn't installed. Pick one above, or run <kbd>ollama pull {ollamaModel}</kbd>.</p>
                {/if}
              {/if}
            </div>
          {/if}
          {#if providerInfo?.key}
            <div class="field">
              <span>API key <span class="hint">{app.view?.has_api_key ? `Saved in ${app.words.secrets}` : `Kept in ${app.words.secrets}, never in a file`}</span></span>
              <div class="joined">
                <input type="password" bind:value={apiKey} placeholder={app.view?.has_api_key ? "••••••••••••" : "Paste your API key"} aria-label="API key" />
                <button onclick={saveKey}>{apiKey ? "Save key" : app.view?.has_api_key ? "Remove key" : "Save key"}</button>
              </div>
            </div>
          {/if}
          {/if}
          <div class="fields">
            <label class="field">
              <span>Skip AI for dictations shorter than</span>
              <select value={s.ai.smart_skip_words} onchange={(e) => app.save({ ai: { ...s.ai, smart_skip_words: Number(e.currentTarget.value) } })}>
                {#each [0, 2, 4, 6, 10] as n (n)}<option value={n}>{n === 0 ? "Never skip" : `${n} words`}</option>{/each}
              </select>
            </label>
            <label class="field">
              <span>Paste the plain text after</span>
              <select value={s.ai.timeout_ms} onchange={(e) => app.save({ ai: { ...s.ai, timeout_ms: Number(e.currentTarget.value) } })}>
                {#each [3000, 6000, 10000, 20000] as n (n)}<option value={n}>{n / 1000} seconds</option>{/each}
              </select>
            </label>
          </div>
          <p class="muted small">If the AI changes a number or a “not”, Hams pastes your own words and tells you. This checks numbers and English words like “not” and “never”.</p>
        </div>
        {/if}

        <section class="panel stack" aria-labelledby="try-title">
          <div class="spread">
            <h2 id="try-title">Try it</h2>
            <button onclick={tryPolish} disabled={trying}>{#if trying}<span class="spinner"></span>Writing…{:else}Run on a sample{/if}</button>
          </div>
          {#if trial?.ok}
            <HeardWritten raw={SAMPLE} text={trial.result.text} summary />
            {#if !trial.result.polished}<p class="muted small">AI polish is off, so this is Hams' local clean-up only.</p>{/if}
          {:else if trial}
            <p class="danger-text small">{trial.text}</p>
          {:else}
            <p class="muted">See how a rambling sentence comes out with these settings: <q>{SAMPLE}</q></p>
          {/if}
        </section>

      {:else if area.id === "learning"}
        <div class="panel">
          {@render toggle("Learn from edits in History", "When you fix a dictation in History, the change becomes a suggestion.", s.learn_from_edits, (v) => app.save({ learn_from_edits: v }))}
          {@render toggle(
            "Learn from edits in other apps",
            "After a paste, Hams re-reads that text field for up to a minute. If you correct a word it wrote, it suggests the fix. Password fields are never read, and the field's text is never saved.",
            s.learn_from_fields,
            (v) => app.save({ learn_from_fields: v }),
          )}
        </div>
        {#if app.pendingSuggestions}
          <div class="notice">
            <span class="grow">{app.pendingSuggestions} {app.pendingSuggestions === 1 ? "suggestion is" : "suggestions are"} waiting for you.</span>
            <button onclick={() => (app.route = "dictionary")}>Review in Dictionary</button>
          </div>
        {/if}

      {:else if area.id === "privacy"}
        {#if app.view?.usage_available}
          <div class="panel">
            {@render toggle("Share anonymous usage counts", "Which setup screens you reached, that you dictated, roughly how long, the style, languages, speech engine and which features you use. Never what you say or type, and not linked to your account.", s.share_usage === true, (v) => app.save({ share_usage: v }))}
          </div>
        {/if}
        <div class="panel">
          <label class="field">
            <span>Keep History</span>
            <select
              value={s.keep_history_days == null ? "forever" : String(s.keep_history_days)}
              onchange={(e) => app.save({ keep_history_days: e.currentTarget.value === "forever" ? null : Number(e.currentTarget.value) })}
            >
              <option value="forever">Forever</option>
              <option value="90">90 days</option>
              <option value="30">30 days</option>
              <option value="7">7 days</option>
              <option value="0">Don't keep</option>
            </select>
          </label>
          <p class="small muted">
            {#if s.keep_history_days == null}
              Dictations stay until you delete them.
            {:else if s.keep_history_days === 0}
              Nothing is saved to History, and what was there has been deleted. Hams still types what you say.
            {:else}
              Dictations older than {s.keep_history_days} days are deleted each day. Pinned dictations and notes stay.
            {/if}
          </p>
        </div>
        <div class="panel">
          <p class="small muted">A copy of your dictations and notes, plus your words and snippets in the JSON file. It's saved to Downloads, readable only by you.</p>
          <div class="row">
            <button onclick={() => exportCopy(false)}>Export as text</button>
            <button onclick={() => exportCopy(true)}>Export as JSON</button>
          </div>
        </div>
        <div class="panel">
          <p class="small muted">Deletes History, notes, your dictionary and snippets, saved keys and downloaded speech models from this {app.words.computer}. Your settings and sign-in stay.</p>
          <div class="row">
            <ConfirmButton confirm="Click again to delete for good" onconfirm={eraseAll}>Delete everything on this {app.words.computer}</ConfirmButton>
          </div>
        </div>

      {:else if area.id === "updates"}
        <div class="panel version">
          <div class="grow">
            {#if app.update}
              <strong>Hams {app.update.version} is ready</strong>
              <span class="small muted block">You have {app.update.current_version}.{app.update.notes ? ` ${app.update.notes}` : ""}</span>
            {:else}
              <strong>Hams <span class="num">{version}</span></strong>
              <span class="small muted block">{checkedAt ? "You're up to date." : "Checked automatically every few hours."}</span>
            {/if}
          </div>
          {#if app.update}
            {#if app.updateProgress !== undefined}
              <span class="progress">
                <progress max="1" value={app.updateProgress ?? undefined} aria-label="Installing update"></progress>
                <span class="small muted num">{app.updateProgress === null ? "Downloading" : app.updateProgress >= 1 ? "Installing" : `${Math.round(app.updateProgress * 100)}%`}</span>
              </span>
            {:else}
              <button class="primary" onclick={() => app.installUpdate()}>Install and restart</button>
            {/if}
          {:else}
            <button onclick={checkForUpdate} disabled={checking}>{checking ? "Checking…" : "Check now"}</button>
          {/if}
        </div>
        <div class="panel">
          {@render toggle("Check for updates automatically", "Hams only downloads an update when you click Install.", s.check_updates, (v) => app.save({ check_updates: v }))}
        </div>

      {:else if area.id === "health"}
        <ul class="panel flush rows">
          <li class="spread">
            <span><strong class="label">Shortcut</strong><span class="small muted block">The keys you hold to talk</span></span>
            {#if shortcutRunning}<span class="pill ok">Running</span>
            {:else if app.needsRestart}<button class="small" onclick={() => api.restartApp()}>Restart Hams</button>
            {:else if !accessOk}<button class="small" onclick={() => api.openPermissionSettings("accessibility")}>Open {app.words.settings}</button>
            {:else}<span class="pill warn">Starting…</span>{/if}
          </li>
          {#if permissions?.applicable}
            <li class="spread">
              <span><strong class="label">Accessibility</strong><span class="small muted block">Shortcut, paste, selected text and learning from fields</span></span>
              {#if accessOk}<span class="pill ok">Allowed</span>{:else}<button class="small" onclick={() => api.openPermissionSettings("accessibility")}>Open {app.words.settings}</button>{/if}
            </li>
          {/if}
          <li class="spread">
            <span><strong class="label">Microphone</strong><span class="small muted block">Only open while you dictate</span></span>
            {#if micState === "granted"}<span class="pill ok">Allowed</span>
            {:else if micState === "undetermined"}<button class="small" onclick={async () => { await api.requestMicrophone(); setTimeout(() => void app.refreshPermissions(), 1500); }}>Allow</button>
            {:else}<button class="small" onclick={() => api.openPermissionSettings("microphone")}>{micState === "denied" ? `Turn on in ${app.words.settings}` : "Open microphone settings"}</button>{/if}
          </li>
          {#if permissions?.applicable}
            <li class="spread">
              <span>
                <strong class="label">Call audio</strong>
                <span class="small muted block">{permissions.system_audio ? "Only while a meeting records. macOS asks the first time; if the others are missing from a note, allow Hams under System Audio Recording." : "Recording the other people on a call needs macOS 14.2 or later"}</span>
              </span>
              {#if permissions.system_audio}<button class="small" onclick={() => api.openPermissionSettings("system_audio")}>Open {app.words.settings}</button>{/if}
            </li>
          {/if}
          <li class="spread">
            <span><strong class="label">Speech</strong><span class="small muted block">{cloud ? "Hams cloud" : remote ? "Your server" : s.model}</span></span>
            {#if modelReady}<span class="pill ok">Ready</span>{:else}<button class="small" onclick={() => (app.settingsArea = "speech")}>Download</button>{/if}
          </li>
          <li class="spread">
            <span>
              <strong class="label">AI polish</strong>
              <span class="small muted block">{s.ai.provider === "off" ? "Off. Everything stays on this computer." : s.ai.provider === "hams" ? (app.account ? "Hams cloud. Ready to test" : "Sign in to use Hams cloud") : app.view?.has_api_key || !providers.find((p) => p.id === s.ai.provider)?.key ? "Ready to test" : "No API key saved yet"}</span>
            </span>
            {#if s.ai.provider === "off"}<button class="small" onclick={() => (app.settingsArea = "ai")}>Set up</button>
            {:else}<button class="small" disabled={testingAi} onclick={testAi}>{testingAi ? "Testing…" : "Test"}</button>{/if}
          </li>
          <li class="spread">
            <span><strong class="label">Writing rules</strong><span class="small muted block">Emoji names, voice commands and AI instructions. Hams fetches newer ones by itself.</span></span>
            <span class="pill ok num">{rulesVersion || "…"}</span>
          </li>
        </ul>
        <div class="row">
          <button onclick={copyReport}>Copy diagnostic report</button>
          <button onclick={() => app.run(() => api.reportProblem())}>Report a problem</button>
          <button onclick={() => app.run(() => api.openLogsFolder())}>Open logs folder</button>
        </div>
        <p class="muted small">
          Reports hold settings and permission state only: no dictated text, keys or log lines. "Report a problem" opens
          an email you read and send yourself. Logs stay on this {app.words.computer} for 7 days and hold lengths and errors, never your words.
        </p>
        {#if permissions?.applicable}
          <p class="muted small">Signing Hams with the local certificate keeps these permissions across updates.</p>
        {/if}
      {/if}
    </div>
  </div>
{/if}

<style>
  .settings { display: grid; grid-template-columns: 168px minmax(0, 1fr); gap: 32px; align-items: start; max-width: 1000px; }
  .areas { position: sticky; top: 0; display: flex; flex-direction: column; gap: 2px; padding-top: 2px; }
  .areas-title { font-size: 12px; color: var(--muted); padding: 0 10px 8px; }
  .areas button { height: 30px; justify-content: flex-start; border: none; background: transparent; padding: 0 10px; font-weight: 400; color: var(--muted); }
  .areas button:hover:not(.active) { background: color-mix(in srgb, var(--active) 60%, transparent); color: var(--text); }
  .areas button.active { background: var(--active); color: var(--text); font-weight: 500; }
  .areas .dot { width: 6px; height: 6px; border-radius: 50%; background: var(--data); margin-left: auto; }
  .areas .dot.warn { background: var(--pill-warning-ink); }
  .unsafe { color: var(--pill-warning-ink); margin: 0; }
  .view { max-width: 720px; }

  .block { display: block; }
  .ollama { display: flex; flex-direction: column; gap: 8px; padding: 12px 14px; background: var(--raised); border-radius: var(--radius-card); }
  .ollama p { margin: 0; }
  .row.wrap { flex-wrap: wrap; }
  .ollama button.chosen { border-color: var(--data); background: var(--data-1); }
  .error { color: var(--negative); }
  .label { font-weight: 500; }
  .panel > .switch-row:first-child { padding-top: 0; }
  .stack { gap: 16px; }

  .keys > li { display: flex; flex-direction: column; gap: 12px; padding-top: 16px; padding-bottom: 16px; }
  .keys .field { max-width: 300px; }
  .spoken { display: flex; flex-direction: column; gap: 10px; }
  .spoken p { margin: 0; max-width: 68ch; }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; }
  .chip { height: 26px; padding: 0 10px; border-radius: 999px; font-size: 13px; font-weight: 400; color: var(--muted); border-color: var(--border); }
  .chip.on { background: var(--active); border-color: var(--active); color: var(--text); font-weight: 500; }
  .main-language { max-width: 240px; }
  .panel > .field { max-width: 340px; }
  .panel > .field + p { margin: 6px 0 14px; }
  .does { margin: 0; display: flex; flex-direction: column; gap: 6px; }
  .does div { display: grid; grid-template-columns: 180px minmax(0, 1fr); gap: 12px; align-items: baseline; font-size: 13px; }
  .does dt { color: var(--text); }
  .does dd { margin: 0; color: var(--muted); }
  .does kbd { height: 20px; font-size: 12px; }
  .panel-foot { display: flex; align-items: center; gap: 16px; padding: 14px var(--pad); border-top: 1px solid var(--rule); }

  .models { width: 100%; border-collapse: separate; border-spacing: 0; padding: 0; overflow: hidden; }
  .models th { font-size: 12px; font-weight: 400; color: var(--muted); text-align: left; padding: 10px 16px 8px; }
  .models th.num, .models td.num { text-align: right; white-space: nowrap; }
  .models td { padding: 12px 16px; border-top: 1px solid var(--rule); vertical-align: middle; }
  .models tr.selected td { background: var(--raised); }
  .models .act { text-align: right; width: 140px; }
  .model { display: flex; align-items: flex-start; gap: 10px; cursor: pointer; }
  .model input { margin-top: 4px; }
  .model strong, .choice strong { font-weight: 500; }
  .progress { display: inline-flex; align-items: center; gap: 8px; }
  .progress progress { width: 80px; }

  .output { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 16px; align-items: stretch; }
  .choices { display: grid; gap: 6px; grid-auto-rows: 1fr; }
  .choices + .panel { margin-top: 10px; }
  .choice { display: flex; align-items: center; gap: 10px; padding: 0 12px; min-height: 44px; border: 1px solid var(--border); border-radius: var(--radius-card); cursor: pointer; background: var(--surface); }
  .choice.selected { border-color: var(--text); }
  .result { margin: 0; display: flex; flex-direction: column; gap: 12px; background: var(--raised); border-color: transparent; }
  .result-title { font-size: 12px; color: var(--muted); }
  .result dt { font-size: 12px; color: var(--muted); }
  .result dd { margin: 2px 0 0; display: flex; align-items: center; gap: 6px; font-weight: 500; }
  .result dd :global(.icon) { color: var(--data); }

  .joined { display: flex; }
  .joined input { border-top-right-radius: 0; border-bottom-right-radius: 0; }
  .joined button { height: auto; border-top-left-radius: 0; border-bottom-left-radius: 0; margin-left: -1px; }
  q { color: var(--text); }
  .version { display: flex; align-items: center; gap: 16px; padding: 16px var(--pad); }
  .version strong { font-weight: 600; }

  @media (max-width: 820px) {
    .settings { grid-template-columns: 1fr; gap: 16px; }
    .areas { position: static; flex-direction: row; flex-wrap: wrap; }
    .areas-title { display: none; }
    .output { grid-template-columns: 1fr; }
  }
</style>
