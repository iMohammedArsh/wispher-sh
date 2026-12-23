<script lang="ts">
  // Christmas on top of the page: a string of lights and falling snow. xmas.css shows it only when
  // boot.js has set `.xmas`. The snow reacts to the pointer and to scrolling, stops when the tab is
  // hidden, never starts under reduced motion, and can be switched off.
  import { animated } from "../lib/scroll";

  type Flake = { x: number; y: number; r: number; fall: number; sway: number; phase: number; turn: number };

  let canvas: HTMLCanvasElement;
  let off = $state(false);

  $effect(() => {
    try {
      off = localStorage.getItem("hams-snow") === "off";
    } catch {
      // Storage can be blocked. The snow then comes back on the next visit.
    }
  });

  function toggle() {
    off = !off;
    try {
      localStorage.setItem("hams-snow", off ? "off" : "on");
    } catch {
      // Nothing to remember it with.
    }
  }

  $effect(() => {
    const root = document.documentElement;
    const ctx = canvas.getContext("2d");
    if (off || !ctx || !root.classList.contains("xmas") || !animated()) return;

    let w = 0;
    let h = 0;
    let flakes: Flake[] = [];
    let colour = "";
    let wind = 0;
    let lift = 0;
    let last = 0;
    let frame = 0;
    let lastX: number | undefined;
    let lastScroll = scrollY;

    const make = (y: number): Flake => {
      // Most are small and far away; a few are near, large and drawn as crystals.
      const near = Math.random() < 0.12;
      const r = near ? 5 + Math.random() * 4 : 1.2 + Math.random() * 2.2;
      return { x: Math.random() * w, y, r, fall: 14 + r * 7, sway: 8 + Math.random() * 18, phase: Math.random() * 6.3, turn: (Math.random() - 0.5) * 0.9 };
    };

    const size = () => {
      const ratio = Math.min(devicePixelRatio || 1, 2);
      w = root.clientWidth;
      h = innerHeight;
      canvas.width = w * ratio;
      canvas.height = h * ratio;
      ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
      const count = Math.min(110, Math.round((w * h) / 12000));
      flakes = Array.from({ length: count }, () => make(Math.random() * h));
      colour = getComputedStyle(root).getPropertyValue("--snow").trim() || "#fff";
    };

    const crystal = (f: Flake, angle: number) => {
      ctx.lineWidth = 1.2;
      ctx.beginPath();
      for (let arm = 0; arm < 6; arm++) {
        const a = angle + (arm * Math.PI) / 3;
        const x = Math.cos(a);
        const y = Math.sin(a);
        ctx.moveTo(f.x, f.y);
        ctx.lineTo(f.x + x * f.r, f.y + y * f.r);
        for (const side of [-0.8, 0.8]) {
          ctx.moveTo(f.x + x * f.r * 0.55, f.y + y * f.r * 0.55);
          ctx.lineTo(f.x + x * f.r * 0.55 + Math.cos(a + side) * f.r * 0.35, f.y + y * f.r * 0.55 + Math.sin(a + side) * f.r * 0.35);
        }
      }
      ctx.stroke();
    };

    const draw = (now: number) => {
      const dt = Math.min(0.05, (now - last) / 1000);
      last = now;
      ctx.clearRect(0, 0, w, h);
      ctx.fillStyle = colour;
      ctx.strokeStyle = colour;
      for (const f of flakes) {
        const near = f.r >= 5;
        f.y += (f.fall - lift * (f.r / 4)) * dt;
        f.x += (Math.sin(now / 1400 + f.phase) * f.sway + wind * (f.r / 3)) * dt;
        if (f.y > h + 10) Object.assign(f, make(-10));
        else if (f.y < -12) f.y = h + 8;
        if (f.x > w + 10) f.x = -8;
        else if (f.x < -10) f.x = w + 8;
        ctx.globalAlpha = near ? 0.85 : 0.4 + f.r / 7;
        if (near) crystal(f, f.phase + (now / 1000) * f.turn);
        else {
          ctx.beginPath();
          ctx.arc(f.x, f.y, f.r, 0, Math.PI * 2);
          ctx.fill();
        }
      }
      // Gusts die down by themselves.
      wind *= 0.96;
      lift *= 0.9;
      frame = requestAnimationFrame(draw);
    };

    const move = (e: PointerEvent) => {
      if (lastX !== undefined) wind = Math.max(-120, Math.min(120, wind + (e.clientX - lastX) * 0.6));
      lastX = e.clientX;
    };
    // Scrolling down lets the flakes hang in the air for a moment.
    const scroll = () => {
      lift = Math.max(-60, Math.min(60, (scrollY - lastScroll) * 1.5));
      lastScroll = scrollY;
    };
    const scheme = matchMedia("(prefers-color-scheme: dark)");

    size();
    last = performance.now();
    frame = requestAnimationFrame(draw);
    addEventListener("resize", size);
    addEventListener("pointermove", move, { passive: true });
    addEventListener("scroll", scroll, { passive: true });
    scheme.addEventListener("change", size);
    return () => {
      cancelAnimationFrame(frame);
      removeEventListener("resize", size);
      removeEventListener("pointermove", move);
      removeEventListener("scroll", scroll);
      scheme.removeEventListener("change", size);
      ctx.clearRect(0, 0, w, h);
    };
  });
</script>

<div class="xmas-only">
  <div class="garland" aria-hidden="true">
    {#each { length: 28 } as _, i (i)}<span style:--i={i}><i></i></span>{/each}
  </div>
  <canvas class="snow" bind:this={canvas} aria-hidden="true"></canvas>
  <button class="snow-switch" type="button" onclick={toggle}>
    <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 1v14M2 4.5l12 7M2 11.5l12-7" /></svg>
    <span>{off ? "Let it snow" : "Stop the snow"}</span>
  </button>
</div>
