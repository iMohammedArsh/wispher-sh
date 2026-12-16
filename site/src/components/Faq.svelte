<script lang="ts">
  // One answer open at a time. The install guide's address in the first answer is a link.
  import { FAQ } from "../lib/content";

  const GUIDE = "hams.wusla.co/install-guide";
</script>

<section id="faq" class="sec" aria-labelledby="faq-title">
  <div class="container faq-grid">
    <div>
      <h2 id="faq-title">Before you install.</h2>
    </div>
    <div class="faq">
      {#each FAQ as item, i (item.q)}
        <details name="faq" open={i === 0}>
          <summary>{item.q}</summary>
          <div class="ans">
            {#each item.a as paragraph (paragraph)}
              <p>{#each paragraph.split(GUIDE) as part, p (p)}{#if p}<a href="https://{GUIDE}/">{GUIDE}</a>{/if}{part}{/each}</p>
            {/each}
          </div>
        </details>
      {/each}
    </div>
  </div>
</section>
