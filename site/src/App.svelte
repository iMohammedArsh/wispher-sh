<script lang="ts">
  import Anywhere from "./components/Anywhere.svelte";
  import Cleanup from "./components/Cleanup.svelte";
  import Faq from "./components/Faq.svelte";
  import Features from "./components/Features.svelte";
  import Footer from "./components/Footer.svelte";
  import GetHams from "./components/GetHams.svelte";
  import Hero from "./components/Hero.svelte";
  import InstallDialog from "./components/InstallDialog.svelte";
  import LaunchBar from "./components/LaunchBar.svelte";
  import Nav from "./components/Nav.svelte";
  import Platforms from "./components/Platforms.svelte";
  import Privacy from "./components/Privacy.svelte";
  import Race from "./components/Race.svelte";
  import TryIt from "./components/TryIt.svelte";
  import Xmas from "./components/Xmas.svelte";
</script>

<Xmas />
<LaunchBar />
<Nav />
<main id="main">
  <Hero />
  <Anywhere />
  <Cleanup />
  <Race />
  <Platforms />
  <Features />
  <TryIt />
  <Privacy />
  <Faq />
  <GetHams />
</main>
<Footer />
<InstallDialog />
