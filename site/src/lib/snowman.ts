// The rules for snowballs on the snow: how one grows as it rolls, and where it comes to rest when it is
// let go. Balls stacked on each other share a `stack`; two or three of them are a snowman.

export type Placed = { x: number; y: number; r: number; stack: number; level: number };
export type Ground = (x: number, r: number) => number;
export type Spot = { x: number; y: number; level: number; stack?: number };

const HIGHEST = 3;
export const resting = (x: number, r: number, ground: Ground) => ground(x, r) - r * 0.86;
export const height = (balls: Placed[], stack: number) => balls.filter((b) => b.stack === stack).length;

/**
 * The radius after rolling `distance` over snow `depth` deep. What a ball picks up is the strip it rolled
 * over, so it grows quickly while small and ever more slowly. No rolling, no growth.
 */
export function grown(r: number, distance: number, depth: number, biggest: number): number {
  return Math.min(biggest, Math.sqrt(r * r + Math.abs(distance) * depth * 0.24));
}

/**
 * Where a ball let go at `x` ends up. On top of what is under it, if that is not clearly smaller than the
 * ball; otherwise on the snow, rolled clear of whatever is in the way.
 */
export function landing(balls: Placed[], x: number, r: number, ground: Ground): Spot {
  const tops = balls.filter((b) => !balls.some((o) => o.stack === b.stack && o.level > b.level));
  const under = tops.filter((b) => Math.abs(x - b.x) < b.r * 0.8 + r * 0.35).sort((a, b) => Math.abs(x - a.x) - Math.abs(x - b.x))[0];
  if (under && under.level + 1 < HIGHEST && r <= under.r * 1.1) {
    return { x: under.x, y: under.y - (under.r + r) * 0.8, level: under.level + 1, stack: under.stack };
  }
  const bases = balls.filter((b) => b.level === 0);
  // Off the side it was let go on, past every ball that side holds.
  let at = x;
  const side = under && x < under.x ? -1 : 1;
  for (let n = 0; n <= bases.length; n++) {
    const hit = bases.find((b) => Math.abs(at - b.x) < b.r + r * 0.9);
    if (!hit) break;
    at = hit.x + side * (hit.r + r * 0.9 + 1);
  }
  return { x: at, y: resting(at, r, ground), level: 0 };
}
