<script lang="ts">
  // The first-time pop-ups for My style, shown over the app: one that explains it (with an
  // example that plays), and one when the style is ready to be made. Each appears once.
  import { onMount } from "svelte";
  import { api, errorText, type StyleView } from "../lib/ipc";
  import { app } from "../lib/state.svelte";
  import { markIntroSeen, markReadySeen, introSeen, nextPopup, readySeen } from "../lib/stylepopups";

  let { inApp }: { inApp: boolean } = $props();

  let view = $state<StyleView | null>(null);
  let introDone = $state(introSeen());
  let readyDone = $state(readySeen());
  /** Held back for a moment after the app opens, so it doesn't land on top of the first paint. */
  let settled = $state(false);
  let step = $state(0);
  let working = $state(false);
  let error = $state("");

  onMount(() => {
    const timer = setTimeout(() => (settled = true), 900);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    void app.dataVersion;
    if (!inApp) return;
    api.myStyle().then((v) => (view = v)).catch(() => {});
  });

  const popup = $derived(
    settled && view
      ? nextPopup({
          inApp,
          busy: app.updateProgress !== undefined,
          learning: view.learning,
          offer: view.offer,
          introSeen: introDone,
          readySeen: readyDone,
        })
      : null,
  );

  // The example plays line by line; with reduced motion it is all there at once.
  $effect(() => {
    if (popup !== "intro") return;
    step = matchMedia("(prefers-reduced-motion: reduce)").matches ? 4 : 0;
    if (step === 4) return;
    const timers = [1, 2, 3, 4].map((n) => setTimeout(() => (step = n), 500 + n * 750));
    return () => timers.forEach(clearTimeout);
  });

  function gotIt() {
    markIntroSeen();
    introDone = true;
  }

  async function turnOff() {
    markIntroSeen();
    introDone = true;
    if (await app.save({ learn_style: false })) app.notify("Hams won't learn from you. You can change this under Styles, My style.");
  }

  function later() {
    markReadySeen();
    readyDone = true;
  }

  async function make() {
    working = true;
    error = "";
    try {
      if (view?.with_hams) await api.useHamsForStyle();
      if (!(await app.save({ style_study: true, style_examples: true }))) return;
      await api.studyStyle();
      markReadySeen();
      readyDone = true;
      app.notify("Done. Pick My style under Styles to write in your own voice.");
    } catch (e) {
      error = errorText(e);
    } finally {
      working = false;
    }
  }

  const provider = $derived(view?.with_hams || app.settings?.ai.provider === "hams" ? "Hams cloud" : "your AI provider");

  function keydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || working) return;
    if (popup === "intro") gotIt();
    else if (popup === "ready") later();
  }
</script>

<svelte:window onkeydown={keydown} />

{#if popup}
  <div class="scrim" role="presentation">
    <div class="card" role="dialog" aria-modal="true" aria-labelledby="style-popup-title">
      {#if popup === "intro"}
        <span class="tag">New</span>
        <h2 id="style-popup-title">Hams can learn how you write</h2>
        <p class="muted">So it fixes your mistakes and still sounds like you, not like a robot.</p>

        <div class="example" aria-label="An example">
          <span class="small muted">You say</span>
          <span class="said">hey can u send the file tmrw</span>
          <div class="line" class:shown={step >= 1}><span class="small muted">Fix</span><span>Hey, can you send the file tomorrow?</span></div>
          <div class="line" class:shown={step >= 2}><span class="small muted">Polite</span><span>Hi, could you please send me the file tomorrow?</span></div>
          <div class="line mine" class:shown={step >= 3}><span class="small">Mine</span><span>hey can you send the file tomorrow</span></div>
          <p class="small muted note" class:shown={step >= 4}>Mine keeps your small letters and your way of saying it.</p>
        </div>

        <ul>
          <li>It learns from what you dictate, on this computer only. Your phone's keyboard adds what you type there.</li>
          <li>In about a week you can make My style, and use it for dictation or Rewrite.</li>
          <li>Passwords, private fields and code are never learned from. Turn it off any time under Styles, My style.</li>
        </ul>

        <div class="actions">
          <button class="primary" onclick={gotIt}>Sounds good</button>
          <button class="ghost" onclick={turnOff}>Don't learn from me</button>
        </div>
      {:else if view}
        <span class="tag">Ready</span>
        <h2 id="style-popup-title">Your style is ready</h2>
        <p class="muted">Hams has read {view.readiness.samples} of your messages and knows how you write. Let it write like you?</p>

        {#if view.facts.length}
          <div class="facts">
            <span class="small data">What Hams noticed</span>
            {#each view.facts.slice(0, 3) as fact (fact)}<span>{fact}</span>{/each}
          </div>
        {/if}

        <p class="small muted">
          To write it, Hams shows about 40 of your recent messages to {provider}, once. Email addresses, links and long numbers are hidden first. Only a short description is kept, and it is saved to your account so your other devices can write like you too. After that, each Rewrite as My style also sends a few of your short messages as examples, with the same things hidden. You can turn that off under Styles.
          {#if view.with_hams}You need no key. After this, Rewrite as My style sends the dictation you pick to Hams cloud too. Your dictations aren't sent on their own.{/if}
        </p>
        {#if error}<p class="danger-text small">{error}</p>{/if}

        <div class="actions">
          <button class="primary" onclick={make} disabled={working}>{#if working}<span class="spinner"></span>Making your style…{:else}Make my style{/if}</button>
          <button class="ghost" onclick={later} disabled={working}>Not now</button>
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  .scrim { position: fixed; inset: 0; z-index: 50; display: flex; align-items: center; justify-content: center; padding: 24px; background: rgb(0 0 0 / 0.38); animation: fade 160ms ease-out; }
  .card { width: min(460px, 100%); max-height: 100%; overflow-y: auto; display: flex; flex-direction: column; gap: 12px; padding: 24px; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface); box-shadow: 0 16px 48px rgb(0 0 0 / 0.22); animation: rise 200ms ease-out; }
  h2 { margin: 0; font-size: var(--fs-section); font-weight: 600; letter-spacing: -0.01em; }
  p { margin: 0; }
  .tag { align-self: flex-start; font-size: var(--fs-small); font-weight: 500; color: var(--data); }
  .example { display: flex; flex-direction: column; gap: 6px; padding: 12px 14px; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--raised); }
  .said { font-size: 15px; }
  .line { display: grid; grid-template-columns: 52px 1fr; gap: 8px; align-items: baseline; opacity: 0; transform: translateY(4px); transition: opacity 260ms ease, transform 260ms ease; }
  .line.mine { color: var(--data); font-weight: 500; }
  .line.mine .small { color: var(--data); }
  .note { opacity: 0; transition: opacity 260ms ease; }
  .line.shown, .note.shown { opacity: 1; transform: none; }
  ul { margin: 0; padding-left: 18px; display: flex; flex-direction: column; gap: 6px; }
  .facts { display: flex; flex-direction: column; gap: 4px; padding: 10px 14px; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--raised); }
  .data { color: var(--data); }
  .actions { display: flex; flex-direction: column; gap: 6px; margin-top: 6px; }
  .actions .primary { width: 100%; }
  .actions .ghost { border: none; background: transparent; color: var(--muted); }
  @keyframes fade { from { opacity: 0; } }
  @keyframes rise { from { transform: translateY(8px); opacity: 0; } }
  @media (prefers-reduced-motion: reduce) {
    .scrim, .card { animation: none; }
    .line, .note { transition: none; }
  }
</style>
