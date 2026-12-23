<script lang="ts">
  // The garland of lights and the falling snow. xmas.css shows them only when
  // boot.js has set `.xmas`. The snow stops when the tab is hidden, never starts under reduced motion,
  // and can be switched off.
  import { animated } from "../lib/scroll";
  import { snow } from "../lib/snow.svelte";
  import Lights from "./Lights.svelte";

  type Flake = { x: number; y: number; r: number; alpha: number; fall: number; sway: number; speed: number; phase: number };

  let canvas: HTMLCanvasElement;

  $effect(() => {
    try {
      snow.off = localStorage.getItem("hams-snow") === "off";
    } catch {
      // Storage can be blocked. The snow then comes back on the next visit.
    }
  });

  function toggle() {
    snow.off = !snow.off;
    try {
      localStorage.setItem("hams-snow", snow.off ? "off" : "on");
    } catch {
      // Nothing to remember it with.
    }
  }

  $effect(() => {
    const root = document.documentElement;
    const ctx = canvas.getContext("2d");
    if (snow.off || !ctx || !root.classList.contains("xmas") || !animated()) return;

    let w = 0;
    let h = 0;
    let flakes: Flake[] = [];
    let dot: HTMLCanvasElement;
    let frame = 0;
    let last = 0;

    // One soft round flake, made once and stamped at every size.
    const makeDot = () => {
      const colour = getComputedStyle(root).getPropertyValue("--snow").trim() || "#ffffff";
      dot = document.createElement("canvas");
      dot.width = dot.height = 32;
      const g = dot.getContext("2d")!;
      const fade = g.createRadialGradient(16, 16, 0, 16, 16, 16);
      fade.addColorStop(0, colour);
      fade.addColorStop(0.55, colour + "e0");
      fade.addColorStop(1, colour + "00");
      g.fillStyle = fade;
      g.fillRect(0, 0, 32, 32);
    };

    const make = (y: number): Flake => {
      // Nearer flakes are bigger, brighter and quicker.
      const depth = Math.random() ** 2;
      return { x: Math.random() * w, y, r: 1.4 + depth * 3.2, alpha: 0.45 + depth * 0.5, fall: 16 + depth * 34, sway: 5 + Math.random() * 12, speed: 0.4 + Math.random() * 0.7, phase: Math.random() * 6.3 };
    };

    const size = () => {
      const ratio = Math.min(devicePixelRatio || 1, 2);
      w = root.clientWidth;
      h = innerHeight;
      canvas.width = w * ratio;
      canvas.height = h * ratio;
      ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
      makeDot();
      flakes = Array.from({ length: Math.min(110, Math.round((w * h) / 12000)) }, () => make(Math.random() * h));
    };

    const draw = (now: number) => {
      const dt = Math.min(0.05, (now - last) / 1000);
      last = now;
      const t = now / 1000;
      ctx.clearRect(0, 0, w, h);
      for (const f of flakes) {
        f.x += Math.sin(t * f.speed + f.phase) * f.sway * dt;
        f.y += f.fall * dt;
        if (f.y > h + 8) Object.assign(f, make(-8));
        if (f.x > w + 8) f.x = -6;
        else if (f.x < -8) f.x = w + 6;
        ctx.globalAlpha = f.alpha;
        ctx.drawImage(dot, f.x - f.r, f.y - f.r, f.r * 2, f.r * 2);
      }
      frame = requestAnimationFrame(draw);
    };
    const scheme = matchMedia("(prefers-color-scheme: dark)");

    size();
    last = performance.now();
    frame = requestAnimationFrame(draw);
    addEventListener("resize", size);
    scheme.addEventListener("change", size);
    return () => {
      cancelAnimationFrame(frame);
      removeEventListener("resize", size);
      scheme.removeEventListener("change", size);
      ctx.clearRect(0, 0, w, h);
    };
  });
</script>

<div class="xmas-only">
  <Lights />
  <canvas class="snow" bind:this={canvas} aria-hidden="true"></canvas>
  <button class="snow-switch" type="button" onclick={toggle}>
    <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 1v14M2 4.5l12 7M2 11.5l12-7" /></svg>
    <span>{snow.off ? "Let it snow" : "Stop the snow"}</span>
  </button>
</div>
