<script lang="ts">
  // The words Hams should get right. A row leads with the word as it will be written,
  // because that is what people look for; what Hams hears sits under it.
  import { api, type DictionaryEntry, type Suggestion } from "../lib/ipc";
  import { app } from "../lib/state.svelte";
  import Icon from "../components/Icon.svelte";
  import ConfirmButton from "../components/ConfirmButton.svelte";
  import { missingWords, powerSectorWords } from "../lib/wordpacks";

  let entries = $state.raw<DictionaryEntry[]>([]);
  let suggestions = $state.raw<Suggestion[]>([]);
  let loaded = $state(false);
  let word = $state("");
  let heardAs = $state("");
  let filter = $state("");
  let order = $state<"new" | "az">("new");
  /** The word just added, so it can be pointed out in the list. */
  let fresh = $state("");

  async function load() {
    [entries, suggestions] = await Promise.all([api.dictionary(), api.suggestions()]);
    loaded = true;
  }

  $effect(() => {
    void app.dataVersion;
    load().catch(() => {});
  });

  const written = (e: DictionaryEntry) => e.replacement ?? e.term;
  const shown = $derived(
    entries
      .filter((e) => !filter || `${e.term} ${e.replacement ?? ""}`.toLowerCase().includes(filter.trim().toLowerCase()))
      // Ids only grow, so the newest word has the highest.
      .slice()
      .sort((a, b) => (order === "new" ? b.id - a.id : written(a).localeCompare(written(b)))),
  );
  const sourceLabel: Record<string, string> = { user: "Added by you", learned: "Learned from an edit", imported: "From Hams v1" };

  const packWords = $derived(missingWords(powerSectorWords, entries));

  async function addPack() {
    await app.run(async () => {
      for (const word of packWords) await api.dictionaryUpsert(word, null);
    }, `Added ${packWords.length} power-sector words`);
    await load();
  }

  async function add(event: SubmitEvent) {
    event.preventDefault();
    const write = word.trim();
    const heard = heardAs.trim();
    if (!write) return;
    const fix = heard !== "" && heard !== write;
    try {
      await api.dictionaryUpsert(fix ? heard : write, fix ? write : null);
    } catch (error) {
      // What was typed stays, to try again.
      return app.run(() => Promise.reject(error));
    }
    app.notify(`Added “${write}”`);
    word = "";
    heardAs = "";
    filter = "";
    order = "new";
    fresh = write;
    await load();
  }

  async function resolve(s: Suggestion, approve: boolean) {
    await app.run(() => api.resolveSuggestion(s.id, approve), approve ? `Hams will write “${s.correct}”` : undefined);
    if (approve) fresh = s.correct;
    await load();
  }
</script>

<div class="page narrow">
  {#if suggestions.length}
    <section aria-labelledby="suggest-title">
      <div class="section-head">
        <h2 id="suggest-title">Waiting for you <span class="count num">{suggestions.length}</span></h2>
        <span class="aside">From your corrections. Not used until you add it.</span>
      </div>
      <ul class="panel flush rows">
        {#each suggestions as s (s.id)}
          <li class="row">
            <span class="grow"><span class="fix">{s.correct}</span><span class="small muted block">Hams heard “{s.heard}” · {s.count === 1 ? "seen once" : `seen ${s.count} times`}</span></span>
            <button class="small" onclick={() => resolve(s, false)}>Dismiss</button>
            <button class="small primary" onclick={() => resolve(s, true)}>Add</button>
          </li>
        {/each}
      </ul>
    </section>
  {/if}

  <form class="panel add" onsubmit={add}>
    <label class="field grow">
      <span>Word or name</span>
      <input type="text" bind:value={word} placeholder="Tauri" spellcheck="false" />
    </label>
    <label class="field grow">
      <span>If Hams hears it as <span class="hint">optional</span></span>
      <input type="text" bind:value={heardAs} placeholder="tory" spellcheck="false" />
    </label>
    <button class="primary" type="submit" disabled={!word.trim()}><Icon name="plus" />Add</button>
  </form>

  <section aria-labelledby="words-title">
    <div class="section-head">
      <h2 id="words-title">Your words {#if entries.length}<span class="count num">{entries.length}</span>{/if}</h2>
      {#if entries.length > 1}
        <div class="tools">
          <input class="filter" type="search" placeholder="Find a word" bind:value={filter} aria-label="Find a word" />
          <div class="order" role="group" aria-label="Order">
            <button class="small" class:on={order === "new"} aria-pressed={order === "new"} onclick={() => (order = "new")}>Newest</button>
            <button class="small" class:on={order === "az"} aria-pressed={order === "az"} onclick={() => (order = "az")}>A–Z</button>
          </div>
        </div>
      {/if}
    </div>
    {#if loaded && entries.length === 0}
      <p class="empty">Add people's names, product names and terms you use. They help from your next dictation.</p>
    {:else if shown.length === 0 && loaded}
      <p class="empty">No word matches “{filter}”.</p>
    {:else}
      <ul class="panel flush rows">
        {#each shown as e (e.id)}
          <li class="row" class:fresh={written(e) === fresh}>
            <span class="grow">
              <span class="word">{written(e)}</span>
              <span class="small muted block">{e.replacement ? `Written when Hams hears “${e.term}”` : "Listened for, and spelled like this"}</span>
            </span>
            <span class="small muted source">{sourceLabel[e.source] ?? e.source}</span>
            <ConfirmButton small ghost label="Remove {written(e)}" confirm="Remove?" onconfirm={() => app.run(async () => { await api.dictionaryDelete(e.id); await load(); })}><Icon name="trash" size={15} /></ConfirmButton>
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  {#if loaded && packWords.length}
    <section class="panel pack" aria-labelledby="pack-title">
      <div class="grow">
        <h2 id="pack-title">Power-sector words</h2>
        <p class="muted small">{packWords.join(", ")}</p>
      </div>
      <button onclick={addPack}>Add {packWords.length === 1 ? "it" : `all ${packWords.length}`}</button>
    </section>
  {/if}
</div>

<style>
  .narrow { max-width: 820px; }
  .count { font-weight: 400; color: var(--muted); margin-left: 4px; }
  .row { display: flex; align-items: center; gap: 12px; }
  .block { display: block; }
  .word { font-weight: 500; font-size: 15px; user-select: text; }
  .fix { font-weight: 500; font-size: 15px; text-decoration: underline; text-decoration-thickness: 2px; text-decoration-color: var(--data); text-underline-offset: 4px; }
  .fresh { animation: fresh 2.4s ease-out; }
  @keyframes fresh { from, 30% { background: color-mix(in srgb, var(--data) 18%, transparent); } }
  .source { flex: none; }
  .add { display: flex; gap: 12px; align-items: flex-end; padding: 16px var(--pad); }
  .pack { display: flex; gap: 12px; align-items: center; padding: 14px var(--pad); }
  .tools { display: flex; gap: 8px; align-items: center; }
  .filter { width: 180px; min-height: 28px; }
  .order { display: flex; gap: 2px; }
  .order button { border-color: transparent; background: transparent; color: var(--muted); }
  .order button.on { background: var(--active); color: var(--text); }
</style>
