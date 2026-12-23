// Drawing lying snow and the clumps brushed off it. Shared by the panels and the footer's name.
import type { Pile } from "./pile";

export type Clump = { x: number; y: number; vx: number; vy: number; r: number };
export type Colours = { foot: string; edge: string };

/** Read from xmas.css, which has one pair for the light page and one for the dark. */
export function capColours(): Colours {
  const css = getComputedStyle(document.documentElement);
  return { foot: css.getPropertyValue("--cap-foot").trim(), edge: css.getPropertyValue("--cap-edge").trim() };
}

/** Each unbroken stretch of the pile as a soft white shape sitting on `base`. */
export function paintDrift(ctx: CanvasRenderingContext2D, pile: Pile, base: (i: number) => number, colours: Colours, lip: number) {
  const { h, max, cell } = pile;
  ctx.shadowColor = "rgb(20 70 110 / 0.25)";
  ctx.shadowOffsetY = 2;
  for (let start = 0; start < h.length; ) {
    if (max[start] <= 0) {
      start++;
      continue;
    }
    let end = start;
    while (end + 1 < h.length && max[end + 1] > 0 && Math.abs(base(end + 1) - base(end)) <= cell * 2.5) end++;
    // The top is averaged with its neighbours, so a sharp point under the snow comes out rounded.
    const top = (i: number) => {
      let sum = 0;
      let n = 0;
      for (let j = Math.max(start, i - 3); j <= Math.min(end, i + 3); j++, n++) sum += base(j) - h[j];
      return Math.min(base(i), sum / n);
    };
    let high = Infinity;
    for (let i = start; i <= end; i++) high = Math.min(high, top(i));
    const fill = ctx.createLinearGradient(0, high, 0, high + 24);
    fill.addColorStop(0, "#ffffff");
    fill.addColorStop(1, colours.foot);
    ctx.fillStyle = fill;
    ctx.shadowBlur = 4;
    ctx.beginPath();
    for (let i = start; i <= end; i++) ctx[i === start ? "moveTo" : "lineTo"](i * cell, top(i));
    // The lower edge hangs over in soft drips, and thins where the snow does.
    for (let i = end; i >= start; i--) {
      const x = i * cell;
      const drip = lip * (1 + 0.35 * Math.sin(x / 37 + 1) + 0.15 * Math.sin(x / 19));
      ctx.lineTo(x, base(i) + drip * Math.min(1, h[i] / 6));
    }
    ctx.fill();
    ctx.shadowColor = "transparent";
    ctx.strokeStyle = colours.edge;
    ctx.lineWidth = 1.2;
    ctx.beginPath();
    let pen = false;
    for (let i = start; i <= end; i++) {
      if (h[i] < 2) pen = false;
      else {
        ctx[pen ? "lineTo" : "moveTo"](i * cell, top(i));
        pen = true;
      }
    }
    ctx.stroke();
    ctx.shadowColor = "rgb(20 70 110 / 0.25)";
    start = end + 1;
  }
  ctx.shadowColor = "transparent";
}

/** Adds a few clumps for `gone` snow taken at (x, y), leaning the way the pointer was going. */
export function throwUp(clumps: Clump[], x: number, y: number, gone: number, push: number) {
  for (let n = Math.min(7, Math.ceil(gone / 12)); n > 0 && clumps.length < 140; n--) {
    clumps.push({ x: x + (Math.random() - 0.5) * 24, y: y - Math.random() * 10, vx: push * 4 + (Math.random() - 0.5) * 120, vy: -40 - Math.random() * 110, r: 1.2 + Math.random() * 3 });
  }
}

/** Moves the clumps on and draws them; returns the ones still falling. */
export function paintClumps(ctx: CanvasRenderingContext2D, clumps: Clump[], dt: number, floor: number): Clump[] {
  ctx.fillStyle = "#ffffff";
  ctx.shadowColor = "rgb(20 70 110 / 0.3)";
  ctx.shadowBlur = 3;
  for (const c of clumps) {
    c.vy += 420 * dt;
    c.x += c.vx * dt;
    c.y += c.vy * dt;
    c.r *= 1 - 0.5 * dt;
    ctx.beginPath();
    ctx.arc(c.x, c.y, c.r, 0, Math.PI * 2);
    ctx.fill();
  }
  ctx.shadowColor = "transparent";
  return clumps.filter((c) => c.y < floor && c.r > 0.7);
}
