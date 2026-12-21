// The demos' one state machine: hold to talk, let go, and the clean-up writes it. The Mac demo's key
// and the phone demo's space bar both drive it. It plays a written sample; no microphone is involved.
import { clean } from "./clean";
import type { Sample } from "./content";

export const WORD_MS = 180;
/** A shorter press is a tap. */
export const TAP_MS = 300;
export const WRITE_MS = 600;

export class Dictation {
  index = $state(0);
  phase = $state<"recording" | "working" | "done">("done");
  said = $state(0);
  handsFree = $state(false);
  /** The finished dictation on show. The first is already written, so the page reads as finished with no script. */
  heard = $state("");
  written = $state("");

  readonly samples: Sample[];
  /** On the Mac a tap means hands-free. On the phone's space bar a tap types a space, so nothing records. */
  readonly tapLocks: boolean;
  #spoken = new Set<number>();
  #pressedAt = 0;
  /** What was on show before this press, to go back to if it is a tap or gets cancelled. */
  #before = { index: 0, heard: "", written: "" };
  #tick: ReturnType<typeof setInterval> | undefined;
  #timer: ReturnType<typeof setTimeout> | undefined;

  constructor(samples: Sample[], { tapLocks = true } = {}) {
    this.samples = samples;
    this.tapLocks = tapLocks;
    this.heard = samples[0].raw;
    this.written = samples[0].text;
  }

  get words() {
    return this.samples[this.index].raw.split(/\s+/);
  }

  /** What has been said so far in this recording. */
  get partial() {
    return this.words.slice(0, this.said).join(" ");
  }

  get seconds() {
    return Math.min(9, Math.max(1, Math.ceil(this.said / 3)));
  }

  stop() {
    clearInterval(this.#tick);
    clearTimeout(this.#timer);
  }

  /** Shows sample `i` as already written. */
  show(i: number) {
    this.stop();
    this.index = i;
    this.phase = "done";
    this.heard = this.samples[i].raw;
    this.written = this.samples[i].text;
  }

  /** Drops the recording and leaves the page as it was. */
  cancel() {
    this.stop();
    const { index, heard, written } = this.#before;
    this.index = index;
    this.heard = heard;
    this.written = written;
    this.phase = "done";
  }

  press() {
    if (this.phase === "recording") {
      if (this.handsFree) this.finish();
      return;
    }
    this.stop();
    this.#before = { index: this.index, heard: this.heard, written: this.written };
    if (this.#spoken.has(this.index)) this.index = (this.index + 1) % this.samples.length;
    this.said = 0;
    this.handsFree = false;
    this.phase = "recording";
    this.#pressedAt = performance.now();
    this.#tick = setInterval(() => {
      if (this.said < this.words.length) this.said += 1;
      if (this.said < this.words.length) return;
      clearInterval(this.#tick);
      if (this.handsFree) this.finish();
    }, WORD_MS);
  }

  /** Returns true when the press was a tap that recorded nothing. */
  release() {
    if (this.phase !== "recording" || this.handsFree) return false;
    if (performance.now() - this.#pressedAt < TAP_MS) {
      if (!this.tapLocks) {
        this.cancel();
        return true;
      }
      this.handsFree = true;
      if (this.said >= this.words.length) this.finish();
    } else if (this.said === 0) this.cancel();
    else this.finish();
    return false;
  }

  /** The whole sample, hands-free: the first showing, and a screen reader's click. */
  play() {
    if (this.phase === "recording") return;
    this.press();
    this.handsFree = true;
  }

  finish() {
    if (this.phase !== "recording") return;
    clearInterval(this.#tick);
    this.#spoken.add(this.index);
    const all = this.said >= this.words.length;
    const raw = this.partial;
    // The whole sentence gets the app's style; a part of it gets the plain clean-up.
    const out = all ? this.samples[this.index].text : clean(raw);
    this.heard = raw;
    this.phase = "working";
    this.#timer = setTimeout(() => {
      this.written = out;
      this.phase = "done";
    }, WRITE_MS);
  }
}
