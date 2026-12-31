<script lang="ts" module>
  // Kept while Hams is open, so a look at another page doesn't lose the text. Never written to disk.
  const draft = $state({ input: "", output: "", error: "", work: true, busy: false });
</script>

<script lang="ts">
  // Rough notes or a draft in, a message written the way you write out.
  import { api, errorText, type StyleView, type WritingSamples } from "../lib/ipc";
  import { app } from "../lib/state.svelte";
  import Icon from "../components/Icon.svelte";

  const MAX = 4000;

  let mine = $state<StyleView | null>(null);
  $effect(() => {
    void app.dataVersion;
    api.myStyle().then((v) => (mine = v)).catch(() => {});
  });

  /** What they typed themselves, to copy: one for work, one for chats. */
  let samples = $state<WritingSamples>({ work: "", chat: "" });
  let showSamples = $state(false);
  api.writingSamples().then((v) => {
    samples = v;
    // The most useful thing to do on a first visit, so it starts open.
    showSamples = !v.work && !v.chat;
  }).catch(() => {});

  const learned = $derived(!!mine?.guide);
  const length = $derived([...draft.input].length);
  const ready = $derived(!draft.busy && draft.input.trim() !== "" && length <= MAX);
  const kind = $derived(draft.work ? ("work" as const) : ("chat" as const));
  const hasSample = $derived(!!samples[kind].trim());
  const tones = [
    { work: true, label: "Email or work", does: "To a manager, client or team" },
    { work: false, label: "Chat message", does: "To a friend or family" },
  ];
  const copies = $derived(
    hasSample ? "Copies your words from your own writing below."
      : !draft.work && learned ? "Follows My style, learned from your speech."
        : "Plain and natural. Add your own writing below to make it sound like you.",
  );

  const saveSamples = () => app.run(() => api.setWritingSamples({ work: samples.work, chat: samples.chat }));

  async function rewrite() {
    if (!ready) return;
    draft.busy = true;
    draft.error = "";
    draft.output = "";
    try {
      await saveSamples();
      draft.output = await api.rewritePasted(draft.input, draft.work);
    } catch (error) {
      draft.error = errorText(error);
    } finally {
      draft.busy = false;
    }
  }

  function openMyStyle() {
    app.styleFocus = "mine";
    app.openWriting("styles");
  }

  function keydown(event: KeyboardEvent) {
    if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
      event.preventDefault();
      rewrite();
    }
  }
</script>

<div class="page">
  <header class="title-row">
    <div>
      <h1>Rewrite</h1>
      <p class="sub">Type rough notes, or paste a draft. Get a message written the way you write. No talking needed.</p>
    </div>
  </header>

  {#if mine?.needs_yes}
    <div class="notice">
      <span class="grow">To write in your style, say yes to Hams cloud under My style first.</span>
      <button onclick={openMyStyle}>Open My style</button>
    </div>
  {/if}

  <div class="bar">
    <div class="tones" role="radiogroup" aria-label="How it should sound">
      {#each tones as tone (tone.label)}
        <button role="radio" aria-checked={draft.work === tone.work} class:on={draft.work === tone.work} disabled={draft.busy} onclick={() => (draft.work = tone.work)}>
          <strong>{tone.label}</strong>
          <span class="small muted">{tone.does}</span>
        </button>
      {/each}
    </div>
    <button class="primary go" onclick={rewrite} disabled={!ready}>
      {#if draft.busy}<span class="spinner"></span>Writing…{:else}<Icon name="rewrite" size={15} />{draft.output ? "Rewrite again" : "Rewrite"}{/if}
    </button>
  </div>

  {#if draft.error}<p class="danger-text" role="alert">{draft.error}</p>{/if}

  <details class="panel how" bind:open={showSamples}>
    <summary><strong>How I write</strong> <span class="small muted">{copies}</span></summary>
    <label class="field">
      <span>{draft.work ? "Paste an email or work message you typed yourself" : "Paste a few chat messages you typed yourself"}</span>
      <textarea rows="5" maxlength="2500" bind:value={samples[kind]} onblur={saveSamples} placeholder={draft.work ? "Something you really sent. Two or three short ones are best." : "The way you really text. A few messages are enough."}></textarea>
      <span class="hint">Your own words, not AI text. Kept on this computer. Sent with each rewrite to copy how you write, with addresses, links and long numbers hidden.</span>
    </label>
  </details>

  <div class="pair">
    <section class="panel side">
      <div class="spread">
        <h2>Notes or draft</h2>
        <span class="small num" class:muted={length <= MAX} class:danger-text={length > MAX}>{length.toLocaleString()} / {MAX.toLocaleString()}</span>
      </div>
      <textarea bind:value={draft.input} onkeydown={keydown} readonly={draft.busy} placeholder={draft.work ? "cant send report friday, finance not sent figures, can we meet monday 10.30" : "running late, start without me"} aria-label="Notes or draft"></textarea>
      <div class="spread foot">
        <span class="small muted">{learned ? "Sent to Hams cloud to be written." : "Sent to your AI to be written."} Hams doesn't save it.</span>
        {#if draft.input}<button class="ghost small" disabled={draft.busy} onclick={() => Object.assign(draft, { input: "", output: "", error: "" })}>Clear</button>{/if}
      </div>
    </section>

    <section class="panel side" aria-live="polite">
      <div class="spread">
        <h2>Your message</h2>
      </div>
      <textarea bind:value={draft.output} readonly={!draft.output} placeholder={draft.busy ? "Writing…" : "Your message appears here"} aria-label="Your message"></textarea>
      <div class="spread foot">
        <span class="small muted">{draft.output ? "Read it through before you send it. You can edit it here." : ""}</span>
        <button class="small" disabled={!draft.output} onclick={() => app.run(() => api.copy(draft.output), "Copied")}><Icon name="copy" size={15} />Copy</button>
      </div>
    </section>
  </div>
</div>

<style>
  .page { gap: 16px; }
  .bar { display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap; }
  .tones { display: flex; gap: 8px; }
  .tones button { height: auto; min-width: 170px; padding: 8px 14px; flex-direction: column; align-items: flex-start; gap: 1px; background: transparent; }
  .tones button.on { border-color: var(--text); background: var(--surface); }
  .tones strong { font-weight: 600; }
  .tones span { font-weight: 400; }
  .go { min-width: 140px; justify-content: center; }
  .pair { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 16px; }
  @media (max-width: 860px) { .pair { grid-template-columns: 1fr; } }
  .side { display: flex; flex-direction: column; gap: 10px; }
  textarea { min-height: 260px; }
  .foot { min-height: 28px; }
  .how summary { cursor: pointer; }
  .how summary strong { font-weight: 600; margin-right: 8px; }
  .how .field { margin-top: 12px; }
  .how textarea { min-height: 110px; }
</style>
