<script lang="ts">
  // "Tell someone": plain links to share the page, and a copy button. No share scripts, so nothing
  // from another site loads here. Links open the other site's own share screen.
  import { SHARE_TEXT, SITE } from "../lib/content";

  let copied = $state(false);
  const enc = encodeURIComponent;
  const links = [
    { name: "Post on X", href: `https://x.com/intent/post?text=${enc(SHARE_TEXT)}&url=${enc(SITE)}` },
    { name: "LinkedIn", href: `https://www.linkedin.com/sharing/share-offsite/?url=${enc(SITE)}` },
    { name: "WhatsApp", href: `https://wa.me/?text=${enc(`${SHARE_TEXT} ${SITE}`)}` },
  ];

  async function copy() {
    try {
      await navigator.clipboard.writeText(SITE);
      copied = true;
      setTimeout(() => (copied = false), 2000);
    } catch {
      // No clipboard access: the link is in the address bar already.
    }
  }
</script>

<div class="share">
  <span class="share-lab">Know someone who types all day? Send them Hams.</span>
  <span class="share-row">
    {#each links as link (link.name)}
      <a class="btn btn-ghost" href={link.href} target="_blank" rel="noopener noreferrer">{link.name}</a>
    {/each}
    <button class="btn btn-ghost" type="button" onclick={copy}>{copied ? "Link copied" : "Copy link"}</button>
  </span>
</div>
