<script lang="ts">
  // "Learn Hams": what to try once Hams works. Each row ticks itself when the person has
  // done it (see lib/guide.ts). Read from this computer only; nothing is sent anywhere.
  import { api } from "../lib/ipc";
  import { app } from "../lib/state.svelte";
  import { shortcutLabel } from "../lib/format";
  import { guideHidden, guideProgress, handsFreeSeen, setGuideHidden, type Evidence } from "../lib/guide";
  import Icon from "./Icon.svelte";

  let history = $state.raw<{ text: string; app: string }[]>([]);
  let dictionaryCount = $state(0);
  let handsFree = $state(false);
  let hidden = $state(guideHidden());
  let loaded = $state(false);

  $effect(() => {
    void app.dataVersion;
    void app.status.locked;
    handsFree = handsFreeSeen();
    Promise.all([
      api.historyRecent(200).then((h) => (history = h.map((i) => ({ text: i.text, app: i.app })))),
      api.dictionary().then((d) => (dictionaryCount = d.length)),
    ])
      .catch(() => {})
      .finally(() => (loaded = true));
  });

  const evidence = $derived<Evidence>({
    dictations: history.length,
    handsFreeUsed: handsFree,
    texts: history.map((h) => h.text),
    apps: history.map((h) => h.app),
    dictionaryCount,
    doubleTapLock: app.settings?.double_tap_lock ?? true,
  });
  const key = $derived(app.settings ? shortcutLabel(app.settings.dictate_shortcut, app.platform) : "the shortcut");
  const guide = $derived(guideProgress(evidence, key));

  function hide() {
    setGuideHidden(true);
    hidden = true;
  }
  function show() {
    setGuideHidden(false);
    hidden = false;
  }
</script>

{#if loaded && hidden && !guide.finished}
  <button class="ghost small bring-back" onclick={show}>Show the Hams guide ({guide.done} of {guide.total} done)</button>
{:else if loaded && !hidden}
  <section class="panel learn" aria-labelledby="learn-title">
    {#if guide.finished}
      <div class="head">
        <h2 id="learn-title">You know Hams</h2>
        <button class="ghost small" onclick={hide}>Close</button>
      </div>
      <p class="muted">You have tried everything on the list.</p>
    {:else}
      <div class="head">
        <h2 id="learn-title">Learn Hams</h2>
        <span class="muted num">{guide.done} of {guide.total}</span>
        <button class="ghost small" onclick={hide}>Hide</button>
      </div>
      <div class="progress" aria-hidden="true"><span style:width="{(guide.done / guide.total) * 100}%"></span></div>
      <ol class="lessons">
        {#each guide.lessons as lesson (lesson.id)}
          <li class:done={lesson.done}>
            <span class="mark" aria-hidden="true">{#if lesson.done}<Icon name="check" size={13} />{/if}</span>
            <span class="grow">
              <strong>{lesson.title}<span class="sr"> {lesson.done ? "(done)" : "(to do)"}</span></strong>
              {#if !lesson.done}<span class="muted">{lesson.how}</span>{/if}
            </span>
            {#if !lesson.done && lesson.go}
              <button onclick={() => (app.route = lesson.go!.route)}>{lesson.go.label}</button>
            {/if}
          </li>
        {/each}
      </ol>
    {/if}
  </section>
{/if}

<style>
  .learn { display: flex; flex-direction: column; gap: 14px; padding: 18px var(--pad); }
  .bring-back { align-self: flex-start; }
  .head { display: flex; align-items: baseline; gap: 12px; }
  .head h2 { margin: 0; flex: 1; }
  .progress { height: 4px; border-radius: 999px; background: var(--rule); overflow: hidden; }
  .progress span { display: block; height: 100%; background: var(--data); border-radius: inherit; }
  .lessons { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; }
  .lessons li { display: flex; align-items: center; gap: 12px; padding: 12px 0; border-top: 1px solid var(--rule); }
  .lessons li:first-child { border-top: none; padding-top: 0; }
  .lessons strong { display: block; font-weight: 500; }
  .lessons .muted { font-size: 13px; }
  .mark {
    width: 22px; height: 22px; border-radius: 50%; flex: none; display: grid; place-items: center;
    border: 1px solid var(--control); color: var(--muted);
  }
  .done .mark { background: var(--data); border-color: var(--data); color: #fff; }
  .done strong { color: var(--muted); font-weight: 400; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
</style>
