<script module lang="ts">
  // Only one picker listens at a time.
  let cancelActive: (() => void) | null = null;
</script>

<script lang="ts">
  // A shortcut set by pressing it. The native listener reads the keys (so Fn and
  // the right-hand modifiers work); without it, the webview does.
  import { api, inTauri, on } from "../lib/ipc";
  import { app } from "../lib/state.svelte";
  import { shortcutLabel } from "../lib/format";
  import { comboFrom, soloKey } from "../lib/shortcut";

  let {
    value,
    onchange,
    optional = false,
    label,
    onidle,
    lit = false,
  }: {
    value: string;
    onchange: (next: string) => void | Promise<unknown>;
    /** Can be turned off. */
    optional?: boolean;
    /** What the shortcut does, for screen readers. */
    label: string;
    /** Recording ended, with or without a new shortcut. */
    onidle?: () => void;
    /** The key is being held right now. */
    lit?: boolean;
  } = $props();

  let recording = $state(false);
  let candidate: string | null = null;
  let unlisten: (() => void) | undefined;

  const mac = $derived(app.platform === "macos");
  const native = $derived(inTauri && app.permissions?.hotkeys !== "off");
  const quickPicks = $derived((mac ? ["RightAlt", "Fn", "RightMeta"] : ["RightCtrl", "Ctrl+Shift+Space"]).filter((k) => k !== value));
  const shown = (v: string) => shortcutLabel(v, app.platform);

  async function start() {
    cancelActive?.();
    cancelActive = stop;
    recording = true;
    candidate = null;
    if (native) {
      const off = await on<string | null>("shortcut-captured", (shortcut) => void done(shortcut));
      unlisten = off;
      if (!recording) return off();
      await api.shortcutCaptureStart();
    }
  }

  function stop() {
    if (!recording) return;
    recording = false;
    unlisten?.();
    unlisten = undefined;
    cancelActive = null;
    void api.shortcutCaptureStop().catch(() => {});
    onidle?.();
  }

  async function done(shortcut: string | null) {
    if (!recording) return;
    stop();
    if (shortcut !== null && shortcut !== value) await onchange(shortcut);
    onidle?.();
  }

  function keydown(e: KeyboardEvent) {
    if (!recording) return;
    e.preventDefault();
    if (native) return;
    if (e.key === "Escape") return stop();
    const combo = comboFrom(e);
    candidate = combo ? null : soloKey(e.code);
    if (combo) void done(combo);
  }

  function keyup(e: KeyboardEvent) {
    if (recording && !native && candidate && candidate === soloKey(e.code)) void done(candidate);
  }

  $effect(() => () => stop());
</script>

<svelte:window onkeydown={keydown} onkeyup={keyup} onblur={stop} />

<div class="picker">
  {#if recording}
    <span class="waiting" role="status">Press a key or combination…</span>
    <button class="small" onclick={stop}>Cancel</button>
  {:else}
    {#if value}<kbd class:lit>{shown(value)}</kbd>{:else}<span class="muted">Off</span>{/if}
    <button class="small" onclick={start} aria-label="{value ? 'Change' : 'Set'} the {label} shortcut">{value ? "Change" : "Set"}</button>
    {#if optional && value}
      <button class="ghost small" onclick={() => onchange("")} aria-label="Turn off the {label} shortcut">Turn off</button>
    {/if}
  {/if}
</div>
{#if recording}
  <div class="picks">
    <span class="small muted">
      Or choose:
    </span>
    {#each quickPicks as pick (pick)}
      <button class="ghost small" onclick={() => done(pick)}>{shown(pick)}</button>
    {/each}
    <span class="small muted">
      A key on its own must be on the right side{mac ? " or Fn" : ""}. Esc cancels.{#if !native && mac} Fn needs Accessibility first.{/if}
    </span>
  </div>
{/if}

<style>
  .picker { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; min-height: var(--control-height); }
  kbd { height: 28px; padding: 0 10px; font-size: 13px; }
  kbd.lit { background: var(--data); border-color: var(--data); color: var(--primary-ink); }
  .waiting { border: 1px dashed var(--data); border-radius: var(--radius-control); padding: 4px 10px; font-size: 13px; }
  .picks { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; margin-top: 6px; }
</style>
