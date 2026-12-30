<script lang="ts">
  import { api, errorText, type AppRule, type StyleId, type StyleInfo, type StyleOverride, type StyleView } from "../lib/ipc";
  import { app } from "../lib/state.svelte";
  import Icon from "../components/Icon.svelte";
  import HeardWritten from "../components/HeardWritten.svelte";
  import ConfirmButton from "../components/ConfirmButton.svelte";

  const MAX_PROMPT = 1500;

  let styles = $state<StyleInfo[]>([]);
  let recentApps = $state<string[]>([]);
  let drafts = $state<Partial<Record<StyleId, string>>>({});
  let newRule = $state<AppRule>({ app: "", style: "messaging" });
  /** The style (or the app rules) shown in the detail pane. */
  let selected = $state<StyleId | "rules">(app.styleFocus ?? "messaging");
  app.styleFocus = null;
  let trial = $state<{ style: StyleId; text: string; polished: boolean } | { style: StyleId; error: string } | null>(null);
  let trying = $state(false);
  /** How far Hams has got with learning how the person writes. */
  let mine = $state<StyleView | null>(null);
  let studying = $state(false);
  let mineError = $state("");

  async function studyMine(consent: boolean) {
    studying = true;
    mineError = "";
    try {
      if (consent) await api.useHamsForStyle();
      if (consent) await app.save({ style_study: true, style_examples: true });
      await api.studyStyle();
    } catch (error) {
      mineError = errorText(error);
    } finally {
      studying = false;
    }
  }

  /** Yes to Hams cloud, for a style that is already made (on another device, or before this yes). */
  async function sayYes() {
    mineError = "";
    try {
      await api.useHamsForStyle();
      await app.save({ style_study: true, style_examples: true });
      mine = await api.myStyle();
    } catch (error) {
      mineError = errorText(error);
    }
  }

  async function forgetMine() {
    mineError = "";
    try {
      await api.forgetStyle();
      drafts = { ...drafts, mine: undefined };
    } catch (error) {
      mineError = errorText(error);
    }
  }

  $effect(() => {
    void app.dataVersion;
    api.myStyle().then((v) => (mine = v)).catch(() => {});
  });

  $effect(() => {
    api.styles().then((s) => (styles = s)).catch(() => {});
    void app.dataVersion;
    api.recentApps().then((a) => (recentApps = a)).catch(() => {});
  });

  const s = $derived(app.settings);
  const overrides = $derived(s?.style_overrides ?? {});
  const rules = $derived(s?.app_rules ?? []);
  const unruledApps = $derived(recentApps.filter((a) => !rules.some((r) => r.app.toLowerCase() === a.toLowerCase())));

  const examples: Record<StyleId, string> = {
    messaging: "Slack, WhatsApp, Messages, Discord, Teams",
    email: "Mail, Outlook, Spark, Superhuman",
    code: "VS Code, Cursor, Xcode, JetBrains, Terminal, iTerm, Warp",
    docs: "Notes, Notion, Obsidian, Pages, Word",
    default: "Everything else, including browsers",
    shift_log: "Your app rules, or Rewrite as",
    inspection: "Your app rules, or Rewrite as",
    incident: "Your app rules, or Rewrite as",
    mine: "Your app rules, or Rewrite as",
  };

  // A typical rambling sentence for each style, to try the style on.
  const samples: Record<StyleId, string> = {
    messaging: "um yeah i can do thursday uh does three work for you",
    email: "hi maya new paragraph thanks for sending the contract over i've read it and i'm happy with everything except the payment terms could we talk tomorrow new paragraph best sam",
    code: "rename the function handle submit to commit prompt and add a test for it",
    docs: "so the onboarding has three steps first permissions then the model download and uh finally a test dictation",
    default: "best low profile mechanical keyboard for mac",
    shift_log: "night shift uh feeder three tripped at two ten on earth fault we closed it again at two forty permit twelve is still open for the day shift",
    inspection: "inspected transformer two at the north substation oil level is low and um there is a small leak at the drain valve needs repair this week",
    incident: "at six fifteen this morning breaker four opened and the east feeder lost supply we found a damaged cable joint and power was restored at eight",
    mine: "hey um can we push the call to thursday i'm stuck in traffic and i don't think i'll make it",
  };

  /** What each style makes of its sample, shown before anything is run. Written by hand. */
  const outputs: Record<StyleId, string> = {
    messaging: "Yeah, I can do Thursday, does three work for you",
    email: "Hi Maya,\n\nThanks for sending the contract over. I've read it and I'm happy with everything except the payment terms. Could we talk tomorrow?\n\nBest,\nSam",
    code: "rename the function handleSubmit to commitPrompt and add a test for it",
    docs: "The onboarding has three steps: first permissions, then the model download, and finally a test dictation.",
    default: "Best low profile mechanical keyboard for Mac",
    shift_log: "Alarms and events\n- 02:10: Feeder 3 tripped on earth fault\n- 02:40: Feeder 3 closed again\n\nPermits\n- Permit 12 still open for the day shift",
    inspection: "Asset\n- Transformer 2\n\nLocation\n- North substation\n\nFindings\n- Oil level low\n- Small leak at the drain valve\n\nAction required\n- Repair this week",
    incident: "Time of occurrence\n- 06:15\n\nSequence of events\n- Breaker 4 opened and the east feeder lost supply\n\nCause\n- Damaged cable joint\n\nRestoration\n- Power restored at 08:00",
    mine: "hey can we push the call to thursday, i'm stuck in traffic and i don't think i'll make it",
  };

  const groups: { label: string; ids: StyleId[] }[] = [
    { label: "Everyday", ids: ["messaging", "email", "docs", "default", "code"] },
    { label: "Reports", ids: ["shift_log", "inspection", "incident"] },
    { label: "Yours", ids: ["mine"] },
  ];
  const grouped = $derived(
    groups.map((g) => ({ label: g.label, styles: g.ids.flatMap((id) => styles.find((x) => x.id === id) ?? []) })),
  );

  const isReport = (id: StyleId) => id === "shift_log" || id === "inspection" || id === "incident";

  const current = $derived(selected === "rules" ? null : (styles.find((x) => x.id === selected) ?? null));
  const rulesFor = (id: StyleId) => rules.filter((r) => r.style === id);

  async function tryStyle(style: StyleInfo) {
    await commitPrompt(style);
    trying = true;
    trial = null;
    try {
      const result = await api.styleTry(style.id, samples[style.id]);
      trial = { style: style.id, text: result.text, polished: result.polished };
    } catch (error) {
      trial = { style: style.id, error: errorText(error) };
    } finally {
      trying = false;
    }
  }

  function promptOf(style: StyleInfo): string {
    return drafts[style.id] ?? overrides[style.id]?.prompt ?? style.prompt;
  }

  function polishOf(style: StyleInfo): boolean {
    return overrides[style.id]?.polish ?? style.polish;
  }

  function isEdited(style: StyleInfo): boolean {
    const o = overrides[style.id];
    return (o?.prompt != null && o.prompt.trim() !== style.prompt) || (o?.polish != null && o.polish !== style.polish);
  }

  /** Store only what differs from the built-in style, so future default improvements still apply. */
  async function setOverride(style: StyleInfo, patch: Partial<StyleOverride>) {
    const current: StyleOverride = { prompt: null, polish: null, ...overrides[style.id], ...patch };
    if (current.prompt != null && current.prompt.trim() === style.prompt) current.prompt = null;
    if (current.polish === style.polish) current.polish = null;
    const next = { ...overrides };
    if (current.prompt == null && current.polish == null) delete next[style.id];
    else next[style.id] = current;
    return app.save({ style_overrides: next });
  }

  async function commitPrompt(style: StyleInfo) {
    const draft = drafts[style.id];
    if (draft === undefined) return;
    const text = draft.trim();
    if (await setOverride(style, { prompt: text === "" ? null : text })) delete drafts[style.id];
  }

  async function reset(style: StyleInfo) {
    delete drafts[style.id];
    const next = { ...overrides };
    delete next[style.id];
    await app.save({ style_overrides: next });
  }

  async function addRule(name = newRule.app) {
    const appName = name.trim();
    if (!appName) return;
    const others = rules.filter((r) => r.app.toLowerCase() !== appName.toLowerCase());
    if (await app.save({ app_rules: [...others, { app: appName, style: newRule.style }] })) newRule = { ...newRule, app: "" };
  }

  function setRuleStyle(index: number, style: StyleId) {
    app.save({ app_rules: rules.map((r, i) => (i === index ? { ...r, style } : r)) });
  }

  function removeRule(index: number) {
    app.save({ app_rules: rules.filter((_, i) => i !== index) });
  }
