/** The only web page that calls this API: account deletion on the site. */
export const WEB_ORIGIN = "https://hams.wusla.co";
const MAX_BODY = 8 * 1024;

export class HttpError extends Error {
  status: number;
  constructor(status: number, message: string) {
    super(message);
    this.status = status;
  }
}

/** On every answer: browsers stay on https, and don't guess what a file is. */
export function secured(response: Response): Response {
  const headers = new Headers(response.headers);
  headers.set("strict-transport-security", "max-age=31536000");
  headers.set("x-content-type-options", "nosniff");
  return new Response(response.body, { status: response.status, headers });
}

export const json = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json", "cache-control": "no-store" },
  });

export const fail = (status: number, message: string): Response => json({ error: { message } }, status);

/**
 * Reads a JSON object. Requiring the JSON content type means a browser must preflight a
 * cross-site request, which only our own site passes.
 */
export async function readJson(request: Request): Promise<Record<string, unknown>> {
  if (!(request.headers.get("content-type") ?? "").startsWith("application/json")) {
    throw new HttpError(415, "Send JSON.");
  }
  if (Number(request.headers.get("content-length") ?? 0) > MAX_BODY) throw new HttpError(413, "Request too large.");
  const text = await request.text();
  if (text.length > MAX_BODY) throw new HttpError(413, "Request too large.");
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch {
    throw new HttpError(400, "Invalid request.");
  }
  if (typeof value !== "object" || value === null || Array.isArray(value)) throw new HttpError(400, "Invalid request.");
  return value as Record<string, unknown>;
}

export function bearer(request: Request): string {
  const header = request.headers.get("authorization") ?? "";
  return header.toLowerCase().startsWith("bearer ") ? header.slice(7).trim() : "";
}

export const clientIp = (request: Request): string => request.headers.get("cf-connecting-ip") ?? "unknown";

/** Trims, drops control characters and caps the length. */
export function cleanText(value: unknown, max: number): string {
  if (typeof value !== "string") return "";
  return [...value.replace(/[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/gu, " ").trim()].slice(0, max).join("");
}

export function cleanEmail(value: unknown): string {
  const email = typeof value === "string" ? value.trim().toLowerCase() : "";
  if (email.length > 254 || !/^[^\s@<>(),;:"\\[\]]+@[^\s@<>(),;:"\\[\]]+\.[^\s@<>(),;:"\\[\]]{2,}$/.test(email)) {
    throw new HttpError(400, "Enter a valid email address.");
  }
  return email;
}

export const now = (): number => Math.floor(Date.now() / 1000);
