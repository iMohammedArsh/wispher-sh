<script lang="ts">
  // The two apps as equals: what each does, how to get it, and what it looks like.
  import { ANDROID_POINTS, ANDROID_REQUIRES, MAC_POINTS, MAC_REQUIRES, PLAY_LIVE, PLAY_TEXT, PLAY_URL, SITE } from "../lib/content";
  import { scrollLinked } from "../lib/scroll";
  import Phone from "./Phone.svelte";
</script>

<section class="sec" aria-labelledby="two-title">
  <div class="container" use:scrollLinked={{ mode: "enter", end: 0.1 }}>
    <div class="head center">
      <h2 id="two-title">Two apps, one account.</h2>
    </div>
    <div class="two">
      <article class="plat" id="mac">
        <h3>Hams on your Mac</h3>
        <ul class="points">
          {#each MAC_POINTS as point (point)}<li>{point}</li>{/each}
        </ul>
        <div class="plat-get">
          <a class="btn" href="{SITE}/install-guide/" data-install>Get it for Mac</a>
          <p>{MAC_REQUIRES}. Free.</p>
        </div>
        <div class="plat-pic mac-pic">
          <picture>
            <source media="(prefers-color-scheme: dark)" srcset="img/app/home-dark.jpg?v=2" />
            <img src="img/app/home-light.jpg?v=2" width="1770" height="1140" alt="The Home screen of Hams on a Mac: what was heard beside what was written." loading="lazy" />
          </picture>
        </div>
      </article>

      <article class="plat" id="android">
        <h3>Hams on your phone</h3>
        <ul class="points">
          {#each ANDROID_POINTS as point (point)}<li>{point}</li>{/each}
        </ul>
        <div class="plat-get">
          <a class="btn" href={PLAY_LIVE ? PLAY_URL : "#android"}>{PLAY_TEXT}</a>
          <p>{ANDROID_REQUIRES}. Free.</p>
        </div>
        <div class="plat-pic phone-pic">
          <Phone />
        </div>
      </article>
    </div>
  </div>
</section>
