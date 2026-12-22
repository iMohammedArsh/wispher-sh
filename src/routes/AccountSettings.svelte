<script lang="ts">
  // Settings → Account: who is signed in, on which devices, and the way out.
  import { onMount } from "svelte";
  import { api } from "../lib/ipc";
  import { app } from "../lib/state.svelte";
  import ConfirmButton from "../components/ConfirmButton.svelte";

  const account = $derived(app.account);
  const platforms: Record<string, string> = { macos: "macOS", windows: "Windows", linux: "Linux", android: "Android", ios: "iOS", web: "Web browser" };

  // Another device may have signed in or out; offline just shows what we last knew.
  onMount(() => void api.accountRefresh().catch(() => {}));

  const seen = (seconds: number) => new Date(seconds * 1000).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });

  async function update(action: () => Promise<typeof app.account>, done?: string) {
    await app.run(async () => (app.account = await action()), done);
  }

  // Off unless ticked: signing out alone never deletes anything.
  let wipeHistory = $state(false);

  const leave = (action: () => Promise<void>, done: string) =>
    app.run(async () => {
      await action();
      app.signedOut();
    }, done);
</script>

{#if account}
  <div class="panel stack">
    <div class="who">
      <strong>{account.email}</strong>
      <span class="plan">{account.plan === "free" ? "Free" : account.plan}</span>
    </div>
    <label class="field name">
      <span>Name</span>
      <input type="text" maxlength="100" value={account.name} onchange={(e) => { const name = e.currentTarget.value; void update(() => api.accountSetName(name), "Name saved"); }} />
    </label>
    <label class="switch-row">
      <span class="text"><strong>Product news by email</strong><span>New features now and then. Sign-in and security emails are always sent.</span></span>
      <input class="switch" type="checkbox" role="switch" checked={account.prefs.news} onchange={(e) => { const news = e.currentTarget.checked; void update(() => api.accountSetNews(news)); }} />
    </label>
  </div>

  <section>
    <div class="section-head"><h2>Signed-in devices</h2></div>
    <div class="panel flush">
      <ul class="rows">
        {#each account.devices as device (device.id)}
          <li class="device">
            <span>
              <strong>{device.name}</strong>
              <span class="muted small">{platforms[device.platform] ?? device.platform}{device.platform === "web" ? "" : ` · Hams ${device.app_version}`} · last seen {seen(device.last_used_at)}</span>
            </span>
            {#if device.current}
              <span class="muted small">This device</span>
            {:else}
              <ConfirmButton small onconfirm={() => update(() => api.accountSignOutDevice(device.id), "Signed out")}>Sign out</ConfirmButton>
            {/if}
          </li>
        {/each}
      </ul>
    </div>
  </section>

  <div class="panel stack">
    <p class="muted">Signing out or deleting the account leaves your history, words and settings on this computer, unless you tick the box below.</p>
    <label class="check"><input type="checkbox" bind:checked={wipeHistory} /> Also remove my history from this {app.words.computer}</label>
    <div class="out">
      <button onclick={() => leave(() => api.accountSignOut(wipeHistory), "Signed out")}>Sign out</button>
      <ConfirmButton confirm="Click again to delete for good" onconfirm={() => leave(api.accountDelete, "Account deleted")}>Delete account</ConfirmButton>
    </div>
  </div>
{/if}

<style>
  .stack { display: flex; flex-direction: column; gap: 16px; }
  .who { display: flex; align-items: center; gap: 10px; }
  .who strong { font-weight: 500; overflow-wrap: anywhere; }
  .plan { font-size: 12px; padding: 2px 8px; border-radius: 999px; background: var(--pill-neutral-bg); color: var(--pill-neutral-ink); }
  .name { max-width: 300px; }
  .device { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .device strong { display: block; font-weight: 500; }
  .check { display: flex; gap: 8px; align-items: center; font-size: 13px; }
  .out { display: flex; gap: 8px; justify-content: space-between; flex-wrap: wrap; }
  p { margin: 0; }
</style>
