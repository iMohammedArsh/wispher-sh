// The quiet music behind setup, made on the spot with WebAudio: a slow four-chord loop
// with a few soft plucked notes. Nothing to download, and nothing borrowed.

/** Cmaj7, Am7, Fmaj7, G6. */
const CHORDS = [
  [261.63, 329.63, 392.0, 493.88],
  [220.0, 261.63, 329.63, 392.0],
  [174.61, 220.0, 261.63, 329.63],
  [196.0, 246.94, 293.66, 329.63],
];
export const BAR_SECONDS = 3.6;

function note(ctx: BaseAudioContext, out: AudioNode, type: OscillatorType, hz: number, at: number, peak: number, attack: number, end: number) {
  const osc = ctx.createOscillator();
  const gain = ctx.createGain();
  osc.type = type;
  osc.frequency.value = hz;
  gain.gain.setValueAtTime(0, at);
  gain.gain.linearRampToValueAtTime(peak, at + attack);
  gain.gain.exponentialRampToValueAtTime(0.0001, at + end);
  osc.connect(gain).connect(out);
  osc.start(at);
  osc.stop(at + end + 0.05);
}

/** One chord of the loop, starting at `at`. */
export function scheduleBar(ctx: BaseAudioContext, out: AudioNode, index: number, at: number) {
  const chord = CHORDS[index % CHORDS.length];
  for (const hz of chord) note(ctx, out, "sine", hz / 2, at, 0.03, 1.2, BAR_SECONDS + 1.4);
  [0, 2, 1, 3].forEach((i, beat) => note(ctx, out, "triangle", chord[i] * 2, at + (beat * BAR_SECONDS) / 4, 0.018, 0.02, 1.1));
}

export function setupMusic() {
  let ctx: AudioContext | null = null;
  let master: GainNode | null = null;
  let timer: ReturnType<typeof setInterval> | undefined;
  let hush: ReturnType<typeof setTimeout> | undefined;
  let next = 0;
  let bar = 0;

  function fill() {
    if (!ctx || !master || ctx.state !== "running") return;
    next = Math.max(next, ctx.currentTime + 0.1);
    while (next < ctx.currentTime + 0.6) {
      scheduleBar(ctx, master, bar++, next);
      next += BAR_SECONDS;
    }
  }

  function ramp(to: number, seconds: number) {
    if (!ctx || !master) return;
    master.gain.cancelScheduledValues(ctx.currentTime);
    master.gain.setValueAtTime(master.gain.value, ctx.currentTime);
    master.gain.linearRampToValueAtTime(to, ctx.currentTime + seconds);
  }

  return {
    /** Fade in. Safe to call again: a browser may only let sound start on a click. */
    play() {
      if (typeof AudioContext === "undefined") return;
      if (!ctx) {
        ctx = new AudioContext();
        master = ctx.createGain();
        master.gain.value = 0;
        master.connect(ctx.destination);
      }
      clearTimeout(hush);
      void ctx.resume().then(fill);
      ramp(1, 1.5);
      timer ??= setInterval(fill, 200);
    },
    /** Fade out quickly: the microphone may be about to open. */
    pause() {
      if (!ctx) return;
      ramp(0, 0.4);
      clearTimeout(hush);
      hush = setTimeout(() => {
        clearInterval(timer);
        timer = undefined;
        void ctx?.suspend();
      }, 450);
    },
    close() {
      clearInterval(timer);
      clearTimeout(hush);
      void ctx?.close();
      ctx = master = null;
    },
  };
}
