// Runs before the first paint so the entrance animations start from a hidden state without a flash.
// Same-origin (the CSP allows only 'self' scripts). Under reduced motion nothing animates.
try {
  if (!matchMedia("(prefers-reduced-motion: reduce)").matches) document.documentElement.classList.add("anim");
} catch (e) {}
// The New Year fireworks (newyear.css): 31 December to 10 January by the visitor's own calendar, then
// gone by themselves. `?newyear` shows them any day and `?newyear=0` hides them, for looking at it.
try {
  var asked = /[?&]newyear(=([^&]*))?(&|$)/.exec(location.search);
  var today = new Date();
  var season = (today.getMonth() === 11 && today.getDate() === 31) || (today.getMonth() === 0 && today.getDate() <= 10);
  if (asked ? asked[2] !== "0" : season) document.documentElement.classList.add("newyear");
} catch (e) {}
