<script lang="ts">
  // Explains My style, as a card on Home once someone has dictated enough to care.
  // It was a pop-up over the app on the first launch, before there was anything to show.
  import { app } from "../lib/state.svelte";
  import { introSeen, markIntroSeen, showIntroCard } from "../lib/stylepopups";

  let { dictations }: { dictations: number } = $props();

  let done = $state(introSeen());
  const show = $derived(!!app.settings && showIntroCard({ learning: app.settings.learn_style, dictations, introSeen: done }));

  function gotIt() {
    markIntroSeen();
    done = true;
  }

  async function turnOff() {
    gotIt();
    if (await app.save({ learn_style: false })) app.notify("Hams won't learn from you. You can change this under Styles, My style.");
  }
</script>

{#if show}
  <section class="panel intro" aria-labelledby="style-intro-title">
    <h2 id="style-intro-title">Hams can learn how you write</h2>
    <p class="muted">So it fixes your mistakes and still sounds like you, not like a robot.</p>
    <div class="example" aria-label="An example">
      <span class="small muted">You say</span><span>hey can u send the file tmrw</span>
      <span class="small muted">Fix</span><span>Hey, can you send the file tomorrow?</span>
      <span class="small mine">Mine</span><span class="mine">hey can you send the file tomorrow</span>
    </div>
    <ul class="small muted">
      <li>It learns from what you dictate, on this computer only. Your phone's keyboard adds what you type there.</li>
      <li>In about a week you can make My style, and use it for dictation or Rewrite.</li>
      <li>Passwords, private fields and code are never learned from. Turn it off any time under Styles, My style.</li>
    </ul>
    <div class="actions">
      <button class="primary" onclick={gotIt}>Sounds good</button>
      <button class="ghost" onclick={turnOff}>Don't learn from me</button>
    </div>
  </section>
{/if}

<style>
  .intro { display: flex; flex-direction: column; gap: 10px; }
  p { margin: 0; }
  .example { display: grid; grid-template-columns: 64px 1fr; gap: 4px 8px; align-items: baseline; padding: 10px 14px; border-radius: var(--radius-card); background: var(--raised); }
  .mine { color: var(--data); font-weight: 500; }
  ul { margin: 0; padding-left: 18px; display: flex; flex-direction: column; gap: 4px; }
  .actions { display: flex; gap: 8px; }
</style>
