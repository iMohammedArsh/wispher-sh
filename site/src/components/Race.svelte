<script lang="ts">
  // The speed of it: the same message typed at an average pace and said at a speaking pace.
  // Both clocks are real seconds at those paces; the animation runs RACE.speedup times faster so it
  // doesn't take half a minute to watch. The page reads as finished with no script, and under reduced
  // motion it stays that way.
  import { RACE } from "../lib/content";
  import { onceInView, reduced } from "../lib/motion";
  import Pill from "./Pill.svelte";

  const typedChars = RACE.written.length;
  const typeSecs = (typedChars / 5 / RACE.typingWpm) * 60;
  const saidWords = RACE.said.split(" ");
  const speakSecs = (saidWords.length / RACE.speakingWpm) * 60;
  const HEAR = 1; // seconds Hams takes to hear and clean it up
  const hamsSecs = speakSecs + HEAR;
  const times = $derived(Math.round(typeSecs / hamsSecs));

  // `t` is the clock in seconds. Resting at the end means "finished".
  let t = $state(Math.max(typeSecs, hamsSecs));
  let running = $state(false);
  let section: HTMLElement;
  let raf = 0;

  const typed = $derived(RACE.written.slice(0, Math.min(typedChars, Math.floor((t / 60) * RACE.typingWpm * 5))));
  const heard = $derived(saidWords.slice(0, Math.min(saidWords.length, Math.floor((t / 60) * RACE.speakingWpm))).join(" "));
  const hamsPhase = $derived(t < speakSecs ? "talking" : t < hamsSecs ? "hearing" : "done");
  const typingDone = $derived(t >= typeSecs);
  const sec = (n: number) => `${Math.min(n, t).toFixed(1)} s`;

  function play() {
    cancelAnimationFrame(raf);
    t = 0;
    running = true;
    const start = performance.now();
    const step = (now: number) => {
      t = Math.min(Math.max(typeSecs, hamsSecs), ((now - start) / 1000) * RACE.speedup);
      if (t >= Math.max(typeSecs, hamsSecs)) running = false;
      else raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
  }

  $effect(() => {
    if (!document.documentElement.classList.contains("anim") || reduced()) return;
    const stop = onceInView(section, play, "0px 0px -35% 0px");
    return () => {
      stop();
      cancelAnimationFrame(raf);
    };
  });
</script>

<section id="speed" class="sec" aria-labelledby="speed-title" bind:this={section}>
  <div class="container">
    <div class="head split">
      <h2 id="speed-title">Talk at the speed you think.</h2>
      <p class="lead">
        An average typist manages about {RACE.typingWpm} words a minute. Most people talk at {RACE.speakingWpm} or more. Here is one message, written both ways.
      </p>
    </div>

    <div class="race">
      <div class="lane">
        <div class="lane-who">
          <h3>Typing</h3>
          <output class="clock num">{sec(typeSecs)}</output>
          <p>{RACE.typingWpm} words a minute</p>
        </div>
        <p class="lane-text" aria-label="The message, typed by hand">{typed}{#if !typingDone}<span class="caret"></span>{/if}</p>
      </div>

      <div class="lane hams">
        <div class="lane-who">
          <h3>Hams</h3>
          <output class="clock num">{sec(hamsSecs)}</output>
          <p>{RACE.speakingWpm} words a minute, written clean</p>
        </div>
        <div class="lane-out">
          <p class="lane-text" aria-label="The message, written by Hams">
            {#if hamsPhase === "done"}{RACE.written}{:else}<span class="said">{heard}</span><span class="caret"></span>{/if}
          </p>
          <Pill
            state={hamsPhase === "talking"
              ? { kind: "recording", time: `0:${String(Math.max(1, Math.ceil(t))).padStart(2, "0")}` }
              : hamsPhase === "hearing"
                ? { kind: "working", label: "Polishing" }
                : { kind: "done", label: "Pasted into Mail" }}
          />
        </div>
      </div>
    </div>

    <div class="race-foot">
      <p class="verdict">About {times}× faster at these paces, and the ums are already gone.</p>
      <button class="btn btn-quiet" type="button" onclick={play} disabled={running}>{running ? "Running" : "Watch it again"}</button>
    </div>
    <p class="note">Shown {RACE.speedup}× faster than the clocks. Average typing and speaking speeds vary; yours may be higher or lower.</p>
  </div>
</section>
