// What the Hams cloud meters say, in plain words. The server counts the words (a 5-hour
// session and a week); this only turns its numbers into sentences. Mirrors the phone's
// `UsageWords` (Kotlin) and the server's own wording.

export type Meter = { used: number; limit: number; resets_at?: number | null };

/** 1240 → "1,240". */
export const count = (n: number): string => Math.round(n).toLocaleString("en-US");

/** Whole percent used, 0 to 100 (a window with no words allowed reads as full). */
export function percent(m: Meter): number {
  if (m.limit <= 0) return 100;
  return Math.min(100, Math.max(0, Math.floor((m.used * 100) / m.limit)));
}

export const left = (m: Meter): number => Math.max(0, m.limit - m.used);
export const isFull = (m: Meter): boolean => m.used >= m.limit;
/** Under a tenth left. */
export const isLow = (m: Meter): boolean => !isFull(m) && m.limit > 0 && left(m) * 10 < m.limit;
/** Past 80%: the bar warns. */
export const isHot = (m: Meter): boolean => isFull(m) || percent(m) >= 80;
export const started = (m: Meter): boolean => m.resets_at != null;

/** "less than a minute", "45 min", "2 h 10 min", "5 days". */
export function wait(seconds: number): string {
  if (!(seconds >= 60)) return "less than a minute";
  const minutes = Math.ceil(seconds / 60);
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  if (hours < 48) return rest > 0 ? `${hours} h ${rest} min` : `${hours} h`;
  return `${Math.floor(hours / 24)} days`;
}

/** "1,240 of 3,000 words". */
export const amount = (m: Meter): string => `${count(m.used)} of ${count(m.limit)} words`;

/** When it ends, or that it hasn't started. */
export function resets(m: Meter, now: number): string {
  if (m.resets_at == null) return "Starts when you next use Hams cloud";
  const gap = m.resets_at - now;
  if (isFull(m)) return `Full · more in ${wait(gap)}`;
  return gap <= 0 ? "Resetting" : `Resets in ${wait(gap)}`;
}
