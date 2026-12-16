<script lang="ts">
  // One dictation, left to right: the same sentence as it is at each of the four stages.
  import { STEPS, STEP_TEXT } from "../lib/content";
  import { diffWords } from "../../../src/lib/diff";
  import { onceInView } from "../lib/motion";
  import Pill from "./Pill.svelte";

  const heard = diffWords(STEP_TEXT.raw, STEP_TEXT.text).heard;
  let list: HTMLOListElement;

  $effect(() => onceInView(list, () => list.classList.add("is-in")));
</script>

<section id="how" class="sec band" aria-labelledby="how-title">
  <div class="container">
    <div class="head">
      <h2 id="how-title">From your voice to your cursor in about a second.</h2>
    </div>
    <ol class="stages" bind:this={list}>
      {#each STEPS as step, i (step.says)}
        <li style:--i={i}>
          <div class="stage-show" aria-hidden="true">
            {#if step.window === "empty"}
              <Pill state={step.pill} />
            {:else if step.window === "heard"}
              <p>{STEP_TEXT.raw}</p>
            {:else if step.window === "diff"}
              <p>{#each heard as run, r (r)}<span class={run.kind}>{run.words.join(" ")}</span>{" "}{/each}</p>
            {:else}
              <p class="clean">{STEP_TEXT.text}<span class="caret"></span></p>
            {/if}
          </div>
          <h3>{step.says}</h3>
          <p>{step.body}</p>
          <p class="when">{step.time}</p>
        </li>
      {/each}
    </ol>
  </div>
</section>
