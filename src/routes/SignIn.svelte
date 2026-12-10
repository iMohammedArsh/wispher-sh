<script lang="ts">
  // Shown instead of the app until someone signs in. An email code, or Google.
  import { api, errorText } from "../lib/ipc";
  import { app } from "../lib/state.svelte";
  import Mark from "../components/Mark.svelte";

  const RESEND_AFTER = 60;

  let step = $state<"email" | "code">("email");
  let email = $state("");
  let code = $state("");
  let news = $state(false);
  let busy = $state(false);
  let google = $state(false);
  let error = $state("");
  let wait = $state(0);

  $effect(() => {
    if (wait <= 0) return;
    const timer = setTimeout(() => (wait -= 1), 1000);
    return () => clearTimeout(timer);
  });

  const device = $derived(app.platform === "macos" ? "Mac" : "computer");

  async function attempt(action: () => Promise<void>) {
    if (busy) return;
    busy = true;
    error = "";
    try {
      await action();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  const sendCode = () =>
    attempt(async () => {
      await api.accountEmailStart(email.trim());
      step = "code";
      code = "";
      wait = RESEND_AFTER;
    });

  const verify = () => attempt(async () => app.signedIn(await api.accountEmailVerify(email.trim(), code), news));

  async function continueWithGoogle() {
    google = true;
    await attempt(async () => app.signedIn(await api.accountGoogle(), news));
    google = false;
  }

  function typed() {
    code = code.replace(/\D/g, "").slice(0, 6);
    if (code.length === 6) void verify();
  }
</script>

{#snippet googleButton(primary: boolean)}
  {#if google}
    <div class="waiting">
      <span class="muted">Finish signing in in your browser…</span>
      <button class="ghost small" onclick={() => void api.accountGoogleCancel()}>Cancel</button>
    </div>
  {:else}
    <button class={primary ? "primary" : ""} onclick={continueWithGoogle} disabled={busy}>Continue with Google</button>
  {/if}
{/snippet}

<div class="signin">
  <div class="drag" data-tauri-drag-region></div>
  <div class="card">
    <div class="brand"><Mark size={22} /><span>Hams</span></div>

    {#if step === "email"}
      <header>
        <h1>Sign in to Hams</h1>
        <p class="muted">New here? Signing in creates your account.</p>
      </header>

      <!-- Google first: it needs no email, so it still works when the day's email codes are used up. -->
      {#if app.googleSignIn}
        {@render googleButton(true)}
        <div class="or muted" aria-hidden="true"><span>or</span></div>
      {/if}

      <form onsubmit={(e) => { e.preventDefault(); void sendCode(); }}>
        <label class="field">
          <span>Email</span>
          <!-- svelte-ignore a11y_autofocus -->
          <input type="email" autocomplete="email" required autofocus={!app.googleSignIn} bind:value={email} placeholder="you@example.com" />
        </label>
        <button class={app.googleSignIn ? "" : "primary"} type="submit" disabled={busy || !email.trim()}>Email me a code</button>
      </form>

      <label class="news">
        <input type="checkbox" bind:checked={news} />
        <span>Email me about new features</span>
      </label>
    {:else}
      <header>
        <h1>Enter your code</h1>
        <p class="muted">We emailed 6 digits to <strong>{email.trim()}</strong>. It can take a minute; check spam too.</p>
      </header>

      <form onsubmit={(e) => { e.preventDefault(); void verify(); }}>
        <label class="field">
          <span>Code</span>
          <!-- svelte-ignore a11y_autofocus -->
          <input class="code num" type="text" inputmode="numeric" autocomplete="one-time-code" autofocus bind:value={code} oninput={typed} />
        </label>
        <button class="primary" type="submit" disabled={busy || code.length !== 6}>Sign in</button>
      </form>

      <div class="links">
        <button class="ghost small" onclick={() => { step = "email"; error = ""; }}>Use another email</button>
        <button class="ghost small" onclick={sendCode} disabled={busy || wait > 0}>{wait > 0 ? `Send again in ${wait}s` : "Send again"}</button>
      </div>

      <!-- Shown to everyone once the wait is over, so it says nothing about which addresses have accounts. -->
      {#if app.googleSignIn && wait <= 0}
        <p class="muted hint">No email yet? You can skip the code.</p>
        {@render googleButton(false)}
      {/if}
    {/if}

    {#if error}<p class="error" role="alert">{error}</p>{/if}

    <p class="promise muted">Your voice and what you dictate are never sent to your account. It holds your email and your signed-in devices. Once signed in, dictation on this {device} works offline.</p>
  </div>
</div>

<style>
  .signin { min-height: 100vh; display: grid; place-items: center; padding: 32px 20px; background: var(--ground); }
  .drag { position: fixed; inset: 0 0 auto; height: 38px; }
  .card { width: min(360px, 100%); display: flex; flex-direction: column; gap: 16px; background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius-card); padding: 28px; }
  .brand { display: flex; align-items: center; gap: 8px; font-weight: 600; font-size: 16px; }
  header p { margin: 6px 0 0; }
  form { display: flex; flex-direction: column; gap: 10px; }
  input[type="email"] { height: var(--control-height); padding: 0 10px; border: 1px solid var(--control); border-radius: var(--radius-control); background: var(--surface); }
  .code { font-size: 20px; letter-spacing: 0.3em; text-align: center; height: 44px; }
  .news { display: flex; align-items: center; gap: 8px; font-size: 13px; cursor: pointer; }
  .waiting, .links { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .waiting { font-size: 13px; }
  .or { display: flex; align-items: center; gap: 10px; font-size: 12px; }
  .or::before, .or::after { content: ""; flex: 1; border-top: 1px solid var(--rule); }
  .hint { margin: 0; font-size: 13px; }
  .error { margin: 0; color: var(--negative); font-size: 13px; }
  .promise { margin: 0; font-size: 12px; border-top: 1px solid var(--rule); padding-top: 14px; }
</style>
