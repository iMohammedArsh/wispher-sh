// GSAP and ScrollTrigger (both free) behind one registration, plus the gate every scroll effect checks:
// boot.js sets `.anim` only when the visitor hasn't asked for reduced motion, so with it off nothing here runs
// and the page is simply laid out in full.
import { gsap } from "gsap";
import { ScrollTrigger } from "gsap/ScrollTrigger";

let registered = false;

export function useGsap() {
  if (!registered) {
    gsap.registerPlugin(ScrollTrigger);
    registered = true;
  }
  return { gsap, ScrollTrigger };
}

export const animated = () => typeof document !== "undefined" && document.documentElement.classList.contains("anim");
