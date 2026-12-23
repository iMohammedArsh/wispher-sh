<script lang="ts">
  // A pine garland across the top of the page with glass bulbs hanging from it. The bulbs are off until
  // the pointer (or a finger) touches them: a touched one lights, swings, stays on a moment and fades out.
  // Each bulb lit also "types" the next word of a short message, the way Hams types what you say.
  import { animated } from "../lib/scroll";

  type Bulb = { x: number; y: number; colour: string; glow: HTMLCanvasElement; a: number; va: number; level: number; held: number };
  const HEIGHT = 84;
  const COLOURS = ["#ff4d55", "#ffc533", "#25cf84", "#46a6ff", "#ff74c0"];
  /** Seconds a bulb stays fully on after the last touch, and then takes to go out. */
  const HOLD = 3;
  const FADE = 2;
  const MESSAGE = ["Happy", "holidays.", "You", "talk,", "Hams", "types."];

  let canvas: HTMLCanvasElement;
  // Written from the effect below, never read there.
  let typed = $state.raw(0);

  $effect(() => {
    const root = document.documentElement;
    const ctx = canvas.getContext("2d");
    const green = document.createElement("canvas");
    const pine = green.getContext("2d");
    if (!ctx || !pine || !root.classList.contains("xmas")) return;

    let w = 0;
    let bulbs: Bulb[] = [];
    let frame = 0;
    let last = 0;
    let lastX = 0;
    let words = 0;
    let forget: ReturnType<typeof setTimeout>;

    const type = () => {
      clearTimeout(forget);
      typed = words = Math.min(MESSAGE.length, words + 1);
      forget = setTimeout(() => (typed = words = 0), words === MESSAGE.length ? 9000 : 5000);
    };

    const glows = COLOURS.map((colour) => {
      const c = document.createElement("canvas");
      c.width = c.height = 64;
      const g = c.getContext("2d")!;
      const fade = g.createRadialGradient(32, 32, 2, 32, 32, 32);
      fade.addColorStop(0, colour + "dd");
      fade.addColorStop(0.45, colour + "55");
      fade.addColorStop(1, colour + "00");
      g.fillStyle = fade;
      g.fillRect(0, 0, 64, 64);
      return c;
    });

    const bow = (g: CanvasRenderingContext2D, x: number, y: number) => {
      g.fillStyle = "#d92d3a";
      g.beginPath();
      for (const side of [-1, 1]) {
        g.moveTo(x, y);
        g.bezierCurveTo(x + side * 9, y - 10, x + side * 17, y - 3, x + side * 12, y + 3);
        g.bezierCurveTo(x + side * 8, y + 6, x + side * 3, y + 3, x, y);
        g.moveTo(x, y);
        g.lineTo(x + side * 8, y + 18);
        g.lineTo(x + side * 2, y + 15);
      }
      g.fill();
      g.fillStyle = "#ff5a63";
      g.beginPath();
      g.arc(x, y, 3.6, 0, Math.PI * 2);
      g.fill();
    };

    const bulb = (b: Bulb) => {
      ctx.save();
      ctx.translate(b.x, b.y);
      ctx.rotate(b.a);
      if (b.level > 0) {
        const glow = 68;
        ctx.globalAlpha = b.level;
        ctx.drawImage(b.glow, -glow / 2, 15 - glow / 2, glow, glow);
        ctx.globalAlpha = 1;
      }
      ctx.fillStyle = "#c99a3b";
      ctx.fillRect(-4, 0, 8, 6);
      ctx.beginPath();
      ctx.moveTo(-4, 6);
      ctx.bezierCurveTo(-10, 12, -7, 22, 0, 27);
      ctx.bezierCurveTo(7, 22, 10, 12, 4, 6);
      ctx.closePath();
      ctx.fillStyle = b.colour;
      ctx.fill();
      // Off is the same glass, shaded dark; on is lit from inside.
      ctx.fillStyle = `rgb(8 14 12 / ${0.6 * (1 - b.level)})`;
      ctx.fill();
      ctx.fillStyle = `rgb(255 255 255 / ${0.7 * b.level})`;
      ctx.beginPath();
      ctx.ellipse(0, 15, 3.2, 6.5, 0, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = `rgb(255 255 255 / ${0.35 + 0.5 * b.level})`;
      ctx.beginPath();
      ctx.ellipse(-2.6, 12, 1.3, 3.2, 0.35, 0, Math.PI * 2);
      ctx.fill();
      ctx.restore();
    };

    const paint = () => {
      ctx.clearRect(0, 0, w, HEIGHT);
      for (const b of bulbs) bulb(b);
      ctx.drawImage(green, 0, 0, w, HEIGHT);
    };

    const size = () => {
      const ratio = Math.min(devicePixelRatio || 1, 2);
      w = root.clientWidth;
      for (const c of [canvas, green]) {
        c.width = w * ratio;
        c.height = HEIGHT * ratio;
      }
      ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
      pine.setTransform(ratio, 0, 0, ratio, 0, 0);

      const small = w < 640;
      const swags = Math.max(2, Math.round(w / (small ? 150 : 250)));
      const span = w / swags;
      const sag = small ? 14 : 22;
      const per = small ? 3 : 5;
      const dip = (t: number) => 6 + sag * 4 * t * (1 - t);
      bulbs = [];
      pine.lineCap = "round";
      for (let s = 0; s < swags; s++) {
        // Needles, drawn once: short strokes fanning off the line of each swag.
        for (let x = 0; x <= span; x += 2.5) {
          const y = dip(x / span);
          for (let n = 0; n < 3; n++) {
            const angle = Math.random() * Math.PI * 2;
            const length = 5 + Math.random() * 7;
            pine.strokeStyle = ["#0d5c41", "#137a55", "#1f9468"][n];
            pine.lineWidth = 1.3;
            pine.beginPath();
            pine.moveTo(s * span + x, y);
            pine.lineTo(s * span + x + Math.cos(angle) * length, y + Math.sin(angle) * length * 0.6);
            pine.stroke();
          }
        }
        for (let k = 0; k < per; k++) {
          const t = (k + 0.5) / per;
          const i = bulbs.length % COLOURS.length;
          bulbs.push({ x: s * span + t * span, y: dip(t) + 3, colour: COLOURS[i], glow: glows[i], a: 0, va: 0, level: 0, held: 0 });
        }
      }
      // A red bow where two swags meet.
      for (let s = 0; s <= swags; s++) bow(pine, s * span, 8);
      paint();
    };

    // Runs only while a bulb is lit or still swinging.
    const step = (now: number) => {
      const dt = Math.min(0.05, (now - last) / 1000);
      last = now;
      let busy = false;
      for (const b of bulbs) {
        // A damped pendulum.
        b.va += (-38 * b.a - 1.8 * b.va) * dt;
        b.a += b.va * dt;
        if (b.held > 0) {
          b.held -= dt;
          b.level = Math.min(1, b.level + dt * 7);
        } else b.level = Math.max(0, b.level - dt / FADE);
        const swinging = Math.abs(b.a) > 0.004 || Math.abs(b.va) > 0.02;
        if (!swinging) b.a = b.va = 0;
        busy ||= swinging || b.held > 0 || b.level > 0;
      }
      paint();
      frame = busy ? requestAnimationFrame(step) : 0;
    };

    const touch = (e: PointerEvent) => {
      const dx = e.clientX - lastX;
      lastX = e.clientX;
      const y = e.pageY - (canvas.getBoundingClientRect().top + scrollY);
      if (y < 0 || y > HEIGHT) return;
      let hit = false;
      for (const b of bulbs) {
        if (Math.abs(e.clientX - b.x) > 18 || Math.abs(y - b.y - 14) > 24) continue;
        if (animated()) b.va += Math.max(-6, Math.min(6, -dx * 0.3)) || 2.5;
        if (b.held <= 0 && b.level === 0) type();
        b.held = HOLD;
        hit = true;
      }
      if (!hit || frame) return;
      last = performance.now();
      frame = requestAnimationFrame(step);
    };

    size();
    addEventListener("resize", size);
    addEventListener("pointermove", touch, { passive: true });
    addEventListener("pointerdown", touch, { passive: true });
    return () => {
      cancelAnimationFrame(frame);
      clearTimeout(forget);
      removeEventListener("resize", size);
      removeEventListener("pointermove", touch);
      removeEventListener("pointerdown", touch);
    };
  });
</script>

<div class="lights" aria-hidden="true"><canvas bind:this={canvas}></canvas></div>
{#if typed}
  <div class="typed">
    <p>{MESSAGE.slice(0, typed).join(" ")}<span class="caret" aria-hidden="true"></span></p>
    {#if typed === MESSAGE.length}
      <a href="#get">Get Hams</a>
    {:else}
      <span>Light more bulbs</span>
    {/if}
  </div>
{/if}
