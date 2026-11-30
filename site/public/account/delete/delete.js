// Account deletion without the app, which Google Play requires: prove the email
// with a code, then delete. The session made here dies with the account.
(() => {
  // Fixed on purpose: a link must never be able to point this form somewhere else.
  const API = "https://api.wusla.co";
  const $ = (id) => document.getElementById(id);
  let email = "";

  async function call(method, path, body, token) {
    const headers = {};
    if (body) headers["content-type"] = "application/json";
    if (token) headers.authorization = `Bearer ${token}`;
    let response;
    try {
      response = await fetch(API + path, { method, headers, body: body && JSON.stringify(body) });
    } catch {
      throw new Error("Couldn’t reach the account server. Check your connection and try again.");
    }
    const data = await response.json().catch(() => ({}));
    if (!response.ok) throw new Error(data.error?.message || "Something went wrong. Try again.");
    return data;
  }

  function show(id) {
    for (const step of ["email-step", "code-step", "done"]) $(step).hidden = step !== id;
    $("error").textContent = "";
  }

  function onSubmit(form, action) {
    $(form).addEventListener("submit", async (event) => {
      event.preventDefault();
      const button = $(form).querySelector("button[type=submit]");
      button.disabled = true;
      $("error").textContent = "";
      try {
        await action();
      } catch (error) {
        $("error").textContent = error.message;
      }
      button.disabled = false;
    });
  }

  onSubmit("email-step", async () => {
    email = $("email").value.trim();
    await call("POST", "/v1/auth/email/start", { email });
    $("sent-to").textContent = email;
    $("code").value = "";
    show("code-step");
    $("code").focus();
  });

  onSubmit("code-step", async () => {
    const device = { id: crypto.randomUUID(), platform: "web", name: "Account deletion page", app_version: "web" };
    const { session_token } = await call("POST", "/v1/auth/email/verify", { email, code: $("code").value.trim(), device });
    await call("DELETE", "/v1/me", undefined, session_token);
    show("done");
  });

  $("back").addEventListener("click", () => show("email-step"));
  show("email-step");
})();
