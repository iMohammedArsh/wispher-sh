// Shows live text the way someone types it: a word at a time, instead of a whole
// sentence popping in when the engine answers. Pure TypeScript with no imports, so
// the overlay bundle can use it and stay tiny.
//
// If the engine rewrites what was already shown (a polished version of a finished
// sentence arrives while the speaker goes on), the rewrite is swapped in place at
// once, word for word, and typing goes on after it. Nothing is deleted and retyped.

/** Pause between words, in ms. */
const WORD_MS = 35;
/** However much is waiting, it all shows within this long, so the text never lags behind the voice. */
const CATCH_UP_MS = 1200;
const NEXT_WORD = /^\s*\S+\s*/;

export interface Reveal {
  /** The engine's latest text for the whole thing. */
  set(text: string): void;
  /** Forget everything and show nothing (a new recording). */
  clear(): void;
  /** Stop the timer (the view is going away). */
  stop(): void;
}

/** The first `n` words of `text`, with the space after the last one. */
function firstWords(text: string, n: number): string {
  let end = 0;
  for (let i = 0; i < n; i++) {
    const word = NEXT_WORD.exec(text.slice(end))?.[0];
    if (!word) break;
    end += word.length;
  }
  return text.slice(0, end);
}

const wordCount = (text: string) => (text.match(/\S+/g) ?? []).length;

/** `show` is called with the text to display each time it grows. `rewrote` is set when words already on screen were replaced. */
export function createReveal(show: (text: string, rewrote?: boolean) => void, animate = !reducedMotion()): Reveal {
  let shown = "";
  let target = "";
  let timer: ReturnType<typeof setTimeout> | undefined;

  const emit = (text: string, rewrote = false) => {
    if (text !== shown) {
      shown = text;
      show(shown, rewrote);
    }
  };

  // Words shown per tick: one, unless so much is waiting that one at a time would
  // take longer than CATCH_UP_MS. Fixed per `set`, so the pace stays even.
  let perTick = 1;

  const step = () => {
    timer = undefined;
    let next = shown;
    for (let i = 0; i < perTick; i++) {
      const word = NEXT_WORD.exec(target.slice(next.length))?.[0];
      if (!word) break;
      next += word;
    }
    emit(next);
    if (shown.length < target.length) timer = setTimeout(step, WORD_MS);
  };

  return {
    set(text) {
      target = text;
      if (!animate) return emit(text);
      if (!target.startsWith(shown)) emit(firstWords(target, wordCount(shown)), true);
      const waiting = wordCount(target.slice(shown.length));
      perTick = Math.max(1, Math.ceil(waiting / (CATCH_UP_MS / WORD_MS)));
      if (waiting > 0 && timer === undefined) timer = setTimeout(step, WORD_MS);
    },
    clear() {
      if (timer !== undefined) clearTimeout(timer);
      timer = undefined;
      target = "";
      emit("");
    },
    stop() {
      if (timer !== undefined) clearTimeout(timer);
      timer = undefined;
    },
  };
}

function reducedMotion(): boolean {
  try {
    return typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
  } catch {
    return false;
  }
}
