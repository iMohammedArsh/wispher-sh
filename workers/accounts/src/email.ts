import type { Env } from "./env.ts";

const FROM = "Hams <hello@wusla.co>";

export interface Mail {
  to: string;
  subject: string;
  text: string;
}

/** Plain text only, so nothing a user typed can become markup in someone's inbox. */
export async function send(env: Env, mail: Mail): Promise<boolean> {
  if (env.ENV === "dev") {
    console.log(`[dev email] to ${mail.to}\n${mail.subject}\n\n${mail.text}`);
    return true;
  }
  const response = await fetch("https://api.resend.com/emails", {
    method: "POST",
    headers: { authorization: `Bearer ${env.RESEND_API_KEY}`, "content-type": "application/json" },
    body: JSON.stringify({ from: FROM, to: [mail.to], subject: mail.subject, text: mail.text }),
  });
  // The status only: a Resend error body can repeat the address.
  if (!response.ok) console.error(`email send failed with status ${response.status}`);
  return response.ok;
}

export const codeMail = (to: string, code: string): Mail => ({
  to,
  subject: `${code} is your Hams code`,
  text: `Your Hams sign-in code is ${code}\n\nIt works once and expires in 10 minutes.\n\nIf you didn't ask for it, you can ignore this email.`,
});

export const newDeviceMail = (to: string, deviceName: string, platform: string): Mail => ({
  to,
  subject: "New sign-in to Hams",
  text: `Your Hams account was just signed in on "${deviceName}" (${platform}).\n\nIf this wasn't you, open Hams on your own device, go to Account and sign that device out. Then check the security of your email account.`,
});

export const deletedMail = (to: string): Mail => ({
  to,
  subject: "Your Hams account is deleted",
  text: "Your Hams account and the data we held about it have been deleted. Anything stored on your own devices is still there.",
});
