import type { Env } from "./env.ts";
import { fail } from "./http.ts";

/**
 * The newest signed rules file for the format the app understands. Public, needs no
 * sign-in and records nothing. The apps check the signature themselves, so this Worker
 * only hands out what `scripts/publish-rules.sh` stored.
 */
export async function getRules(env: Env, request: Request): Promise<Response> {
  const schema = Number(new URL(request.url).searchParams.get("schema"));
  if (!Number.isInteger(schema) || schema < 1) return fail(400, "Which schema?");
  const row = await env.DB.prepare("SELECT version, body, signature FROM rules WHERE schema = ?1 ORDER BY version DESC LIMIT 1")
    .bind(schema)
    .first<{ version: number; body: string; signature: string }>();
  if (!row) return fail(404, "No rules published.");

  const etag = `"${schema}-${row.version}"`;
  const headers = { etag, "cache-control": "public, max-age=300" };
  if (request.headers.get("if-none-match")?.replace(/^W\//, "") === etag) return new Response(null, { status: 304, headers });
  return new Response(row.body, {
    headers: { ...headers, "content-type": "application/json; charset=utf-8", "x-hams-signature": row.signature },
  });
}
