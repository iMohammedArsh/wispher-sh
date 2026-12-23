<script lang="ts">
  // Snow lying on the footer's big name. Run the pointer (or a finger) through it and it comes away in
  // clumps; falling snow slowly fills the gap again.
  import { capColours, paintClumps, paintDrift, throwUp, type Clump } from "../lib/drift";
  import { brush, deposit, lieOn, type Pile } from "../lib/pile";
  import { animated } from "../lib/scroll";
  import { snow } from "../lib/snow.svelte";

  // Headroom above the letters, as in xmas.css.
  const ABOVE = 30;

  let canvas: HTMLCanvasElement;

  $effect(() => {
    const ctx = canvas.getContext("2d");
    const name = canvas.parentElement;
    if (!ctx || !name || !document.documentElement.classList.contains("xmas")) return;

    let pile: Pile | undefined;
    let tops: (number | null)[] = [];
    let floor = 0;
    let w = 0;
    let h = 0;
    let clumps: Clump[] = [];
    let frame = 0;
    let last = 0;
    let seen = false;
    let colours = capColours();
    const scheme = matchMedia("(prefers-color-scheme: dark)");

    const base = (i: number) => ABOVE + (tops[i] ?? floor);
    /** Draws the letters off screen, the way the page does, and reads the top of their outline. */
    const measure = () => {
      w = name.clientWidth;
      h = name.clientHeight;
      if (!w || !h) return;
      const ratio = Math.min(devicePixelRatio || 1, 2);
      canvas.width = w * ratio;
      canvas.height = (h + ABOVE) * ratio;
      ctx.setTransform(ratio, 0, 0, ratio, 0, 0);

      const ink = document.createElement("canvas");
      ink.width = w;
      ink.height = h;
      const pen = ink.getContext("2d", { willReadFrequently: true });
      if (!pen) return;
      let size = 0;
      floor = 0;
      for (const letter of name.querySelectorAll<HTMLElement>("[data-part]")) {
        const css = getComputedStyle(letter);
        pen.font = `${css.fontWeight} ${css.fontSize} ${css.fontFamily}`;
        pen.direction = letter.lang === "ar" ? "rtl" : "ltr";
        pen.textAlign = "left";
        const box = pen.measureText(letter.textContent ?? "");
        const baseline = letter.offsetTop + (letter.offsetHeight - (box.fontBoundingBoxAscent + box.fontBoundingBoxDescent)) / 2 + box.fontBoundingBoxAscent;
        pen.fillText(letter.textContent ?? "", letter.offsetLeft, baseline);
        if (letter.lang !== "ar") {
          size = parseFloat(css.fontSize);
          floor = Math.max(floor, baseline);
        }
      }
      const data = pen.getImageData(0, 0, w, h).data;
      tops = [];
      for (let x = 0; x < w; x += 4) {
        let top: number | null = null;
        for (let y = 0; y < h && top === null; y++) if (data[(y * w + x) * 4 + 3] > 120) top = y;
        tops.push(top);
      }
      pile = lieOn(tops, Math.max(7, Math.min(14, size * 0.055)));
      clumps = [];
      paint();
    };

    const paint = (dt = 0) => {
      if (!pile) return;
      ctx.clearRect(0, 0, w, h + ABOVE);
      paintDrift(ctx, pile, base, colours, 2);
      clumps = paintClumps(ctx, clumps, dt, h + ABOVE);
    };

    const step = (now: number) => {
      const dt = Math.min(0.05, (now - last) / 1000);
      last = now;
      paint(dt);
      frame = clumps.length ? requestAnimationFrame(step) : 0;
    };
    const wake = () => {
      if (frame) return;
      last = performance.now();
      frame = requestAnimationFrame(step);
    };
    const place = (e: PointerEvent) => {
      const box = canvas.getBoundingClientRect();
      return { x: e.clientX - box.left, y: e.clientY - box.top };
    };

    const move = (e: PointerEvent) => {
      if (!seen || !pile || !animated()) return;
      const { x, y } = place(e);
      if (x < 0 || x > w || y < 0 || y > h + ABOVE) return;
      const i = Math.round(x / 4);
      if (tops[i] === null || tops[i] === undefined || Math.abs(y - (base(i) - pile.h[i])) > 16) return;
      const gone = brush(pile, x, 18);
      if (gone < 2) return;
      throwUp(clumps, x, base(i), gone, e.movementX);
      wake();
    };

    const recolour = () => {
      colours = capColours();
      paint();
    };
    // The letters need their font before they can be measured.
    let gone = false;
    document.fonts.ready.then(() => !gone && measure());
    let width = name.clientWidth;
    const resize = new ResizeObserver(() => {
      if (name.clientWidth === width) return;
      width = name.clientWidth;
      measure();
    });
    resize.observe(name);
    scheme.addEventListener("change", recolour);
    const view = new IntersectionObserver((entries) => (seen = entries.some((e) => e.isIntersecting)));
    view.observe(name);
    const fall = setInterval(() => {
      if (!pile || !seen || snow.off || !animated() || document.hidden) return;
      for (let n = 0; n < 5; n++) deposit(pile, Math.random() * w, 0.5, 14);
      if (!frame) paint();
    }, 250);
    addEventListener("pointermove", move, { passive: true });

    return () => {
      gone = true;
      cancelAnimationFrame(frame);
      clearInterval(fall);
      resize.disconnect();
      view.disconnect();
      scheme.removeEventListener("change", recolour);
      removeEventListener("pointermove", move);
    };
  });
</script>

<canvas class="xmas-bit snowy" bind:this={canvas}></canvas>
