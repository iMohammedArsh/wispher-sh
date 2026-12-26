<script lang="ts">
  // New Year's night. Scrolling through it counts down to midnight over a city whose windows light up,
  // then the sky says Happy New Year and writes whatever wish the visitor types, cleaned up the way Hams
  // would. It all happens in the browser. Without motion, or with the fireworks off, it is a still card.
  import { onMount } from "svelte";
  import { newYear } from "../lib/fireworks";
  import { countAt, wish, wrap } from "../lib/night";
  import { party } from "../lib/party.svelte";
  import { animated, scrollLinked } from "../lib/scroll";
  import { createSky, pick, COLOURS } from "../lib/sky";

  let section: HTMLElement;
  let canvas: HTMLCanvasElement;
  let count = $state(5);
  let moves = $state(false);
  let year = $state(2027);
  let said = $state("");
  let wrote = $state("");
  let loud = $state(false);
  const live = $derived(moves && !party.off);

  // Set while the sky is running.
  let show: { step: (next: number, was: number) => void; send: (text: string) => void; at: (x: number, y: number) => void } | undefined;
  let audio: AudioContext | undefined;
  let hiss: AudioBuffer;
  let boomed = 0;

  onMount(() => {
    moves = animated();
    year = newYear(new Date());
    return () => void audio?.close();
  });

  function scrolledTo(p: number) {
    const next = countAt(p);
    if (next === count) return;
    const was = count;
    count = next;
    show?.step(next, was);
  }

  function sound() {
    loud = !loud;
    if (!loud) return;
    if (!audio) {
      audio = new AudioContext();
      hiss = audio.createBuffer(1, audio.sampleRate, audio.sampleRate);
      const data = hiss.getChannelData(0);
      for (let i = 0; i < data.length; i++) data[i] = Math.random() * 2 - 1;
    }
    void audio.resume();
    boom();
  }

  /** A firework's thud, made from hiss: no sound file. */
  function boom() {
    if (!loud || !audio || performance.now() - boomed < 90) return;
    boomed = performance.now();
    const now = audio.currentTime;
    const source = audio.createBufferSource();
    source.buffer = hiss;
    const low = audio.createBiquadFilter();
    low.type = "lowpass";
    low.frequency.setValueAtTime(600 + Math.random() * 900, now);
    low.frequency.exponentialRampToValueAtTime(90, now + 0.8);
    const gain = audio.createGain();
    gain.gain.setValueAtTime(0.35, now);
    gain.gain.exponentialRampToValueAtTime(0.001, now + 0.9);
    source.connect(low).connect(gain).connect(audio.destination);
    source.start(now);
    source.stop(now + 1);
  }

  function send(e: SubmitEvent) {
    e.preventDefault();
    const text = new FormData(e.currentTarget as HTMLFormElement).get("wish")?.toString() ?? "";
    said = text.trim();
    wrote = wish(said);
    if (wrote) show?.send(wrote);
  }

  $effect(() => {
    const ctx = canvas.getContext("2d");
    if (!live || !ctx) return;

    let w = 0;
    let h = 0;
    let seen = false;
    let flash = 0;
    let glow = COLOURS[0];
    let storm: ReturnType<typeof setInterval> | undefined;
    const later = new Set<ReturnType<typeof setTimeout>>();
    let stars: { x: number; y: number; r: number; phase: number }[] = [];
    let city: { x: number; w: number; h: number; windows: { x: number; y: number; at: number }[] }[] = [];

    const after = (ms: number, run: () => void) => {
      const timer = setTimeout(() => {
        later.delete(timer);
        run();
      }, ms);
      later.add(timer);
    };

    function build() {
      stars = Array.from({ length: Math.round((w * h) / 9000) }, () => ({ x: Math.random() * w, y: Math.random() * h * 0.75, r: 0.4 + Math.random() * 1.2, phase: Math.random() * 6.3 }));
      city = [];
      for (let x = -10; x < w; ) {
        const wide = 36 + Math.random() * 54;
        const tall = h * (0.07 + Math.random() * 0.15);
        const windows = [];
        for (let wy = h - tall + 10; wy < h - 8; wy += 14) for (let wx = x + 8; wx < x + wide - 10; wx += 13) windows.push({ x: wx, y: wy, at: Math.random() });
        city.push({ x, w: wide, h: tall, windows });
        x += wide + 3;
      }
    }

    // The stars behind, and the city in front. More windows are lit the closer midnight is.
    function front(dt: number, now: number) {
      flash = Math.max(0, flash - dt * 2.2);
      ctx!.fillStyle = "#ffffff";
      for (const s of stars) {
        ctx!.globalAlpha = 0.25 + 0.35 * (1 + Math.sin(now / 600 + s.phase));
        ctx!.fillRect(s.x, s.y, s.r, s.r);
      }
      const awake = count === 0 ? 0.75 : 0.08 + (5 - count) * 0.1;
      for (const b of city) {
        ctx!.globalAlpha = 1;
        ctx!.fillStyle = "#020b10";
        ctx!.fillRect(b.x, h - b.h, b.w, b.h);
        ctx!.globalAlpha = flash * 0.2;
        ctx!.fillStyle = glow;
        ctx!.fillRect(b.x, h - b.h, b.w, b.h);
        ctx!.globalAlpha = 0.85;
        ctx!.fillStyle = "#ffd978";
        for (const win of b.windows) if (win.at < awake) ctx!.fillRect(win.x, win.y, 5, 7);
      }
    }

    const sky = createSky(canvas, ctx, {
      fade: 0.22,
      front,
      onBang: (colour) => {
        glow = colour;
        flash = 1;
        boom();
      },
    });

    const size = () => {
      w = canvas.clientWidth;
      h = canvas.clientHeight;
      sky.size(w, h);
      build();
    };

    // To the sides and along the top, so the words stay clear.
    const volley = () => {
      const side = pick([0.05, 0.72]);
      sky.rocket(w * (side + Math.random() * 0.23), h * (0.1 + Math.random() * 0.4));
    };

    const happy = () => {
      sky.clearWords();
      const lines = w < 700 ? ["HAPPY", String(year)] : [`HAPPY ${year}`];
      sky.write(lines, { x: w / 2, y: h * 0.3, tall: Math.min(150, w / 3.6), hold: 1e9, colour: "#ffd978" });
    };

    const quiet = () => {
      clearInterval(storm);
      storm = undefined;
      later.forEach(clearTimeout);
      later.clear();
      sky.clearWords();
    };

    const midnight = () => {
      if (storm) return;
      for (let i = 0; i < 12; i++) after(i * 110, () => sky.rocket(w * (0.06 + ((i * 5) % 12) * 0.08), h * (0.1 + Math.random() * 0.35)));
      after(500, happy);
      storm = setInterval(volley, 650);
    };

    show = {
      step(next, was) {
        if (!seen) return;
        if (next === 0) return midnight();
        if (was === 0) {
          quiet();
          wrote = "";
        }
        if (next < was) sky.rocket(w * (next % 2 ? 0.22 : 0.78), h * (0.18 + Math.random() * 0.2));
      },
      send(text) {
        sky.clearWords();
        later.forEach(clearTimeout);
        later.clear();
        sky.rocket(w / 2, h * 0.3, () => {
          sky.bang(w / 2, h * 0.3);
          sky.write(wrap(text, w < 700 ? 16 : 28), { x: w / 2, y: h * 0.3, tall: Math.min(72, w / 8), hold: 5 });
          after(6500, happy);
        });
      },
      at: (x, y) => sky.rocket(x, y),
    };

    const watch = new IntersectionObserver(([entry]) => {
      seen = entry.isIntersecting;
      if (seen) {
        sky.hold();
        if (count === 0) midnight();
      } else {
        quiet();
        sky.stop();
      }
    });

    // Follows the canvas itself: it has no size yet when this first runs, while the card is still "still".
    const fit = new ResizeObserver(size);
    fit.observe(canvas);
    watch.observe(section);
    return () => {
      show = undefined;
      watch.disconnect();
      fit.disconnect();
      quiet();
      sky.stop();
    };
  });

  function tap(e: MouseEvent) {
    if ((e.target as Element).closest("button, input, form")) return;
    const box = canvas.getBoundingClientRect();
    show?.at(e.clientX - box.left, e.clientY - box.top);
  }
