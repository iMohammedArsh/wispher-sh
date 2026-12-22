<script lang="ts">
  // Hams cloud's words in this 5-hour session and this week, like Claude's usage meters. One pool
  // for the account, so the phone and this Mac show the same numbers. Only while Hams cloud is in use.
  import { onMount } from "svelte";
  import { api, errorText, type CloudUsage } from "../lib/ipc";
  import { app } from "../lib/state.svelte";
  import { wait } from "../lib/usage";
  import UsageBar from "./UsageBar.svelte";

  let usage = $state<CloudUsage | null>(null);
  let error = $state("");
  let now = $state(Math.floor(Date.now() / 1000));

  async function load(refresh: boolean) {
    try {
      usage = await api.cloudUsage(refresh);
      error = "";
    } catch (e) {
      // The numbers from the last look stay; only say so when there are none.
      if (!usage) error = errorText(e);
    }
  }

  onMount(() => {
    void load(false);
    void load(true);
    // The countdowns tick on their own, without asking the server.
    const tick = setInterval(() => (now = Math.floor(Date.now() / 1000)), 30_000);
    return () => clearInterval(tick);
  });

  let resetting = $state(false);
  async function reset() {
    resetting = true;
    try {
      usage = await api.cloudUsageReset();
      app.notify("Usage reset");
    } catch (e) {
      app.notify(errorText(e), "error");
    } finally {
      resetting = false;
    }
  }

  // A dictation just ended: if it ran on Hams cloud the words moved, so look again soon.
  $effect(() => {
    if (app.dataVersion === 0) return;
    const timer = setTimeout(() => void load(true), 1500);
    return () => clearTimeout(timer);
  });

  const old = $derived(usage && usage.fetched_at && now - usage.fetched_at > 15 * 60 ? wait(now - usage.fetched_at) : "");
</script>

<div class="usage stack" aria-label="Hams cloud usage">
  {#if usage}
    <UsageBar title="This session" meter={usage.session} {now} />
    <UsageBar title="This week" meter={usage.week} {now} />
    {#if old}<p class="small faint">As of {old} ago</p>{/if}
    <p class="small muted">The same words on your phone and this {app.words.computer}. Speech on this computer and your own AI key are unlimited.</p>
    <!-- Only the server's list of testing accounts gets this. -->
    {#if usage.can_reset}<div><button class="small" onclick={reset} disabled={resetting}>{resetting ? "Resetting…" : "Reset usage (testing)"}</button></div>{/if}
  {:else if error}
    <p class="small error" role="alert">{error}</p>
  {:else}
    <p class="small muted">Looking…</p>
  {/if}
</div>

<style>
  .usage { display: grid; gap: 16px; }
  p { margin: 0; }
</style>
