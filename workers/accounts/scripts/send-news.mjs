// Sends one product-news email to the users who asked for it.
//
//   UNSUBSCRIBE_KEY=… RESEND_API_KEY=… npm run send-news -- --subject "…" --file news.txt [--send]
//
// Without --send it only says how many people would get it. UNSUBSCRIBE_KEY must be the
// same value as the Worker's secret, or the links won't work.
//
// --html file.html adds a designed version; it must contain {{unsubscribe}} where the link goes.
// --to you@example.com sends one test copy to that address only (its unsubscribe link is a dummy).
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { parseArgs } from "node:util";
import { unsubscribeToken } from "../src/unsubscribe.ts";

const { values } = parseArgs({ options: { subject: { type: "string" }, file: { type: "string" }, html: { type: "string" }, to: { type: "string" }, send: { type: "boolean" } } });
const fail = (message) => {
  console.error(message);
  process.exit(1);
};
if (!values.subject || !values.file) fail("Give --subject and --file.");
const text = readFileSync(values.file, "utf8").trim();
const html = values.html && readFileSync(values.html, "utf8");
if (html && !html.includes("{{unsubscribe}}")) fail("The HTML needs {{unsubscribe}} where the link goes.");
const { UNSUBSCRIBE_KEY, RESEND_API_KEY } = process.env;

function message(to, link) {
  return {
    from: "Hams <hello@wusla.co>",
    to: [to],
    reply_to: "wuslateam@gmail.com",
    subject: values.subject,
    text: `${text}\n\nUnsubscribe: ${link}`,
    ...(html && { html: html.replaceAll("{{unsubscribe}}", link) }),
    headers: { "List-Unsubscribe": `<${link}>`, "List-Unsubscribe-Post": "List-Unsubscribe=One-Click" },
  };
}

async function post(path, body) {
  return fetch(`https://api.resend.com/${path}`, {
    method: "POST",
    headers: { authorization: `Bearer ${RESEND_API_KEY}`, "content-type": "application/json" },
    body: JSON.stringify(body),
  });
}

if (values.to) {
  if (!RESEND_API_KEY) fail("Set RESEND_API_KEY.");
  const response = await post("emails", message(values.to, "https://api.wusla.co/unsubscribe?t=test"));
  if (!response.ok) fail(`Resend answered ${response.status}.`);
  console.log("Test sent.");
  process.exit(0);
}

const query = "SELECT u.id, u.email FROM users u JOIN email_prefs p ON p.user_id = u.id WHERE p.news = 1";
const output = execFileSync("npx", ["wrangler", "d1", "execute", "hams-accounts", "--remote", "--json", "--command", query], {
  encoding: "utf8",
  stdio: ["ignore", "pipe", "inherit"],
});
const users = JSON.parse(output)[0].results;
console.log(`${users.length} people asked for product news.`);
if (!values.send) {
  console.log("Nothing was sent. Add --send to send it.");
  process.exit(0);
}
if (!UNSUBSCRIBE_KEY || !RESEND_API_KEY) fail("Set UNSUBSCRIBE_KEY and RESEND_API_KEY.");

for (let start = 0; start < users.length; start += 100) {
  const batch = await Promise.all(
    users.slice(start, start + 100).map(async (user) => {
      const link = `https://api.wusla.co/unsubscribe?t=${await unsubscribeToken(UNSUBSCRIBE_KEY, user.id)}`;
      return message(user.email, link);
    }),
  );
  const response = await post("emails/batch", batch);
  if (!response.ok) fail(`Stopped after ${start} emails: Resend answered ${response.status}.`);
  console.log(`Sent ${start + batch.length} of ${users.length}.`);
}
