// The fireworks themselves, drawn on a canvas: rockets, bursts, and sparks that fly out to spell words.
// Used by the fireworks over the page (NewYear.svelte) and by the night sky (NightSky.svelte).

// Mid tones, so they show on the white page, the dark one and the night sky.
export const COLOURS = ["#10b981", "#f59e0b", "#f43f5e", "#8b5cf6", "#0ea5e9", "#ec4899"];
export const pick = <T,>(list: T[]) => list[Math.floor(Math.random() * list.length)];

/** A loose spark, or a rocket on its way up (`burst` says what it turns into). */
type Spark = { x: number; y: number; px: number; py: number; vx: number; vy: number; life: number; size: number; colour: string; burst?: () => void };
type Dot = { dx: number; dy: number; fall: number; colour: string };
/** Sparks that fly out from a point to spell something, hold it, then drop. */
type Word = { age: number; hold: number; x: number; y: number; width: number; dot: number; strike: boolean; dots: Dot[] };

export type Spell = { x: number; y: number; tall: number; hold: number; colour?: string; strike?: boolean };

type Options = {
  /** How much of the last frame goes each 60th of a second. Leaves glowing tails. None: wiped clean. */
  fade?: number;
  onBang?: (colour: string) => void;
  /** Drawn over the fireworks every frame. */
  front?: (dt: number, now: number) => void;
};

