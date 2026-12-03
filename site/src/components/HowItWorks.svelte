<script lang="ts">
  // One dictation, step by step. On a big screen the section pins while you scroll: the steps light up one
  // at a time on the left and a Notes window plays the same four stages on the right. Everywhere else
  // (a phone, a short window, reduced motion, no script) it is the four steps in a row.
  import { STEPS, STEP_TEXT, type PillState } from "../lib/content";
  import { animated, useGsap } from "../lib/gsap";
  import Pair from "./Pair.svelte";
  import Pill from "./Pill.svelte";
  import Words from "./Words.svelte";

  let grid: HTMLElement;
  let steps: HTMLElement;
  let pinned = $state(false);
  let progress = $state(0);

  const heardWords = STEP_TEXT.raw.split(/\s+/);
  const stage = $derived(pinned ? Math.max(0, Math.min(3, Math.floor(progress * 4))) : 0);
  const sub = $derived(progress * 4 - stage);
  // While you "talk" (the first quarter) the heard words appear one by one.
  const typed = $derived(stage === 0 ? Math.max(1, Math.min(heardWords.length, Math.ceil(Math.min(1, sub * 1.25) * heardWords.length))) : heardWords.length);
  const pill = $derived<PillState>(stage === 0 ? { kind: "recording", time: `0:0${Math.min(9, Math.ceil(typed / 3))}` } : STEPS[stage].pill);
  const raw = $derived(heardWords.slice(0, typed).join(" "));

  $effect(() => {
    if (!animated()) return;
    const { gsap, ScrollTrigger } = useGsap();
    const root = document.documentElement;
    const mm = gsap.matchMedia();
    mm.add("(min-width: 981px) and (min-height: 700px)", () => {
      root.classList.add("g-pin");
      pinned = true;
      const trigger = ScrollTrigger.create({
        trigger: grid,
        start: "top 96px",
        end: () => `+=${Math.round(innerHeight * 2.2)}`,
        pin: true,
        anticipatePin: 1,
        invalidateOnRefresh: true,
        refreshPriority: 1,
        onUpdate: (self) => (progress = self.progress),
      });
      return () => {
        trigger.kill();
        root.classList.remove("g-pin");
        pinned = false;
        progress = 0;
      };
    });

    // Unpinned: the line across the top of the steps draws itself once.
    const line = ScrollTrigger.create({ trigger: steps, start: "top 80%", once: true, onEnter: () => steps.classList.add("in") });
    return () => {
      line.kill();
      mm.revert();
    };
  });
</script>

<section id="how" aria-labelledby="how-title">
  <div class="wrap">
    <div class="how-grid" bind:this={grid}>
      <div class="how-left">
        <div class="steps-head">
          <span class="eyebrow" data-reveal>One dictation</span>
          <h2 id="how-title"><Words text="From your voice to your cursor in about a second." /></h2>
        </div>
        <ol class="steps" bind:this={steps}>
          {#each STEPS as step, i (step.says)}
            <li class:on={pinned && stage === i}>
              <span class="t">{step.time}</span>
              <h3>{step.says}</h3>
              <p>{step.body}</p>
              <div class="mini"><Pill state={step.pill} /></div>
            </li>
          {/each}
        </ol>
      </div>
      <div class="demo" aria-hidden="true">
        <div class="win">
          <div class="win-bar"><i></i><i></i><i></i><b>Notes · Launch plan</b></div>
          <div class="compose">
            <div class="ctx">New note</div>
            <div class="body">{#if stage === 3}{STEP_TEXT.text}{:else}<span class="caret"></span>{/if}</div>
          </div>
        </div>
        <Pair {raw} text={stage >= 2 ? STEP_TEXT.text : ""} />
        <div class="stage-pill"><Pill state={pill} /></div>
      </div>
    </div>
  </div>
</section>