</script>

<div class="page narrow">
  <div class="spread">
    <p class="muted">A style changes how the <strong>whole message</strong> is written. Hams picks one from the app you're in.</p>
    {#if s}
      <label class="row toggle">
        <input class="switch" type="checkbox" role="switch" checked={s.app_styles} onchange={(e) => app.save({ app_styles: e.currentTarget.checked })} />
        Match the app
      </label>
    {/if}
  </div>

  {#if s && !s.app_styles}
    <div class="notice">
      <span class="grow">Matching is off, so every app gets the Default style.</span>
      <button onclick={() => app.save({ app_styles: true })}>Turn it on</button>
    </div>
  {:else if s?.ai.provider === "off"}
    <div class="notice">
      <span class="grow">These instructions shape the AI polish, which is off. Without it Hams still tidies messaging punctuation and leaves code untouched.</span>
      <button onclick={() => app.openSettings("ai")}>Set up AI</button>
    </div>
  {/if}

  <div class="split">
    <nav class="panel flush list" aria-label="Styles">
      {#each grouped as group (group.label)}
        <p class="group">{group.label}</p>
        {#each group.styles as style (style.id)}
          <button class:active={selected === style.id} aria-current={selected === style.id} onclick={() => { selected = style.id; trial = null; }}>
            <span class="name">{style.label}{#if style.id === "mine" && mine?.guide}<span class="edited">Learned</span>{:else if style.id !== "mine" && isEdited(style)}<span class="edited">Edited</span>{/if}</span>
          </button>
        {/each}
      {/each}
      <button class="rules-item" class:active={selected === "rules"} aria-current={selected === "rules"} onclick={() => (selected = "rules")}>
        <span class="name">App rules <span class="count num">{rules.length}</span></span>
        <span class="apps">Choose the style for an app</span>
      </button>
    </nav>

    {#if current}
      {@const style = current}
      <section class="panel detail" aria-labelledby="style-title">
        <div class="spread">
          <h2 id="style-title">{style.label}</h2>
          {#if style.id === "mine"}
            <span class="small muted">{mine?.guide ? "Learned from you" : "Not learned yet"}</span>
          {:else if isEdited(style)}
            <button class="ghost small" onclick={() => reset(style)}>Reset to default</button>
          {:else}
            <span class="small muted">Built-in</span>
          {/if}
        </div>
        {#if style.id === "mine"}
          <p class="muted small used">Writes the way you do: your length, your punctuation, your emoji. Pin an app to it under App rules, or pick Rewrite as in History.</p>
          {#if mine}
            <div class="learn">
              <label class="switch-row">
                <span class="text">
                  <strong>Learn how I write</strong>
                  <span>Keeps your dictations on this computer for 30 days to learn from. Dictations into private fields, code and reports are left out.</span>
                </span>
                <input class="switch" type="checkbox" role="switch" checked={s?.learn_style ?? true} onchange={(e) => app.save({ learn_style: e.currentTarget.checked })} />
              </label>
              {#if mine.guide}
                <label class="switch-row">
                  <span class="text">
                    <strong>Copy my own messages</strong>
                    <span>Each Rewrite as My style also sends a few of your short messages to the AI, as examples of how you write. Email addresses, links and long numbers are hidden. Dictations don't send them.</span>
                  </span>
                  <input class="switch" type="checkbox" role="switch" checked={s?.style_examples ?? false} onchange={(e) => app.save({ style_examples: e.currentTarget.checked })} />
                </label>
                <div class="spread">
                  <span class="small muted">
                    {#if mine.can_study}Hams can study again now.
                    {:else if !mine.agreed || mine.needs_yes}Say yes to let Hams study again.
                    {:else}Studies again after a week, once about 20 new messages come ({mine.new_messages} so far).{/if}
                  </span>
                  <button class="small" onclick={() => studyMine(false)} disabled={!mine.can_study || studying}>{#if studying}<span class="spinner"></span>Studying…{:else}Study again{/if}</button>
                </div>
                {#if mine.needs_yes}
                  <p class="small">Hams cloud can write in your style, with no key to set up. If you say yes, Rewrite as My style sends the dictation you pick to it, with a few of your short messages as examples of how you write, and when Hams studies your style again it shows it about 40 of your recent messages. Your dictations aren't sent on their own.{#if mine.own_backup} Only if Hams cloud's daily limit is used up, your own AI gets them instead.{/if}</p>
                  <div><button class="primary" onclick={sayYes}>Yes, use Hams cloud</button></div>
                {:else if s?.ai.provider === "off"}
                  <p class="small">To dictate in your style too, turn on AI polish with Hams cloud. It needs no key. The written text of your dictations, never the audio, is then sent to it.</p>
                  <div><button onclick={() => s && app.save({ ai: { ...s.ai, provider: "hams", model: "" } })}>Turn it on</button></div>
                {/if}
              {:else if !mine.readiness.ready}
                <div class="progress" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={mine.readiness.percent} aria-label="Learning how you write"><i style="width: {Math.max(2, mine.readiness.percent)}%"></i></div>
                <p class="muted small">
                  {mine.readiness.samples} messages, {mine.readiness.words} words so far{#if mine.readiness.days_left > 0}. About {mine.readiness.days_left} more {mine.readiness.days_left === 1 ? "day" : "days"}{/if}.
                  Hams needs about a week, 60 messages and 1,500 words. On your {app.words.computer} it learns from what you dictate; your phone's keyboard adds what you type there.
                </p>
              {:else}
                <p class="small">Your style is ready. To write it, Hams shows about 40 of your recent messages to Hams cloud, once. Email addresses, links and long numbers are hidden first. Only a short description is kept, and it is saved to your account so your other devices can write like you too. After that, each Rewrite as My style also sends a few of your short messages as examples, with the same things hidden. You can turn that off here. You need no key. After this, Rewrite as My style sends the dictation you pick to Hams cloud too. Your dictations aren't sent on their own.{#if mine.own_backup} Only if Hams cloud's daily limit is used up, your own AI does these instead.{/if}</p>
                <div><button class="primary" onclick={() => studyMine(true)} disabled={studying}>{#if studying}<span class="spinner"></span>Studying…{:else}Make my style{/if}</button></div>
              {/if}
              {#if mine.facts.length}
                <div class="insights">
                  {#each mine.facts as fact (fact)}<p class="small muted fact">{fact}</p>{/each}
                  <p class="small muted">Worked out on this computer from your messages. It never leaves it.</p>
                </div>
              {/if}
              {#if mineError}<p class="danger-text small">{mineError}</p>{/if}
              {#if mine.readiness.samples > 0 || mine.guide}
                <div class="spread forget">
                  <span class="small muted">Hams keeps {mine.readiness.samples} messages on this computer. Forgetting removes them, your style and the copy saved to your account.</span>
                  <ConfirmButton small ghost onconfirm={forgetMine} confirm="Click again to forget">Forget my style</ConfirmButton>
                </div>
              {/if}
            </div>
          {/if}
        {:else if isReport(style.id)}
          <p class="muted small used">Writes a report with headings. Pin an app to it under App rules, or pick Rewrite as in History. It needs AI polish; with a local model (Ollama) it works offline.</p>
        {:else}
          <p class="muted small used">Used in {examples[style.id]}{#if rulesFor(style.id).length}, and by your rules for {rulesFor(style.id).map((r) => r.app).join(", ")}{/if}.</p>
        {/if}

        <div class="example">
          <div class="spread">
            <h3>{trial && trial.style === style.id && "text" in trial ? "With your settings" : "Example"}</h3>
            <button class="small" onclick={() => tryStyle(style)} disabled={trying}>{#if trying}<span class="spinner"></span>Writing…{:else}Try it now{/if}</button>
          </div>
          {#if trial && trial.style === style.id && "text" in trial}
            <HeardWritten raw={samples[style.id]} text={trial.text} />
            {#if !trial.polished && polishOf(style)}<p class="muted small">AI polish is off in Settings, so this is the local clean-up only.</p>{/if}
          {:else}
            <HeardWritten raw={samples[style.id]} text={outputs[style.id]} />
            {#if trial && trial.style === style.id && "error" in trial}<p class="danger-text small">{trial.error}</p>{/if}
          {/if}
        </div>

        <details class="change" open={style.id === "mine" && !!mine?.guide}>
          <summary>{style.id === "mine" ? "What Hams learned about you" : "Change how it writes"}</summary>
          <div class="change-body">
            <label class="field">
              <span>{style.id === "mine" ? "What Hams learned about how you write (you can change it)" : "Instructions for the AI"}</span>
              <textarea
                rows={Math.min(7, Math.max(3, Math.ceil(promptOf(style).length / 56)))}
                maxlength={MAX_PROMPT}
                value={promptOf(style)}
                placeholder={style.id === "mine" ? "Nothing learned yet" : style.prompt}
                aria-label="{style.label} style instructions"
                oninput={(e) => (drafts[style.id] = e.currentTarget.value)}
                onblur={() => commitPrompt(style)}
              ></textarea>
            </label>
            <label class="switch-row">
              <span class="text">
                <strong>Polish with AI</strong>
                <span>{style.polish ? "Rewrites for grammar and this style." : "Off by default here: an AI rewrite can break code and commands."}</span>
              </span>
              <input class="switch" type="checkbox" role="switch" checked={polishOf(style)} onchange={(e) => setOverride(style, { polish: e.currentTarget.checked })} />
            </label>
          </div>
        </details>
      </section>
    {:else}
      <section class="panel detail" aria-labelledby="rules-title">
        <h2 id="rules-title">App rules</h2>
        <p class="muted small used">Rules win over automatic detection. Use the app's name as it appears in History, or its bundle id, such as <code>com.google.Chrome</code>.</p>
        {#if rules.length}
          <ul class="rows rule-list">
            {#each rules as rule, index (rule.app)}
              <li class="rule">
                <span class="grow">{rule.app}</span>
                <select value={rule.style} onchange={(e) => setRuleStyle(index, e.currentTarget.value as StyleId)} aria-label="Style for {rule.app}">
                  {#each styles as option (option.id)}<option value={option.id}>{option.label}</option>{/each}
                </select>
                <button class="ghost small" onclick={() => removeRule(index)} aria-label="Remove rule for {rule.app}" title="Remove"><Icon name="trash" size={15} /></button>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="empty">No rules yet. Every app gets the style Hams detects for it.</p>
        {/if}

        <form class="rule" onsubmit={(e) => { e.preventDefault(); addRule(); }}>
          <input type="text" class="grow" list="recent-apps" placeholder="App name or bundle id" bind:value={newRule.app} aria-label="App" />
          <datalist id="recent-apps">
            {#each unruledApps as name (name)}<option value={name}></option>{/each}
          </datalist>
          <select bind:value={newRule.style} aria-label="Style for the new rule">
            {#each styles as option (option.id)}<option value={option.id}>{option.label}</option>{/each}
          </select>
          <button class="primary" type="submit" disabled={!newRule.app.trim()}><Icon name="plus" />Add</button>
        </form>

        {#if unruledApps.length}
          <div class="chips">
            <span class="small muted">You dictate into</span>
            {#each unruledApps.slice(0, 8) as name (name)}
              <button class="small chip" onclick={() => (newRule.app = name)}>{name}</button>
            {/each}
          </div>
        {/if}
      </section>
    {/if}
  </div>
</div>

<style>
  .narrow { max-width: 820px; gap: 16px; }
  .toggle { gap: 8px; font-weight: 500; flex: none; }
  .split { display: grid; grid-template-columns: 180px minmax(0, 1fr); gap: 16px; align-items: start; }
  .list { padding: 4px; display: flex; flex-direction: column; gap: 1px; }
  .group { font-size: 12px; color: var(--muted); padding: 8px 10px 3px; }
  .list button {
    width: 100%; height: auto; padding: 8px 10px; border: none; background: transparent;
    display: flex; flex-direction: column; align-items: flex-start; gap: 2px; text-align: left; white-space: normal;
  }
  .list button:hover:not(.active) { background: var(--raised); }
  .list button.active { background: var(--active); }
  .name { font-weight: 500; display: flex; align-items: center; gap: 6px; }
  .apps { font-size: 12px; color: var(--muted); font-weight: 400; overflow: hidden; display: -webkit-box; -webkit-line-clamp: 1; line-clamp: 1; -webkit-box-orient: vertical; }
  .edited { font-size: 12px; font-weight: 400; color: var(--muted); }
  .count { font-weight: 400; color: var(--muted); }
  .list .rules-item { margin-top: 8px; }
  .detail { display: flex; flex-direction: column; gap: 16px; }
  .used { margin-top: -10px; }
  .learn { display: flex; flex-direction: column; gap: 12px; padding: 12px 14px; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--raised); }
  .progress { height: 8px; border-radius: 999px; background: var(--active); overflow: hidden; }
  .progress i { display: block; height: 100%; background: var(--text); border-radius: 999px; }
  .forget { gap: 12px; }
  .insights { display: flex; flex-direction: column; gap: 8px; border-top: 1px solid var(--rule); padding-top: 12px; }
  .fact { margin: 0; }
  textarea { font-size: 13px; }
  .example { display: flex; flex-direction: column; gap: 12px; padding: 14px 16px; border-radius: var(--radius-card); background: var(--raised); }
  .change { border-top: 1px solid var(--rule); padding-top: 14px; }
  .change summary { cursor: pointer; font-weight: 500; }
  .change-body { display: flex; flex-direction: column; gap: 14px; padding-top: 14px; }
  .rule { display: flex; align-items: center; gap: 8px; }
  .rule-list { border: 1px solid var(--border); border-radius: var(--radius-card); }
  .rule-list .rule { padding: 8px 8px 8px 14px; }
  .rule select { width: 150px; flex: none; }
  .chips { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
  .chip { border-radius: 999px; }
  code { font-size: 12px; background: var(--raised); padding: 1px 4px; border-radius: 4px; }
  @media (max-width: 700px) { .split { grid-template-columns: 1fr; } }
</style>
