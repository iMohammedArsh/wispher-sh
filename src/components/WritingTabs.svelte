<script lang="ts">
  // The head of "Personalise". The three tabs say what each one does, because the
  // names alone don't tell a dictionary word from a snippet from a style.
  import { app, type WritingTab } from "../lib/state.svelte";

  const tabs: { id: WritingTab; label: string; does: string; example: string }[] = [
    { id: "dictionary", label: "Dictionary", does: "How a word is spelled", example: "“tory” → Tauri" },
    { id: "snippets", label: "Snippets", does: "A short phrase types a long text", example: "“my address” → 221B Baker…" },
    { id: "styles", label: "Styles", does: "How the whole message sounds", example: "Casual in chat, formal in email" },
  ];
</script>

<div class="page narrow">
  <header>
    <h1>Personalise</h1>
    <p class="muted">Three ways to make Hams write like you want.</p>
  </header>
  <div class="tabs" role="tablist" aria-label="Personalise">
    {#each tabs as tab (tab.id)}
      <button role="tab" aria-selected={app.route === tab.id} class:on={app.route === tab.id} onclick={() => app.openWriting(tab.id)}>
        <span class="name">{tab.label}{#if tab.id === "dictionary" && app.pendingSuggestions}<span class="pill num">{app.pendingSuggestions} new</span>{/if}</span>
        <span class="does">{tab.does}</span>
        <span class="example">{tab.example}</span>
      </button>
    {/each}
  </div>
</div>

<style>
  .narrow { max-width: 820px; gap: 16px; }
  header p { margin-top: 4px; }
  .tabs { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 10px; }
  button {
    height: auto; padding: 12px 14px; flex-direction: column; align-items: flex-start; gap: 3px;
    text-align: left; white-space: normal; border-color: var(--border); background: transparent;
  }
  button.on { border-color: var(--text); background: var(--surface); }
  .name { display: flex; align-items: center; gap: 8px; font-size: 14px; font-weight: 600; }
  .does { font-size: 13px; font-weight: 400; }
  .example { font-size: 12px; font-weight: 400; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 100%; }
</style>