export function createSky(canvas: HTMLCanvasElement, ctx: CanvasRenderingContext2D, { fade, onBang, front }: Options = {}) {
  let w = 0;
  let h = 0;
  let frame = 0;
  let last = 0;
  let held = false;
  let sparks: Spark[] = [];
  let words: Word[] = [];

  function size(width: number, height: number) {
    const ratio = Math.min(devicePixelRatio || 1, 2);
    w = width;
    h = height;
    canvas.width = w * ratio;
    canvas.height = h * ratio;
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
  }

  // The loop only runs while it is held open or something is in the sky.
  function wake() {
    if (frame) return;
    last = performance.now();
    frame = requestAnimationFrame(draw);
  }

  function bang(x: number, y: number) {
    const colour = pick(COLOURS);
    const second = pick(COLOURS);
    const ring = Math.random() < 0.3;
    const reach = Math.min(1, w / 800) * 0.4 + 0.6;
    for (let i = 0; i < 70 && sparks.length < 1100; i++) {
      const a = (i / 70) * Math.PI * 2;
      const speed = (ring ? 250 : 60 + Math.random() * 260) * reach;
      sparks.push({ x, y, px: x, py: y, vx: Math.cos(a) * speed, vy: Math.sin(a) * speed, life: 0.9 + Math.random() * 0.7, size: 2.6, colour: i % 3 ? colour : second });
    }
    onBang?.(colour);
    wake();
  }

  /** A rocket from the foot of the sky that bursts at (x, y). */
  function rocket(x: number, y: number, burst?: () => void) {
    const life = 0.55 + Math.random() * 0.25;
    const from = x + (Math.random() - 0.5) * 120;
    sparks.push({ x: from, y: h, px: from, py: h, vx: (x - from) / life, vy: (y - h) / life, life, size: 3.2, colour: pick(COLOURS), burst: burst ?? (() => bang(x, y)) });
    wake();
  }

  /** Writes `lines` in sparks around (x, y), made smaller if they would not fit. Emoji keep their colours. */
  function write(lines: string[], { x, y, tall, hold, colour = pick(COLOURS), strike = false }: Spell) {
    if (!w || !h) return;
    const hidden = document.createElement("canvas");
    const g = hidden.getContext("2d", { willReadFrequently: true })!;
    const font = (px: number) => `800 ${px}px Geist, system-ui, sans-serif`;
    // A little air between the letters, or the dots of neighbours touch.
    const set = (px: number) => {
      g.font = font(px);
      g.letterSpacing = `${px * 0.05}px`;
    };
    const widest = (px: number) => {
      set(px);
      return Math.max(...lines.map((line) => g.measureText(line).width));
    };
    const px = Math.floor(tall * Math.min(1, (w - 32) / widest(tall)));
    hidden.width = Math.ceil(widest(px)) + 8;
    hidden.height = Math.ceil(px * 1.2 * lines.length + px * 0.2);
    set(px);
    g.textBaseline = "middle";
    g.textAlign = "center";
    g.fillStyle = colour;
    lines.forEach((line, i) => g.fillText(line, hidden.width / 2, px * 0.7 + i * px * 1.2));
    const data = g.getImageData(0, 0, hidden.width, hidden.height).data;
    const gap = Math.max(3, Math.round(px / 18));
    const dots: Dot[] = [];
    for (let row = 0; row < hidden.height; row += gap)
      for (let col = 0; col < hidden.width; col += gap) {
        const at = (row * hidden.width + col) * 4;
        if (data[at + 3] > 128) dots.push({ dx: col - hidden.width / 2, dy: row - hidden.height / 2, fall: 30 + Math.random() * 90, colour: `rgb(${data[at]} ${data[at + 1]} ${data[at + 2]})` });
      }
    const half = hidden.width / 2 + 8;
    words.push({ age: 0, hold, x: Math.min(w - half, Math.max(half, x)), y, width: hidden.width, dot: gap * 0.44, strike, dots });
    wake();
  }

  function draw(now: number) {
    const dt = Math.max(0, Math.min(0.05, (now - last) / 1000));
    last = now;
    ctx.globalAlpha = 1;
    if (fade) {
      ctx.globalCompositeOperation = "destination-out";
      ctx.fillStyle = `rgb(0 0 0 / ${1 - (1 - fade) ** (dt * 60)})`;
      ctx.fillRect(0, 0, w, h);
      ctx.globalCompositeOperation = "lighter";
    } else ctx.clearRect(0, 0, w, h);
    ctx.lineCap = "round";
    const bursts: (() => void)[] = [];
    sparks = sparks.filter((s) => {
      s.life -= dt;
      s.px = s.x;
      s.py = s.y;
      s.x += s.vx * dt;
      s.y += s.vy * dt;
      if (!s.burst) {
        s.vx *= 1 - 1.8 * dt;
        s.vy = s.vy * (1 - 1.8 * dt) + 170 * dt;
      }
      if (s.life <= 0) {
        if (s.burst) bursts.push(s.burst);
        return false;
      }
      ctx.globalAlpha = Math.min(1, s.life * 1.6);
      ctx.strokeStyle = s.colour;
      ctx.lineWidth = s.size;
      ctx.beginPath();
      // The tail is a few frames long.
      ctx.moveTo(s.x - (s.x - s.px) * 3, s.y - (s.y - s.py) * 3);
      ctx.lineTo(s.x, s.y);
      ctx.stroke();
      return true;
    });
    ctx.globalCompositeOperation = "source-over";
    words = words.filter((word) => {
      word.age += dt;
      const out = Math.min(1, word.age / 0.45);
      const ease = 1 - (1 - out) ** 3;
      const drop = Math.max(0, word.age - 0.45 - word.hold);
      if (drop > 1) return false;
      ctx.globalAlpha = 1 - drop;
      for (const d of word.dots) {
        ctx.fillStyle = d.colour;
        ctx.beginPath();
        ctx.arc(word.x + d.dx * ease, word.y + d.dy * ease + drop * drop * d.fall * 2, word.dot, 0, Math.PI * 2);
        ctx.fill();
      }
      if (word.strike && word.age > 0.65) {
        const across = Math.min(1, (word.age - 0.65) / 0.25);
        const left = word.x - word.width / 2;
        const line = word.y + drop * drop * 120;
        ctx.strokeStyle = "#e5484d";
        ctx.lineWidth = 7;
        ctx.beginPath();
        ctx.moveTo(left, line);
        ctx.lineTo(left + word.width * across, line);
        ctx.stroke();
      }
      return true;
    });
    for (const burst of bursts) burst();
    front?.(dt, now);
    ctx.globalAlpha = 1;
    if (held || sparks.length || words.length) frame = requestAnimationFrame(draw);
    else {
      frame = 0;
      ctx.clearRect(0, 0, w, h);
    }
  }

  function clearWords() {
    words = [];
  }

  function stop() {
    cancelAnimationFrame(frame);
    frame = 0;
    held = false;
    sparks = [];
    words = [];
    ctx.clearRect(0, 0, w, h);
  }

  return {
    size,
    bang,
    rocket,
    write,
    clearWords,
    stop,
    /** Keeps drawing even with nothing in the sky, for what `front` draws. */
    hold() {
      held = true;
      wake();
    },
    rockets: () => sparks.filter((s) => s.burst).length,
  };
}
