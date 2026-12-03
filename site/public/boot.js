// Runs before the first paint so the entrance animations start from a hidden state without a flash.
// Same-origin (the CSP allows only 'self' scripts). Under reduced motion nothing animates.
try {
  if (!matchMedia("(prefers-reduced-motion: reduce)").matches) document.documentElement.classList.add("anim");
} catch (e) {}
