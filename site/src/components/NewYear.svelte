<script lang="ts">
  // Fireworks for the New Year, over the page. Scrolling lights them, so does a tap on an empty part, every
  // fifth one spells an "um" and strikes it out, and the foot of the page has a finale.
  // newyear.css shows all this only when boot.js has set `.newyear`. Nothing flies under reduced motion,
  // and the fireworks can be switched off.
  import { countdown, FILLERS, joke, RESOLUTION, scrolled } from "../lib/fireworks";
  import { party } from "../lib/party.svelte";
  import { animated } from "../lib/scroll";
  import { createSky, pick } from "../lib/sky";

  let canvas: HTMLCanvasElement;
  let count = $state("");
  let said = $state<{ line?: string; resolution?: boolean } | null>(null);
  let hush: ReturnType<typeof setTimeout>;

  function say(what: NonNullable<typeof said>, ms = 4200) {
    clearTimeout(hush);
    said = what;
    hush = setTimeout(() => (said = null), ms);
  }

  $effect(() => {
    if (!document.documentElement.classList.contains("newyear")) return;
    try {
      party.off = localStorage.getItem("hams-fireworks") === "off";
    } catch {
      // Storage can be blocked. The fireworks then come back on the next visit.
    }
    const tick = () => (count = countdown(new Date()));
    tick();
    const clock = setInterval(tick, 1000);
    return () => {
      clearInterval(clock);
      clearTimeout(hush);
    };
  });

  function toggle() {
    party.off = !party.off;
    said = null;
    try {
      localStorage.setItem("hams-fireworks", party.off ? "off" : "on");
    } catch {
      // Nothing to remember it with.
    }
  }

  $effect(() => {
    const root = document.documentElement;
    const ctx = canvas.getContext("2d");
    if (party.off || !ctx || !root.classList.contains("newyear") || !animated()) return;

    let w = 0;
    let h = 0;
    let lit = 0;
    let gone = 0;
    const later = new Set<ReturnType<typeof setTimeout>>();
    const sky = createSky(canvas, ctx, { onBang: counted });

    const after = (ms: number, run: () => void) => {
      const timer = setTimeout(() => {
        later.delete(timer);
        run();
      }, ms);
      later.add(timer);
    };

    const size = () => {
      w = root.clientWidth;
      h = innerHeight;
      sky.size(w, h);
    };

    function counted() {
      const line = joke(++gone);
      // The resolution at the foot of the page is left to be read.
      if (line && !said?.resolution) say({ line });
    }

    // The night sky has its own show; this one waits while it fills the screen.
    const atNight = () => {
      const night = document.getElementById("night")?.getBoundingClientRect();
      return !!night && night.top < innerHeight / 2 && night.bottom > innerHeight / 2;
    };

    // Mostly toward the sides, so the words being read stay clear.
    function launch() {
      if (sky.rockets() >= 5 || atNight()) return;
      const side = Math.random() < 0.5 ? 0.06 : 0.68;
      const x = w * (side + Math.random() * 0.26);
      const y = h * (0.14 + Math.random() * 0.34);
      if (++lit % 5) return sky.rocket(x, y);
      sky.rocket(x, y, () => {
        sky.write([pick(FILLERS)], { x, y, tall: Math.min(96, w / 5), hold: 1.1, strike: true });
        counted();
        if (lit === 5) say({ line: "That was your “um”. Hams blows those up." });
      });
    }

    let was = scrollY;
    let saved = 0;
    const onScroll = () => {
      const got = scrolled(saved, scrollY - was);
      was = scrollY;
      saved = got.saved;
      if (atNight()) return;
      for (let i = 0; i < got.rockets; i++) after(i * 140, launch);
    };

    // A tap on anything that does something is left alone, and so is selecting words.
    const onClick = (e: MouseEvent) => {
      const at = e.target as Element;
      if (at.closest("a, button, input, textarea, select, label, summary, dialog, [role='button'], #night") || String(getSelection())) return;
      sky.rocket(e.clientX, e.clientY);
    };

    // The finale at the foot of the page: a volley, then a resolution.
    const end = document.getElementById("get");
    const finale = new IntersectionObserver(
      (entries) => {
        if (!entries.some((entry) => entry.isIntersecting)) return;
        finale.disconnect();
        for (let i = 0; i < 9; i++) after(i * 150, () => sky.rocket(w * (0.08 + ((i * 3) % 7) * 0.14), h * (0.12 + Math.random() * 0.3)));
        after(1800, () => say({ resolution: true }, 7000));
      },
      { threshold: 0.4 },
    );

    size();
    // A welcome, for whoever arrives at the top.
    if (scrollY < 100) for (let i = 0; i < 3; i++) after(700 + i * 260, launch);
    if (end) finale.observe(end);
    addEventListener("scroll", onScroll, { passive: true });
    addEventListener("click", onClick);
    addEventListener("resize", size);
    return () => {
      later.forEach(clearTimeout);
      finale.disconnect();
      removeEventListener("scroll", onScroll);
      removeEventListener("click", onClick);
      removeEventListener("resize", size);
      sky.stop();
    };
  });
</script>

<div class="newyear-only">
  <canvas class="sky" bind:this={canvas} aria-hidden="true"></canvas>
  <div class="ny-bar">
    <a class="ny-count" href="#night">{count}</a>
    <button class="ny-switch" type="button" onclick={toggle}>{party.off ? "Light them up" : "Stop the fireworks"}</button>
  </div>
  {#if said}
    {#key said}
      <div class="ny-say" role="status">
        {#if said.resolution}
          <p class="ny-heard">{RESOLUTION.heard}</p>
          <p class="ny-written">{RESOLUTION.written}</p>
          <p class="ny-note">{RESOLUTION.note}</p>
        {:else}
          <p>{said.line}</p>
        {/if}
      </div>
    {/key}
  {/if}
</div>
