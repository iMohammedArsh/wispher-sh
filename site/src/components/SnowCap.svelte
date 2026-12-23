<script lang="ts">
  // Snow on the top edge of the panel this sits in, to make a snowman from, the way you would outside.
  // Take a handful and roll it: the ball grows only as it rolls, clears a track, and is heavier the bigger
  // it gets. Lift one onto another for a snowman, and he talks: what he says, and what Hams would write.
  // Click him to hear more, drag him to move him, double-click to knock him down. Two standing close
  // turn to each other and chat. The scarf means he has Hams.
  import { capColours, paintClumps, paintDrift, throwUp, type Clump } from "../lib/drift";
  import { brush, deposit, makePile, type Pile } from "../lib/pile";
  import { animated } from "../lib/scroll";
  import { grown, height, landing, resting, type Placed } from "../lib/snowman";
  import { snow } from "../lib/snow.svelte";
  import { CHAT, LINES, type Line } from "../lib/talk";

  type Ball = Placed & {
    /** Where it is drawn; it eases and falls towards `x` and `y`. */
    px: number;
    py: number;
    vy: number;
    turned: number;
    lumps: number[];
    squash: number;
    face: number;
  };
  type Held = { x: number; y: number; r: number; vx: number; turned: number; lumps: number[]; lifted: boolean; down: boolean };

  // Room in the canvas above the edge for a snowman, and below it for clumps to fall through (xmas.css).
  const ABOVE = 170;
  const BELOW = 80;
  const HANDFUL = 9;
  const MOST = 14;
  const BUSY = "a, button, input, textarea, select, summary, label, dialog, [role='button'], .bubble";
  /** How close two snowmen must stand to chat. */
  const NEAR = 210;
  /** The green of the Hams icon, for his scarf. */
  const SCARF = "#149a6b";

  let canvas: HTMLCanvasElement;
  type Bubble = { name: string; typed: boolean; line: Line; said: number; stage: "heard" | "cut" | "written"; x: number; y: number; width: number; tail: number };
  // Only ever written from the effect below, never read there: reading it would restart the snow.
  let bubble = $state.raw<Bubble>();

  $effect(() => {
    const root = document.documentElement;
    const ctx = canvas.getContext("2d");
    const panel = canvas.parentElement;
    if (!ctx || !panel || !root.classList.contains("xmas")) return;

    let pile: Pile;
    let w = 0;
    let corner = 0;
    let biggest = 36;
    let balls: Ball[] = [];
    let clumps: Clump[] = [];
    let held: Held | undefined;
    let moving: { stack: number; grip: number; startX: number; startY: number; far: boolean } | undefined;
    let pointer = { x: 0, y: 0 };
    let stacks = 0;
    let frame = 0;
    let last = 0;
    let seen = false;
    let colours = capColours();
    // The snowman who is talking, the ones who have already introduced themselves, and his timers.
    let talking = 0;
    let next = 0;
    let tapped = { stack: 0, at: 0 };
    const spoken = new Set<number>();
    /** Which way each snowman's nose points: at whoever he is chatting with. */
    const facing = new Map<number, number>();
    /** A newcomer to a chat, who hasn't got Hams yet, so no scarf. */
    let bare = 0;
    let timers: ReturnType<typeof setTimeout>[] = [];
    const scheme = matchMedia("(prefers-color-scheme: dark)");

    /** The panel's edge at `x`: flat, then following the rounded corner down. */
    const edge = (x: number) => {
      const d = Math.max(0, Math.min(x, w - x));
      return ABOVE + (d >= corner ? 0 : corner - Math.sqrt(Math.max(0, corner * corner - (corner - d) * (corner - d))));
    };
    const base = (i: number) => edge(Math.min(w, i * pile.cell));
    const depth = (x: number) => pile.h[Math.max(0, Math.min(pile.h.length - 1, Math.round(x / pile.cell)))];
    const surface = (x: number) => edge(x) - depth(x);
    /** The highest snow under a ball: it sits on that, not in every small dip. */
    const ground = (x: number, r: number) => Math.min(surface(x - r * 0.4), surface(x), surface(x + r * 0.4));
    const inside = (x: number, r: number) => Math.max(r + 6, Math.min(w - r - 6, x));
    const ease = (rate: number, dt: number) => 1 - Math.exp(-rate * dt);
    const lumps = () => Array.from({ length: 11 }, () => 0.955 + Math.random() * 0.08);

    const hush = () => {
      timers.forEach(clearTimeout);
      timers = [];
      talking = 0;
      bare = 0;
      bubble = undefined;
    };

    const baseOf = (stack: number) => balls.find((b) => b.stack === stack && !b.level);
    const headOf = (stack: number) => balls.filter((b) => b.stack === stack).sort((a, b) => b.level - a.level)[0];

    /** The nearest other snowman, if one stands close enough to chat with. */
    const friendOf = (stack: number) => {
      const me = baseOf(stack);
      if (!me) return undefined;
      const others = balls.filter((b) => !b.level && b.stack !== stack && height(balls, b.stack) > 1 && Math.abs(b.x - me.x) < NEAR);
      return others.sort((a, b) => Math.abs(a.x - me.x) - Math.abs(b.x - me.x))[0]?.stack;
    };

    /** Steps a snowman aside so that two don't stand inside each other. */
    const makeRoom = (stack: number, friend: number) => {
      const me = baseOf(stack)!;
      const them = baseOf(friend)!;
      const gap = (me.r + them.r) * 1.6;
      if (Math.abs(me.x - them.x) >= gap) return;
      const side = me.x < them.x ? -1 : 1;
      let to = inside(them.x + side * gap, me.r);
      if (Math.abs(to - them.x) < gap - 1) to = inside(them.x - side * gap, me.r);
      const lift = resting(to, me.r, ground) - me.y;
      for (const b of balls.filter((o) => o.stack === stack)) {
        b.x = to;
        b.y += lift;
      }
    };

    /**
     * Speech bubbles, one turn after another: the words as they are said over the speaker's head, the
     * fillers struck out, then the clean text. What is typed by hand appears slowly and stays as it is.
     */
    const run = (turns: { stack: number; name: string; line: Line; typed?: boolean; getsHams?: boolean }[], newcomer = 0) => {
      hush();
      bare = newcomer;
      const later = (ms: number, act: () => void) => timers.push(setTimeout(act, ms));
      // Above the tallest of those talking, so a bubble never lands on the other one's face.
      const top = Math.min(...turns.map((turn) => headOf(turn.stack).y - headOf(turn.stack).r)) - ABOVE - 14;
      let t = 0;
      turns.forEach(({ stack, name, line, typed = false, getsHams }, n) => {
        const head = headOf(stack);
        const width = Math.min(290, w - 16);
        const left = Math.max(8, Math.min(w - width - 8, head.x - width / 2));
        const at = { name, typed, line, x: left, y: top, width, tail: head.x - left };
        const show = (stage: Bubble["stage"], said: number) => (bubble = { ...at, stage, said });
        const all = line.heard.length;
        if (animated()) {
          later(t, () => {
            talking = typed ? 0 : stack;
            show("heard", 1);
            wake();
          });
          for (let k = 2; k <= all; k++) later((t += typed ? 420 : 230), () => show("heard", k));
          later((t += 600), () => {
            talking = 0;
            if (!typed) show("cut", all);
          });
          if (!typed) t += 1100;
        }
        later(t, () => {
          show("written", all);
          if (!getsHams) return;
          bare = 0;
          wake();
        });
        t += n === turns.length - 1 ? 9000 : animated() ? 1900 : 3500;
      });
      later(t, hush);
      wake();
    };

    /** A snowman says something: to the one next to him if there is one, otherwise to whoever is reading. */
    const speak = (stack: number) => {
      const friend = friendOf(stack);
      if (friend === undefined) {
        facing.set(stack, 1);
        return run([{ stack, name: "Snowman says", line: LINES[next++ % LINES.length] }]);
      }
      const [left, right] = [stack, friend].sort((a, b) => baseOf(a)!.x - baseOf(b)!.x);
      facing.set(left, 1);
      facing.set(right, -1);
      // The one built later is the newcomer.
      const pair = [Math.min(stack, friend), Math.max(stack, friend)];
      const turns = CHAT.map((turn) => ({ ...turn, stack: pair[turn.who], name: turn.who ? (turn.typed ? "His friend types" : "His friend says") : "Snowman says" }));
      run(turns, pair[1]);
    };

    /** He has just been built, or put down somewhere new. */
    const arrive = (stack: number) => {
      const friend = friendOf(stack);
      if (friend !== undefined) makeRoom(stack, friend);
      speak(stack);
    };

    const circle = (x: number, y: number, r: number) => {
      ctx.beginPath();
      ctx.arc(x, y, r, 0, Math.PI * 2);
      ctx.fill();
    };

    /** Where the ball meets the snow, so it looks set on it and not floating over it. */
    const shade = (x: number, r: number) => {
      ctx.fillStyle = "rgb(40 90 140 / 0.22)";
      ctx.beginPath();
      ctx.ellipse(x, surface(x) + 1, r * 0.85, r * 0.16, 0, 0, Math.PI * 2);
      ctx.fill();
    };

    const ball = (x: number, y: number, r: number, turned: number, shape: number[], squash = 0) => {
      ctx.save();
      // A landing flattens it for a moment, from the bottom up.
      ctx.translate(x, y + r);
      ctx.scale(1 + squash * 0.14, 1 - squash * 0.14);
      ctx.translate(0, -r);
      const fill = ctx.createRadialGradient(-r * 0.35, -r * 0.45, r * 0.1, 0, 0, r * 1.05);
      fill.addColorStop(0, "#ffffff");
      fill.addColorStop(0.6, "#f4f9fd");
      fill.addColorStop(1, colours.foot);
      ctx.fillStyle = fill;
      ctx.shadowColor = "rgb(20 70 110 / 0.3)";
      ctx.shadowBlur = 6;
      ctx.shadowOffsetY = 2;
      // Packed snow is never quite round; the lumps turn with it.
      const n = shape.length;
      const point = (i: number) => {
        const a = turned + (i / n) * Math.PI * 2;
        return { x: Math.cos(a) * r * shape[i % n], y: Math.sin(a) * r * shape[i % n] };
      };
      const between = (i: number) => {
        const a = point(i);
        const b = point((i + 1) % n);
        return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
      };
      ctx.beginPath();
      ctx.moveTo(between(n - 1).x, between(n - 1).y);
      for (let i = 0; i < n; i++) ctx.quadraticCurveTo(point(i).x, point(i).y, between(i).x, between(i).y);
      ctx.fill();
      ctx.shadowColor = "transparent";
      ctx.fillStyle = "rgb(140 180 214 / 0.28)";
      for (const [a, d, s] of [[0.3, 0.66, 0.11], [1.7, 0.35, 0.07], [2.9, 0.7, 0.09], [4.1, 0.5, 0.06], [5.2, 0.76, 0.08]]) {
        circle(Math.cos(a + turned) * r * d, Math.sin(a + turned) * r * d, r * s);
      }
      ctx.restore();
    };

    /** A face on the top ball; stick arms and buttons on the one under it. */
    const dress = (b: Ball) => {
      const top = !balls.some((o) => o.stack === b.stack && o.level > b.level);
      const next = balls.find((o) => o.stack === b.stack && o.level === b.level + 1);
      const chest = next && !balls.some((o) => o.stack === b.stack && o.level > next.level);
      if (!b.face || (!top && !chest)) return;
      const { px: x, py: y, r } = b;
      ctx.globalAlpha = b.face;
      ctx.fillStyle = "#1c2624";
      if (top && b.level > 0) {
        for (const side of [-1, 1]) circle(x + side * r * 0.32, y - r * 0.22, r * 0.11);
        if (talking === b.stack) {
          ctx.beginPath();
          ctx.ellipse(x, y + r * 0.44, r * 0.17, r * (0.07 + Math.abs(Math.sin(performance.now() / 90)) * 0.13), 0, 0, Math.PI * 2);
          ctx.fill();
        } else for (const k of [-2, -1, 1, 2]) circle(x + k * r * 0.19, y + r * (0.52 - Math.abs(k) * 0.06), r * 0.065);
        ctx.fillStyle = "#f08a24";
        ctx.beginPath();
        ctx.moveTo(x, y - r * 0.06);
        ctx.lineTo(x + r * 0.95 * b.face * (facing.get(b.stack) ?? 1), y + r * 0.12);
        ctx.lineTo(x, y + r * 0.22);
        ctx.fill();
        ctx.strokeStyle = bare === b.stack ? "transparent" : SCARF;
        ctx.lineCap = "round";
        ctx.lineWidth = Math.max(3, r * 0.3);
        ctx.beginPath();
        ctx.moveTo(x - r * 0.68, y + r * 0.72);
        ctx.quadraticCurveTo(x, y + r * 1.14, x + r * 0.68, y + r * 0.72);
        ctx.moveTo(x + r * 0.34, y + r * 0.94);
        ctx.lineTo(x + r * 0.56, y + r * 0.94 + r * 0.66 * b.face);
        ctx.stroke();
      } else if (chest) {
        for (const k of [-0.12, 0.2, 0.52]) circle(x, y + r * k, r * 0.08);
        ctx.strokeStyle = "#7c5a3b";
        ctx.lineWidth = Math.max(2, r * 0.11);
        ctx.lineCap = "round";
        for (const side of [-1, 1]) {
          const reach = 0.6 + b.face * 0.4;
          ctx.beginPath();
          ctx.moveTo(x + side * r * 0.75, y - r * 0.25);
          ctx.lineTo(x + side * r * 1.75 * reach, y - r * 0.85);
          ctx.moveTo(x + side * r * 1.38 * reach, y - r * 0.62);
          ctx.lineTo(x + side * r * 1.48 * reach, y - r * 1.08);
          ctx.stroke();
        }
      }
      ctx.globalAlpha = 1;
    };

    const paint = (dt = 0) => {
      ctx.clearRect(0, 0, w, ABOVE + BELOW);
      paintDrift(ctx, pile, base, colours, 3);
      for (const b of balls) if (!b.level) shade(b.px, b.r);
      if (held && !held.lifted) shade(held.x, held.r);
      // Lower balls first, so each one sits in front of what carries it.
      for (const b of [...balls].sort((a, b) => a.level - b.level)) {
        ball(b.px, b.py, b.r, b.turned, b.lumps, b.squash);
        dress(b);
      }
      if (held) {
        // While it is lifted over another ball, show where it would sit.
        const spot = held.lifted ? landing(balls, held.x, held.r, ground) : undefined;
        if (spot?.level) {
          ctx.strokeStyle = colours.edge === "transparent" ? "rgb(255 255 255 / 0.55)" : colours.edge;
          ctx.lineWidth = 1.5;
          ctx.setLineDash([4, 5]);
          ctx.beginPath();
          ctx.arc(spot.x, spot.y, held.r, 0, Math.PI * 2);
          ctx.stroke();
          ctx.setLineDash([]);
        }
        ball(held.x, held.y, held.r, held.turned, held.lumps);
      }
      clumps = paintClumps(ctx, clumps, dt, ABOVE + BELOW);
    };

    /** Moves the ball in hand, or still rolling on after being let go. */
    const roll = (h: Held, dt: number) => {
      // Rolling, a bigger ball is heavier and follows more slowly. Carried, it stays in the hand.
      const weight = 1 + (h.r - HANDFUL) / 16;
      const from = h.x;
      if (h.down) {
        // Pulled above the snow it comes up in the hand; brought back down, it rolls again.
        if (pointer.y < surface(h.x) - h.r - 24) h.lifted = true;
        else if (pointer.y > surface(h.x) - h.r * 0.5 - 6) h.lifted = false;
        h.x += (inside(pointer.x, h.r) - h.x) * ease(h.lifted ? 30 : 18 / weight, dt);
        h.vx = Math.max(-160, Math.min(160, (h.x - from) / Math.max(dt, 0.001)));
      } else {
        h.vx *= Math.exp(-6 * dt);
        const next = h.x + h.vx * dt;
        h.x = inside(next, h.r);
        if (h.x !== next) h.vx = 0;
      }
      if (h.lifted) {
        h.y += (pointer.y - h.y) * ease(30, dt);
        return;
      }
      // On the snow it can't pass through another ball.
      for (const b of balls) {
        if (b.level) continue;
        const gap = b.r + h.r * 0.9;
        if (Math.abs(h.x - b.x) < gap) {
          h.x = b.x + (from < b.x ? -gap : gap);
          h.vx = 0;
        }
      }
      const moved = h.x - from;
      h.turned += moved / h.r;
      if (Math.abs(moved) > 0.05) {
        h.r = grown(h.r, moved, Math.max(2, depth(h.x + Math.sign(moved) * h.r * 0.5)), biggest);
        brush(pile, h.x, h.r * 0.55 + 5, Math.min(0.45, Math.abs(moved) / (h.r * 1.4)));
        if (Math.random() < Math.abs(moved) / 26) {
          clumps.push({ x: h.x - Math.sign(moved) * h.r * 0.6, y: surface(h.x) - 2, vx: -moved * 6, vy: -30 - Math.random() * 40, r: 1 + Math.random() * 1.6 });
        }
      }
      h.y += (resting(h.x, h.r, ground) - h.y) * ease(24, dt);
    };

    /** Lets the ball go where it is: it falls or settles into its place. */
    const place = (h: Held) => {
      const spot = landing(balls, h.x, h.r, ground);
      const x = inside(spot.x, h.r);
      balls.push({ x, y: spot.y, r: h.r, level: spot.level, stack: spot.stack ?? ++stacks, px: h.x, py: animated() ? h.y : spot.y, vy: 0, turned: h.turned, lumps: h.lumps, squash: 0, face: 0 });
      // The oldest snowman makes room.
      if (balls.length > MOST) balls = balls.filter((b) => b.stack !== balls[0].stack);
      held = undefined;
    };

    const step = (now: number) => {
      const dt = Math.min(0.033, (now - last) / 1000);
      last = now;
      let busy = false;
      if (held) {
        roll(held, dt);
        busy = true;
        if (!held.down && Math.abs(held.vx) < 14) place(held);
      }
      for (const b of balls) {
        const falling = b.py < b.y - 0.5;
        b.px += (b.x - b.px) * ease(12, dt);
        if (falling) {
          b.vy += 1300 * dt;
          b.py = Math.min(b.y, b.py + b.vy * dt);
          if (b.py === b.y) {
            b.squash = Math.min(1, b.vy / 360);
            throwUp(clumps, b.x, b.y + b.r * 0.8, b.vy * 0.06, 0);
            b.vy = 0;
          }
        } else b.py += (b.y - b.py) * ease(14, dt);
        b.squash *= Math.exp(-9 * dt);
        const snowman = !falling && height(balls, b.stack) > 1;
        b.face = snowman ? Math.min(1, animated() ? b.face + dt * 1.8 : 1) : 0;
        if (b.face === 1 && b.level && !spoken.has(b.stack)) {
          spoken.add(b.stack);
          arrive(b.stack);
          busy = true;
        }
        busy ||= falling || b.squash > 0.02 || Math.abs(b.x - b.px) > 0.3 || (snowman && b.face < 1);
      }
      paint(dt);
      frame = busy || talking || clumps.length ? requestAnimationFrame(step) : 0;
    };
    const wake = () => {
      if (frame) return;
      last = performance.now();
      frame = requestAnimationFrame(step);
    };

    const size = () => {
      if (panel.clientWidth === w) return;
      const ratio = Math.min(devicePixelRatio || 1, 2);
      w = panel.clientWidth;
      corner = parseFloat(getComputedStyle(panel).borderTopLeftRadius) || 0;
      biggest = w < 600 ? 28 : 36;
      canvas.width = w * ratio;
      canvas.height = (ABOVE + BELOW) * ratio;
      ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
      pile = makePile(w, 15);
      balls = [];
      clumps = [];
      held = undefined;
      hush();
      paint();
    };

    /** Where on the canvas a point of the window is. The panel may be scaled, so measure what is on screen. */
    const point = (clientX: number, clientY: number) => {
      const box = canvas.getBoundingClientRect();
      return { x: (clientX - box.left) * (w / box.width), y: (clientY - box.top) * ((ABOVE + BELOW) / box.height) };
    };
    const ballAt = (x: number, y: number) => [...balls].sort((a, b) => b.level - a.level).find((b) => Math.hypot(b.px - x, b.py - y) < b.r + 5);
    const inSnow = (x: number, y: number) => x > 0 && x < w && y > surface(x) - 18 && y < edge(x) + 18;

    const down = (e: PointerEvent) => {
      if (!seen || held?.down || e.button !== 0 || (e.target as Element).closest(BUSY)) return;
      const { x, y } = (pointer = point(e.clientX, e.clientY));
      if (held) place(held);
      const hit = ballAt(x, y);
      if (hit && height(balls, hit.stack) > 1) {
        moving = { stack: hit.stack, grip: x - hit.x, startX: x, startY: y, far: false };
      } else if (hit) {
        balls = balls.filter((b) => b !== hit);
        held = { x: hit.px, y: hit.py, r: hit.r, vx: 0, turned: hit.turned, lumps: hit.lumps, lifted: false, down: true };
      } else if (inSnow(x, y)) {
        held = { x: inside(x, HANDFUL), y: surface(x) - HANDFUL, r: HANDFUL, vx: 0, turned: Math.random() * 6, lumps: lumps(), lifted: false, down: true };
      } else return;
      // Dragging the snow must not also select the page's words.
      root.style.userSelect = "none";
      getSelection()?.removeAllRanges();
      panel.style.cursor = "grabbing";
      wake();
    };

    const move = (e: PointerEvent) => {
      if (!seen) return;
      pointer = point(e.clientX, e.clientY);
      const { x, y } = pointer;
      if (moving) {
        moving.far ||= Math.hypot(x - moving.startX, y - moving.startY) > 6;
        if (!moving.far) return;
        if (timers.length) hush();
        const stack = balls.filter((b) => b.stack === moving!.stack).sort((a, b) => a.level - b.level);
        const to = inside(x - moving.grip, stack[0].r);
        const lift = resting(to, stack[0].r, ground) - stack[0].y;
        for (const b of stack) {
          b.x = to;
          b.y += lift;
        }
        return wake();
      }
      if (held) return wake();
      panel.style.cursor = ballAt(x, y) || inSnow(x, y) ? "grab" : "";
    };

    const up = () => {
      if (moving) {
        const twice = tapped.stack === moving.stack && performance.now() - tapped.at < 350;
        if (!moving.far) tapped = { stack: moving.stack, at: performance.now() };
        if (!moving.far && !twice) speak(moving.stack);
        else if (!moving.far) {
          // A double click knocks him back into snow.
          hush();
          for (const b of balls.filter((o) => o.stack === moving!.stack)) {
            for (let n = 0; n < 3; n++) throwUp(clumps, b.px, b.py, 60, (Math.random() - 0.5) * 30);
            deposit(pile, b.px, 9, b.r * 1.8);
          }
          balls = balls.filter((b) => b.stack !== moving!.stack);
        } else if (friendOf(moving.stack) !== undefined) {
          // Carried next to another: they chat.
          arrive(moving.stack);
        } else facing.set(moving.stack, 1);
        moving = undefined;
      } else if (held?.down) {
        held.down = false;
        if (held.r < HANDFUL + 3) {
          // Barely rolled: it is still a handful, and it crumbles.
          throwUp(clumps, held.x, held.y, 25, 0);
          held = undefined;
        } else if (held.lifted) {
          // Dropped where the pointer is, not where the last frame had got to.
          held.x = inside(pointer.x, held.r);
          place(held);
        } else if (!animated()) place(held);
      } else return;
      root.style.userSelect = "";
      panel.style.cursor = "";
      wake();
    };
    // On a phone, a finger on the snow rolls it; anywhere else it still scrolls the page.
    const touching = (e: TouchEvent) => {
      const t = e.touches[0];
      if (!seen || !t || (e.target as Element).closest(BUSY)) return;
      const { x, y } = point(t.clientX, t.clientY);
      if (held || ballAt(x, y) || inSnow(x, y)) e.preventDefault();
    };

    const recolour = () => {
      colours = capColours();
      paint();
    };
    size();
    const resize = new ResizeObserver(size);
    resize.observe(panel);
    scheme.addEventListener("change", recolour);
    const view = new IntersectionObserver((entries) => (seen = entries.some((e) => e.isIntersecting)));
    view.observe(panel);
    // New snow settles a little at a time and fills the tracks in again.
    const fall = setInterval(() => {
      if (!seen || snow.off || !animated() || document.hidden) return;
      for (let n = 0; n < 8; n++) deposit(pile, Math.random() * w, 0.6, 24);
      if (!frame) paint();
    }, 250);
    addEventListener("pointerdown", down);
    addEventListener("pointermove", move, { passive: true });
    addEventListener("pointerup", up);
    addEventListener("pointercancel", up);
    addEventListener("touchstart", touching, { passive: false });

    return () => {
      cancelAnimationFrame(frame);
      clearInterval(fall);
      hush();
      resize.disconnect();
      view.disconnect();
      root.style.userSelect = "";
      scheme.removeEventListener("change", recolour);
      removeEventListener("pointerdown", down);
      removeEventListener("pointermove", move);
      removeEventListener("pointerup", up);
      removeEventListener("pointercancel", up);
      removeEventListener("touchstart", touching);
    };
  });
</script>

<canvas class="xmas-bit cap" bind:this={canvas} aria-hidden="true"></canvas>
{#if bubble}
  <div class="bubble" style:left="{bubble.x}px" style:top="{bubble.y}px" style:width="{bubble.width}px" style:--tail="{bubble.tail}px">
    <p class="bubble-label">{bubble.stage === "written" ? (bubble.typed ? "Typed with stick fingers" : "Hams writes") : bubble.name}</p>
    <p class="bubble-text">
      {#if bubble.stage === "written"}
        {bubble.line.written}
      {:else}
        {#each bubble.line.heard.slice(0, bubble.said) as word, i (i)}
          <span class:cut={word.cut && bubble.stage === "cut"}>{word.text}</span>{" "}
        {/each}
      {/if}
    </p>
    {#if bubble.stage === "written" && bubble.line.note}
      <p class="bubble-foot"><span>{bubble.line.note}</span> <a href="#get">Get Hams</a></p>
    {/if}
  </div>
{/if}