</script>

<div class="newyear-only">
  <section class="night" class:still={!live} id="night" aria-labelledby="night-title" bind:this={section} use:scrollLinked={{ mode: "pin", on: scrolledTo }}>
    <!-- Tapping the sky is a bonus on top of scrolling; nothing is only reachable this way. -->
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="night-stage" onclick={tap}>
      <canvas bind:this={canvas} aria-hidden="true"></canvas>
      <span class="moon" aria-hidden="true"></span>
      <h2 id="night-title" class:sr={live}>Happy {year}</h2>
      {#if live && count > 0}
        <div class="night-clock">
          <p>Scroll to midnight</p>
          {#key count}<p class="night-count">{count}</p>{/key}
        </div>
      {:else}
        <div class="night-wish">
          <form onsubmit={send}>
            <label for="wish">Write a wish for {year}. Say it messy.</label>
            <div>
              <input id="wish" name="wish" maxlength="70" autocomplete="off" placeholder="um this year i want to uh travel more" />
              <button type="submit">Send it up</button>
            </div>
          </form>
          {#if wrote}
            <p class="night-wrote" role="status"><s>{said}</s> <b>{wrote}</b></p>
          {:else}
            <p class="night-small">Hams takes out the ums. Your words stay on this page.</p>
          {/if}
          {#if live}
            <button class="night-sound" type="button" aria-pressed={loud} onclick={sound}>{loud ? "Sound is on" : "Turn the sound on"}</button>
          {/if}
        </div>
      {/if}
    </div>
  </section>
</div>
