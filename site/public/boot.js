// Runs before the first paint so the entrance animations start from a hidden state without a flash.
// Same-origin (the CSP allows only 'self' scripts). Under reduced motion nothing animates.
try {
  if (!matchMedia("(prefers-reduced-motion: reduce)").matches) document.documentElement.classList.add("anim");
} catch (e) {}
// The Christmas dress (xmas.css): December to 6 January by the visitor's own calendar, then gone by
// itself. `?xmas` shows it any day and `?xmas=0` hides it, for looking at it.
try {
  var asked = /[?&]xmas(=([^&]*))?(&|$)/.exec(location.search);
  var today = new Date();
  var season = today.getMonth() === 11 || (today.getMonth() === 0 && today.getDate() <= 6);
  if (asked ? asked[2] !== "0" : season) document.documentElement.classList.add("xmas");
} catch (e) {}
