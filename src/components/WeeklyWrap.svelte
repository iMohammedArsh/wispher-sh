<script lang="ts">
  // The weekly wrap: the words said most, in which languages, and how often each style was
  // used. It covers the week that closed on Friday and stays until the next one.
  import { api, type StyleInfo, type Wrap } from "../lib/ipc";
  import { app } from "../lib/state.svelte";
  import { groupedNumber } from "../lib/format";
  import { languageLabel, styleRows, timesLabel, weekRange } from "../lib/wrap";

  let wrap = $state.raw<Wrap | null>(null);
  let styles = $state.raw<StyleInfo[]>([]);

  $effect(() => {
    void app.dataVersion;
    api.weeklyWrap().then((w) => (wrap = w)).catch(() => {});
    api.styles().then((s) => (styles = s)).catch(() => {});
  });

  const label = (id: string) => (id === "mine" ? "My style" : (styles.find((s) => s.id === id)?.label ?? id));
</script>

{#if wrap && (wrap.dictations > 0 || wrap.styles.length)}
  <section class="panel wrap" aria-labelledby="wrap-title">
    <div class="section-head">
      <h2 id="wrap-title">Last week, wrapped</h2>
      <span class="aside">{weekRange(wrap.from, wrap.to)}</span>
    </div>
    <p class="total"><strong class="num">{groupedNumber(wrap.words)}</strong> <span class="muted">words spoken</span></p>

    <div class="cols">
      <div>
        <h3>Words you said most</h3>
        {#each wrap.languages as language (language.codes.join())}
          <div class="language">
            <p class="head"><span>{languageLabel(language.codes)}</span><span class="muted num">{timesLabel(language.times)}</span></p>
            {#if language.words.length}
              <p class="words">{#each language.words as word (word)}<span>{word}</span>{/each}</p>
            {:else}
              <p class="muted small">No word came up twice.</p>
            {/if}
          </div>
        {/each}
      </div>
      <div>
        <h3>Styles you used</h3>
        <ul>
          {#each styleRows(wrap.styles) as style (style.name)}
            <li><span>{label(style.name)}</span><span class="muted num">{timesLabel(style.count)}</span></li>
          {/each}
        </ul>
      </div>
    </div>
    <p class="small muted">Counted on this {app.words.computer}. Your words are never sent for it.</p>
  </section>
{/if}

<style>
  .wrap { display: flex; flex-direction: column; gap: 14px; }
  .total strong { font-size: 32px; font-weight: 600; letter-spacing: -0.02em; }
  .cols { display: grid; grid-template-columns: minmax(0, 3fr) minmax(0, 2fr); gap: 28px; }
  h3 { margin: 0 0 8px; font-size: 12px; font-weight: 500; color: var(--muted); }
  .head, li { display: flex; justify-content: space-between; align-items: baseline; gap: 12px; }
  .language + .language { margin-top: 12px; border-top: 1px solid var(--rule); padding-top: 12px; }
  .words { display: flex; flex-wrap: wrap; align-items: baseline; gap: 4px 14px; margin-top: 4px; font-size: 15px; user-select: text; }
  .words span:first-child { font-size: 22px; font-weight: 600; color: var(--data); }
  ul { list-style: none; margin: 0; padding: 0; }
  li { padding: 6px 0; border-top: 1px solid var(--rule); }
  li:first-child { border-top: none; padding-top: 0; font-weight: 500; }
  @media (max-width: 760px) { .cols { grid-template-columns: 1fr; } }
</style>
