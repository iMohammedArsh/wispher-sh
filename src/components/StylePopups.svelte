<script lang="ts">
  // The pop-up for when My style is ready to be made. It appears once. (What My style is,
  // is explained first by a card on Home: StyleIntro.svelte.)
  import { onMount } from "svelte";
  import { api, errorText, type StyleView } from "../lib/ipc";
  import { app } from "../lib/state.svelte";
  import { introSeen, markReadySeen, readySeen, showReady } from "../lib/stylepopups";

  let { inApp }: { inApp: boolean } = $props();

  let view = $state<StyleView | null>(null);
  let readyDone = $state(readySeen());
  /** Held back for a moment after the app opens, so it doesn't land on top of the first paint. */
  let settled = $state(false);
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

  // `introSeen` is read fresh each time: the card on Home can answer it while we're open.
  const popup = $derived(
    !!(settled && view) &&
      showReady({
        inApp,
        busy: app.updateProgress !== undefined,
        learning: view.learning,
        offer: view.offer,
        introSeen: introSeen(),
        readySeen: readyDone,
      }),
  );

  function later() {
    markReadySeen();
    readyDone = true;
  }

  async function make() {
    working = true;
    error = "";
    try {
      await api.useHamsForStyle();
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

  function keydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || working) return;
    if (popup) later();
  }
</script>

<svelte:window onkeydown={keydown} />

{#if popup && view}
  <div class="scrim" role="presentation">
    <div class="card" role="dialog" aria-modal="true" aria-labelledby="style-popup-title">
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
        To write it, Hams shows about 40 of your recent messages to Hams cloud, once. Email addresses, links and long numbers are hidden first. Only a short description is kept, and it is saved to your account so your other devices can write like you too. After that, each Rewrite as My style also sends a few of your short messages as examples, with the same things hidden. You can turn that off under Styles.
        You need no key. After this, Rewrite as My style sends the dictation you pick to Hams cloud too. Your dictations aren't sent on their own.
        {#if view.own_backup}Only if Hams cloud's daily limit is used up, your own AI does these instead.{/if}
      </p>
      {#if error}<p class="danger-text small">{error}</p>{/if}

      <div class="actions">
        <button class="primary" onclick={make} disabled={working}>{#if working}<span class="spinner"></span>Making your style…{:else}Make my style{/if}</button>
        <button class="ghost" onclick={later} disabled={working}>Not now</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .scrim { position: fixed; inset: 0; z-index: 50; display: flex; align-items: center; justify-content: center; padding: 24px; background: rgb(0 0 0 / 0.38); animation: fade 160ms ease-out; }
  .card { width: min(460px, 100%); max-height: 100%; overflow-y: auto; display: flex; flex-direction: column; gap: 12px; padding: 24px; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface); box-shadow: 0 16px 48px rgb(0 0 0 / 0.22); animation: rise 200ms ease-out; }
  h2 { margin: 0; font-size: var(--fs-section); font-weight: 600; letter-spacing: -0.01em; }
  p { margin: 0; }
  .tag { align-self: flex-start; font-size: var(--fs-small); font-weight: 500; color: var(--data); }
  .facts { display: flex; flex-direction: column; gap: 4px; padding: 10px 14px; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--raised); }
  .data { color: var(--data); }
  .actions { display: flex; flex-direction: column; gap: 6px; margin-top: 6px; }
  .actions .primary { width: 100%; }
  .actions .ghost { border: none; background: transparent; color: var(--muted); }
  @keyframes fade { from { opacity: 0; } }
  @keyframes rise { from { transform: translateY(8px); opacity: 0; } }
  @media (prefers-reduced-motion: reduce) {
    .scrim, .card { animation: none; }
  }
</style>
