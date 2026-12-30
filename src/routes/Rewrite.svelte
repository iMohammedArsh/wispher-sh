<script lang="ts" module>
  // Kept while Hams is open, so a look at another page doesn't lose the text. Never written to disk.
  const draft = $state({ input: "", output: "", error: "", professional: false, busy: false });
</script>

<script lang="ts">
  // Paste something an AI wrote and get it back the way you write.
  import { api, errorText, type StyleView } from "../lib/ipc";
  import { app } from "../lib/state.svelte";
  import Icon from "../components/Icon.svelte";

  const MAX = 4000;

  let mine = $state<StyleView | null>(null);
  $effect(() => {
    void app.dataVersion;
    api.myStyle().then((v) => (mine = v)).catch(() => {});
  });

  const learned = $derived(!!mine?.guide);
  const length = $derived([...draft.input].length);
  const ready = $derived(!draft.busy && draft.input.trim() !== "" && length <= MAX);
  const tones = $derived([
    { professional: false, label: learned ? "My style" : "Plain", does: learned ? "The way you write" : "Simple and natural" },
    { professional: true, label: "Professional", does: learned ? "Your way, fit for work" : "Fit for work" },
  ]);

  async function rewrite() {
    if (!ready) return;
    draft.busy = true;
    draft.error = "";
    draft.output = "";
    try {
      draft.output = await api.rewritePasted(draft.input, draft.professional);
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
      <p class="sub">Paste something AI wrote. Get it back the way you write. No talking needed.</p>
    </div>
  </header>

  {#if mine && !learned}
    <div class="notice">
      <span class="grow">Hams hasn't learned your style yet, so this writes in a plain, natural way.</span>
      <button onclick={openMyStyle}>See My style</button>
    </div>
  {:else if mine?.needs_yes}
    <div class="notice">
      <span class="grow">To write in your style, say yes to Hams cloud under My style first.</span>
      <button onclick={openMyStyle}>Open My style</button>
    </div>
  {/if}

  <div class="bar">
    <div class="tones" role="radiogroup" aria-label="How it should sound">
      {#each tones as tone (tone.label)}
        <button role="radio" aria-checked={draft.professional === tone.professional} class:on={draft.professional === tone.professional} disabled={draft.busy} onclick={() => (draft.professional = tone.professional)}>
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

  <div class="pair">
    <section class="panel side">
      <div class="spread">
        <h2>AI text</h2>
        <span class="small num" class:muted={length <= MAX} class:danger-text={length > MAX}>{length.toLocaleString()} / {MAX.toLocaleString()}</span>
      </div>
      <textarea bind:value={draft.input} onkeydown={keydown} readonly={draft.busy} placeholder="Paste it here" aria-label="AI text"></textarea>
      <div class="spread foot">
        <span class="small muted">{learned ? "Sent to Hams cloud to be rewritten." : "Sent to your AI to be rewritten."} Hams doesn't save it.</span>
        {#if draft.input}<button class="ghost small" disabled={draft.busy} onclick={() => Object.assign(draft, { input: "", output: "", error: "" })}>Clear</button>{/if}
      </div>
    </section>

    <section class="panel side" aria-live="polite">
      <div class="spread">
        <h2>Yours</h2>
      </div>
      <textarea bind:value={draft.output} readonly={!draft.output} placeholder={draft.busy ? "Writing…" : "Your version appears here"} aria-label="Your version"></textarea>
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
  textarea { min-height: 340px; }
  .foot { min-height: 28px; }
</style>
