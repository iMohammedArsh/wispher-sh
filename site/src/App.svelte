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
  import NewYear from "./components/NewYear.svelte";
  import NightSky from "./components/NightSky.svelte";
  import Platforms from "./components/Platforms.svelte";
  import Privacy from "./components/Privacy.svelte";
  import Race from "./components/Race.svelte";
  import TryIt from "./components/TryIt.svelte";
</script>

<NewYear />
<LaunchBar />
<Nav />
<main id="main">
  <Hero />
  <NightSky />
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
