<script lang="ts">
  import Faq from "./components/Faq.svelte";
  import Features from "./components/Features.svelte";
  import Footer from "./components/Footer.svelte";
  import GetHams from "./components/GetHams.svelte";
  import Hero from "./components/Hero.svelte";
  import HowItWorks from "./components/HowItWorks.svelte";
  import LaunchBar from "./components/LaunchBar.svelte";
  import Nav from "./components/Nav.svelte";
  import Platforms from "./components/Platforms.svelte";
  import Privacy from "./components/Privacy.svelte";
  import Proof from "./components/Proof.svelte";
  import Race from "./components/Race.svelte";
  import TryIt from "./components/TryIt.svelte";
</script>

<LaunchBar />
<Nav />
<main id="main">
  <Hero />
  <Proof />
  <Race />
  <HowItWorks />
  <Platforms />
  <Features />
  <TryIt />
  <Privacy />
  <Faq />
  <GetHams />
</main>
<Footer />
