<script lang="ts">
  // One dictation in three moves. Drag the slider (or pick a move) and the same sentence changes.
  import { diffWords } from "../../../src/lib/diff";
  import { STEPS, STEP_TEXT } from "../lib/content";
  import Pill from "./Pill.svelte";

  const heard = diffWords(STEP_TEXT.raw, STEP_TEXT.text).heard;
  let step = $state(0);
</script>

<section id="how" class="sec" aria-labelledby="how-title">
  <div class="container">
    <h2 id="how-title">From your voice to the page.</h2>

    <div class="how">
      <div class="how-words">
        {#each STEPS as s, i (s.name)}
          <div class="how-step" hidden={step !== i}>
            <h3>{s.name}</h3>
            <p><b>On the Mac.</b> {s.mac}</p>
            <p><b>On your phone.</b> {s.phone}</p>
          </div>
        {/each}
      </div>

      <div class="how-show" data-ui aria-hidden="true">
        {#key step}
          <div class="how-card">
            {#if STEPS[step].window === "talk"}
              <div class="how-keys">
                <span class="how-key">⌥ right option</span>
                <span class="how-key wide">hold to talk</span>
              </div>
              <Pill state={{ kind: "recording", time: "0:04" }} />
            {:else if STEPS[step].window === "heard"}
              <p>{STEP_TEXT.raw}</p>
              <Pill state={{ kind: "working", label: "Hearing" }} />
            {:else}
              <p class="struck">{#each heard as run, r (r)}<span class={run.kind}>{run.words.join(" ")}</span>{" "}{/each}</p>
              <p class="clean">{STEP_TEXT.text}</p>
              <Pill state={{ kind: "done", label: "Pasted" }} />
            {/if}
          </div>
        {/key}
      </div>

      <div class="how-slide">
        <input type="range" min="0" max={STEPS.length - 1} step="1" bind:value={step} aria-label="Move through the dictation" aria-valuetext={STEPS[step].name} />
        <div class="how-names">
          {#each STEPS as s, i (s.name)}
            <button type="button" aria-pressed={step === i} onclick={() => (step = i)}>{s.name}</button>
          {/each}
        </div>
      </div>
    </div>
  </div>
</section>
