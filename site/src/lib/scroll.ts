// The page's scroll motion. A block asks how far through the screen it is and gets that as `--p` (0 to 1),
// which site.css turns into movement. One listener and one frame for the whole page. Nothing runs under
// reduced motion (boot.js sets `.anim` otherwise), and every rule falls back to the finished look.

export const clamp = (n: number) => Math.min(1, Math.max(0, n));
/** 0 while the block's top is below the screen, 1 once it is `end` of the way down from the top. */
export const entering = (top: number, screen: number, end = 0.2) => clamp((screen - top) / (screen * (1 - end)));
/** How far through a tall block whose child is stuck to the screen. */
export const pinned = (top: number, height: number, screen: number) => clamp(-top / Math.max(1, height - screen));
/** 0 as the block appears from below, 1 once it has left at the top. */
export const passing = (top: number, height: number, screen: number) => clamp((screen - top) / (screen + height));
/** 0 at rest at the top of the page, 1 once the block has scrolled away. */
export const leaving = (top: number, height: number) => clamp(-top / Math.max(1, height));

export const animated = () => typeof document !== "undefined" && document.documentElement.classList.contains("anim");

const frames = new Set<() => void>();
let queued = false;
function onScroll() {
  if (queued) return;
  queued = true;
  requestAnimationFrame(() => {
    queued = false;
    frames.forEach((f) => f());
  });
}

/** Runs `frame` now, on every scroll or resize, and when `node` changes size. */
function watch(node: Element, frame: () => void) {
  if (!frames.size) {
    addEventListener("scroll", onScroll, { passive: true });
    addEventListener("resize", onScroll);
  }
  frames.add(frame);
  const size = new ResizeObserver(onScroll);
  size.observe(node);
  frame();
  return () => {
    size.disconnect();
    frames.delete(frame);
    if (!frames.size) {
      removeEventListener("scroll", onScroll);
      removeEventListener("resize", onScroll);
    }
  };
}

export type Linked = { mode?: "enter" | "pin" | "pass" | "leave"; end?: number; on?: (p: number) => void };

/** `use:scrollLinked={{ mode: "enter" }}`. Put it on a wrapper and move a child, so the measure stays true. */
export function scrollLinked(node: HTMLElement, { mode = "enter", end, on }: Linked = {}) {
  if (!animated()) return {};
  let last = -1;
  const stop = watch(node, () => {
    const { top, height } = node.getBoundingClientRect();
    const p =
      mode === "enter" ? entering(top, innerHeight, end) : mode === "pin" ? pinned(top, height, innerHeight) : mode === "pass" ? passing(top, height, innerHeight) : leaving(top, height);
    if (Math.abs(p - last) < 0.001) return;
    last = p;
    node.style.setProperty("--p", p.toFixed(3));
    on?.(p);
  });
  return { destroy: stop };
}

/** Sticky cards in a list: each one learns how far the next has slid over it, as `--cover`. */
export function stacked(node: HTMLElement) {
  if (!animated()) return {};
  const cards = Array.from(node.children) as HTMLElement[];
  const stop = watch(node, () => {
    const boxes = cards.map((c) => ({ top: c.getBoundingClientRect().top, height: c.offsetHeight }));
    cards.forEach((card, i) => {
      const next = boxes[i + 1];
      const cover = next ? clamp((boxes[i].top + boxes[i].height - next.top) / boxes[i].height) : 0;
      card.style.setProperty("--cover", cover.toFixed(3));
    });
  });
  return { destroy: stop };
}
