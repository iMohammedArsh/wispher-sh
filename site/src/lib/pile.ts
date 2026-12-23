// Snow lying along the top of a panel, as one height for every few pixels. It can be added to (flakes
// landing) and brushed away (the pointer passing through it). Drawing is SnowCap.svelte's job.

export type Pile = { cell: number; h: Float32Array; max: Float32Array };

/** A drift `width` pixels long, at most `depth` deep, thinning to nothing at both ends. */
export function makePile(width: number, depth = 24, cell = 4, random: () => number = Math.random): Pile {
  const n = Math.max(2, Math.ceil(width / cell) + 1);
  const max = new Float32Array(n);
  const h = new Float32Array(n);
  const [a, b, c] = [random() * 6.3, random() * 6.3, random() * 6.3];
  for (let i = 0; i < n; i++) {
    const x = i * cell;
    const end = Math.max(0, Math.min(1, Math.min(x, width - x) / 56));
    max[i] = depth * end * end * (3 - 2 * end);
    // Three slow waves of different lengths, so the drift never looks like a repeating edge.
    const shape = 0.58 + 0.17 * Math.sin(x / 71 + a) + 0.12 * Math.sin(x / 29 + b) + 0.06 * Math.sin(x / 13 + c);
    h[i] = max[i] * shape;
  }
  return { cell, h, max };
}

/**
 * Snow lying on an uneven outline, such as the tops of letters. `tops` is the height of the outline every
 * `cell` pixels, or null where there is nothing. It thins at the end of every ledge, lies thinner the
 * steeper the outline, and not at all on a sliver.
 */
export function lieOn(tops: (number | null)[], depth: number, cell = 4): Pile {
  const n = tops.length;
  const max = new Float32Array(n);
  const h = new Float32Array(n);
  // A step taller than this between neighbours is the edge of one ledge and the start of another.
  const joined = (a: number | null, b: number | null) => a !== null && b !== null && Math.abs(a - b) <= cell * 2.5;
  for (let start = 0; start < n; ) {
    let end = start;
    while (end + 1 < n && joined(tops[end], tops[end + 1])) end++;
    if (tops[start] !== null && end - start >= 2) {
      for (let i = start; i <= end; i++) {
        const fromEnd = Math.min(i - start, end - i) * cell;
        const taper = Math.min(1, (fromEnd + cell) / (depth * 1.2));
        const slope = Math.abs(tops[Math.min(end, i + 1)]! - tops[Math.max(start, i - 1)]!) / (2 * cell);
        max[i] = depth * Math.sqrt(taper) * Math.max(0.15, 1 - slope * 0.55);
        h[i] = max[i] * 0.85;
      }
    }
    start = end + 1;
  }
  return { cell, h, max };
}

/** Calls `each` for the cells within `radius` of `x`, with a weight from 1 in the middle to 0 at the edge. */
function around(pile: Pile, x: number, radius: number, each: (i: number, weight: number) => void) {
  const from = Math.max(0, Math.ceil((x - radius) / pile.cell));
  const to = Math.min(pile.h.length - 1, Math.floor((x + radius) / pile.cell));
  for (let i = from; i <= to; i++) {
    const d = (i * pile.cell - x) / radius;
    each(i, 1 - d * d);
  }
}

export function deposit(pile: Pile, x: number, amount: number, radius = 14) {
  around(pile, x, radius, (i, w) => (pile.h[i] = Math.min(pile.max[i], pile.h[i] + amount * w)));
}

/** Takes snow away around `x` and says how much went, so that much can be thrown in the air. */
export function brush(pile: Pile, x: number, radius = 24, strength = 0.7): number {
  let gone = 0;
  around(pile, x, radius, (i, w) => {
    const take = pile.h[i] * w * strength;
    pile.h[i] -= take;
    gone += take;
  });
  return gone;
}
