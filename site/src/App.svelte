<script lang="ts">
  import Android from "./components/Android.svelte";
  import Apps from "./components/Apps.svelte";
  import Faq from "./components/Faq.svelte";
  import Features from "./components/Features.svelte";
  import Footer from "./components/Footer.svelte";
  import GetHams from "./components/GetHams.svelte";
  import Hero from "./components/Hero.svelte";
  import HowItWorks from "./components/HowItWorks.svelte";
  import Keys from "./components/Keys.svelte";
  import Nav from "./components/Nav.svelte";
  import Privacy from "./components/Privacy.svelte";
  import Statement from "./components/Statement.svelte";
  import TryIt from "./components/TryIt.svelte";
  import { initScroll } from "./lib/scroll";

  // After the page is in the DOM: the scroll-driven motion (GSAP). Children set up their own first.
  $effect(() => initScroll());
</script>

<Nav />
<main id="main">
  <Hero />
  <Apps />
  <Statement />
  <TryIt />
  <HowItWorks />
  <Features />
  <Android />
  <Privacy />
  <Keys />
  <Faq />
  <GetHams />
</main>
<Footer />
