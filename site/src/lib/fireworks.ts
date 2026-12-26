// The rules of the New Year fireworks (NewYear.svelte draws them): how much scrolling launches a rocket,
// what the countdown says, and the jokes.

/** Pixels of scrolling, up or down, that light one rocket. */
export const EVERY = 380;

/** Adds `moved` pixels to what is already saved up. A jump down the whole page is still only three. */
export function scrolled(saved: number, moved: number) {
  const total = saved + Math.abs(moved);
  return { rockets: Math.min(3, Math.floor(total / EVERY)), saved: total % EVERY };
}

/** The year being welcomed: next year in December, this one in January. */
export const newYear = (now: Date) => now.getFullYear() + (now.getMonth() === 11 ? 1 : 0);

export function countdown(now: Date) {
  const year = newYear(now);
  const left = Math.ceil((new Date(year, 0, 1).getTime() - now.getTime()) / 1000);
  if (left <= 0) return `Happy ${year}!`;
  const two = (n: number) => String(n).padStart(2, "0");
  const days = Math.floor(left / 86400);
  const clock = `${two(Math.floor(left / 3600) % 24)}h ${two(Math.floor(left / 60) % 60)}m ${two(left % 60)}s`;
  return `${year} in ${days ? `${days}d ` : ""}${clock}`;
}

/** Every fifth rocket spells one of these, and it gets struck out. */
export const FILLERS = ["um", "uh", "like", "erm"];

const JOKES: Record<number, string> = {
  1: "Something just exploded. Scroll for more.",
  8: "8 fireworks. The neighbours have not complained yet.",
  15: "15. Your thumb is keeping a New Year resolution: more exercise.",
  30: "30. Just tell people you work in fireworks now.",
  50: "50. Nobody scrolls this much. Go and hug someone.",
};

/** What to say when the `count`th firework goes off, if anything. */
export const joke = (count: number) => JOKES[count] ?? null;

/** Said at the bottom of the page: a resolution as spoken, as Hams writes it, and the small print. */
export const RESOLUTION = {
  heard: "um, this year i will, uh, go to the gym",
  written: "This year I will go to the gym.",
  note: "Hams fixes the words. The gym is on you.",
};
