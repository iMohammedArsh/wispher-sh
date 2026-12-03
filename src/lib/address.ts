// Mirrors `protected` in hams-core's stt/remote.rs, which is what actually refuses
// an address. This only says so while the user is typing it in.

function privateHost(host: string): boolean {
  const name = host.replace(/^\[|\]$/g, "").toLowerCase();
  if (name === "localhost" || name.endsWith(".local") || name === "::1" || /^f[cd][0-9a-f]{2}:/.test(name)) return true;
  const v4 = name.match(/^(\d+)\.(\d+)\.\d+\.\d+$/);
  if (!v4) return false;
  const [a, b] = [Number(v4[1]), Number(v4[2])];
  return a === 127 || a === 10 || (a === 192 && b === 168) || (a === 172 && b >= 16 && b < 32) || (a === 169 && b === 254) || (a === 100 && b >= 64 && b < 128);
}

/** Whether Hams would refuse to send anything to this address (empty means the default). */
export function unprotected(address: string): boolean {
  const text = address.trim();
  if (!text) return false;
  try {
    const url = new URL(text);
    return url.protocol !== "https:" && !(url.protocol === "http:" && privateHost(url.hostname));
  } catch {
    return true;
  }
}
