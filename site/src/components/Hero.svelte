<script lang="ts">
  // The first screen: a very large headline, then the plain words and the download on the left
  // and a Mac on the right that dictates the same few messages over and over, pill and all.
  import { DMG, FRAMES, PLAY_LIVE, PLAY_URL, type Frame, type PillState } from "../lib/content";
  import { reduced } from "../lib/motion";
  import Pair from "./Pair.svelte";
  import Pill from "./Pill.svelte";
  import ProductHunt from "./ProductHunt.svelte";

  type Spoken = Extract<Frame, { raw: string }>;
  const pick = (app: string) => FRAMES.find((f): f is Spoken => "raw" in f && f.app.startsWith(app))!;
  const frames = [pick("Mail"), pick("Slack"), pick("Messages")];
  const CTX: Record<string, string> = { Mail: "To: Priya", Slack: "Message #design", Messages: "iMessage" };

  let index = $state(0);
  let phase = $state<"recording" | "working" | "done">("done");
  let working = $state("Hearing");
  let said = $state(0);
  let stage: HTMLElement;

  const frame = $derived(frames[index]);
  const words = $derived(frame.raw.split(/\s+/));
  const pill = $derived<PillState>(
    phase === "recording"
      ? { kind: "recording", time: `0:0${Math.min(9, Math.max(1, Math.ceil(said / 3)))}` }
      : phase === "working"
        ? { kind: "working", label: working }
        : frame.pill,
  );

  // Record, hear, polish, paste. The first message is already pasted, so the page reads
  // as finished with no script, and with reduced motion it stays that way.
  $effect(() => {
    if (reduced()) return;
    const timers: ReturnType<typeof setTimeout>[] = [];
    let tick: ReturnType<typeof setInterval> | undefined;
    const later = (fn: () => void, ms: number) => timers.push(setTimeout(fn, ms));
    const cycle = (next: number) => {
      const count = frames[next].raw.split(/\s+/).length;
      index = next;
      phase = "recording";
      said = 0;
      tick = setInterval(() => {
        said += 1;
        if (said >= count) clearInterval(tick);
      }, 190);
      const rec = count * 190 + 500;
      later(() => ((phase = "working"), (working = "Hearing")), rec);
      later(() => (working = "Polishing"), rec + 700);
      later(() => (phase = "done"), rec + 1400);
      later(() => cycle((next + 1) % frames.length), rec + 1400 + 4500);
    };
    later(() => cycle(1), 4200);
    return () => {
      timers.forEach(clearTimeout);
      clearInterval(tick);
    };
  });

  // The window leans a few degrees toward the pointer.
  $effect(() => {
    if (!document.documentElement.classList.contains("anim") || !matchMedia("(hover: hover)").matches) return;
    const move = (e: PointerEvent) => {
      const r = stage.getBoundingClientRect();
      stage.style.setProperty("--ry", `${(((e.clientX - r.left) / r.width - 0.5) * 5).toFixed(2)}deg`);
      stage.style.setProperty("--rx", `${((0.5 - (e.clientY - r.top) / r.height) * 4).toFixed(2)}deg`);
    };
    const leave = () => {
      stage.style.setProperty("--ry", "0deg");
      stage.style.setProperty("--rx", "0deg");
    };
    stage.addEventListener("pointermove", move);
    stage.addEventListener("pointerleave", leave);
    return () => {
      stage.removeEventListener("pointermove", move);
      stage.removeEventListener("pointerleave", leave);
    };
  });
</script>

<section class="hero" aria-labelledby="hero-title">
  <div class="wrap">
    <span class="eyebrow">{PLAY_LIVE ? "Voice typing for Mac and Android" : "Voice typing for Mac"}</span>
    <h1 id="hero-title">
      <span class="ln"><span class="w" style="--i:0">Hold</span> <span class="w" style="--i:1">a</span> <span class="w" style="--i:2">key</span> <span class="w" style="--i:3">and</span> <span class="w" style="--i:4">talk.</span></span>
      <span class="ln"><span class="w" style="--i:5">Hams</span> <span class="w" style="--i:6">types</span> <span class="w" style="--i:7">it,</span> <span class="w mk" style="--i:8">clean.</span></span>
    </h1>
    <div class="hero-grid">
      <div class="hero-copy">
        <p class="lead">Your words go to the app you were in, without the ums and the false starts. The speech model runs on your Mac, so your voice stays with you.</p>
        <div class="cta-row">
          <a class="btn primary" href={DMG}>
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 4v11" /><path d="m7 11 5 5 5-5" /><path d="M5 20h14" /></svg>
            Download for Mac
          </a>
          <a class="btn ghost" href="#try">Try it in your browser</a>
        </div>
        <p class="fine">Free. macOS 12 or later, Apple Silicon and Intel. <a href="#get">Install with one line</a> instead.</p>
        <p class="fine phone-line">
          {#if PLAY_LIVE}
            On Android? <a href={PLAY_URL}>Get the voice keyboard on Google Play</a>.
          {:else}
            On Android? The <a href="#android">voice keyboard is coming to Google Play</a>.
          {/if}
        </p>
        <ProductHunt />
      </div>

      <div class="stage" bind:this={stage} data-state={phase} role="img" aria-label="Hams turning a spoken sentence into a clean message in {frame.app.split(' · ')[0]}">
        <div class="win">
          <div class="win-bar"><i></i><i></i><i></i><b>{frame.app}</b></div>
          <div class="compose">
            <div class="ctx">{CTX[frame.app.split(" · ")[0]]}</div>
            <div class="body">{#if phase === "done"}{frame.text}{:else}<span class="caret"></span>{/if}</div>
          </div>
        </div>
        <div class="live" aria-hidden="true">{words.slice(0, said).join(" ")}</div>
        <div class="stage-hw" data-hidden={phase !== "done"}><Pair raw={frame.raw} text={frame.text} /></div>
        <div class="stage-pill"><Pill state={pill} /></div>
      </div>
    </div>
  </div>
</section>
