// The page's scroll motion, built on GSAP and ScrollTrigger (both free). Called once from App.svelte,
// in the browser only, and only when boot.js set `.anim` (so never under reduced motion).
// Everything is undone by the returned function. The pinned "One dictation" story lives in
// components/HowItWorks.svelte, because its state is part of what that component draws.
import { animated, useGsap } from "./gsap";

const REVEAL = "[data-reveal]";

export function initScroll(): () => void {
  if (!animated()) return () => {};
  const { gsap, ScrollTrigger } = useGsap();

  const ctx = gsap.context(() => {
    // Headings: each word rises out of a mask.
    document.querySelectorAll<HTMLElement>("h2").forEach((heading) => {
      const words = heading.querySelectorAll(".sw > span");
      if (!words.length) return;
      gsap.set(words, { yPercent: 115 });
      ScrollTrigger.create({
        trigger: heading,
        start: "top 88%",
        once: true,
        onEnter: () => gsap.to(words, { yPercent: 0, duration: 1, ease: "power4.out", stagger: 0.06 }),
      });
    });

    // The statement: its words go from faint to full ink as you scroll through it.
    const statement = gsap.utils.toArray<HTMLElement>("#statement .sw2");
    if (statement.length) {
      gsap.set(statement, { opacity: 0.16 });
      gsap.to(statement, {
        opacity: 1,
        ease: "none",
        stagger: 0.12,
        scrollTrigger: { trigger: "#statement", start: "top 82%", end: "bottom 48%", scrub: 0.6 },
      });
    }

    // Hero: the headline and the words drift up faster than the Mac beside them.
    [
      [".hero h1", -64],
      [".hero-copy", -36],
    ].forEach(([target, y]) =>
      gsap.to(target as string, { y: y as number, ease: "none", scrollTrigger: { trigger: ".hero", start: "top top", end: "bottom top", scrub: true } }),
    );

    // Everything else rises into place, a few at a time.
    gsap.set(REVEAL, { opacity: 0, y: 34 });
    ScrollTrigger.batch(REVEAL, {
      start: "top 90%",
      once: true,
      onEnter: (batch) => gsap.to(batch, { opacity: 1, y: 0, duration: 0.9, ease: "power3.out", stagger: 0.09, overwrite: true, clearProps: "opacity,transform" }),
    });

    // The Mac app tips up and settles as it arrives.
    gsap.fromTo(
      ".app",
      { opacity: 0.2, y: 60, rotateX: 10, scale: 0.94, transformPerspective: 1400, transformOrigin: "50% 100%" },
      { opacity: 1, y: 0, rotateX: 0, scale: 1, ease: "none", scrollTrigger: { trigger: ".app", start: "top 98%", end: "top 40%", scrub: 0.6 } },
    );

    ScrollTrigger.sort();
  });

  // Fonts and images change heights: measure again once they are in.
  const refresh = () => ScrollTrigger.refresh();
  document.fonts?.ready.then(refresh);
  addEventListener("load", refresh);

  // In-page links glide (and land below the nav, via scroll-padding-top). ScrollTrigger measures the page
  // itself, so smooth scrolling is done here rather than with CSS `scroll-behavior`, which fights its pins.
  const onClick = (e: MouseEvent) => {
    const link = (e.target as Element).closest<HTMLAnchorElement>('a[href^="#"]');
    if (!link || e.defaultPrevented || e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
    const target = link.hash.length > 1 ? document.getElementById(link.hash.slice(1)) : null;
    if (!target) return;
    e.preventDefault();
    target.scrollIntoView({ behavior: "smooth" });
    history.pushState(null, "", link.hash);
  };
  document.addEventListener("click", onClick);

  return () => {
    document.removeEventListener("click", onClick);
    removeEventListener("load", refresh);
    ctx.revert();
  };
}
