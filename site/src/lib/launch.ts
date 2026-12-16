// The Product Hunt launch day, decided from the clock: what the bar says before it, during it and after.
import { LAUNCH_BANNER_HOURS, PRODUCT_HUNT_FROM } from "./content";

const HOUR = 3_600_000;
/** A Product Hunt day runs from 12:01 AM to midnight, Pacific time. */
export const LAUNCH_DAY_ENDS = PRODUCT_HUNT_FROM + 24 * HOUR - 60_000;

/** "2 h 20 min", "45 min". Rounded up, so it never says 0 while time is left. */
export function duration(ms: number): string {
  const minutes = Math.max(1, Math.ceil(ms / 60_000));
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  if (!h) return `${m} min`;
  return m ? `${h} h ${m} min` : `${h} h`;
}

export type Launch =
  | { phase: "none" }
  /** `left` is only given inside the last day, when a countdown means something. */
  | { phase: "soon"; left?: string }
  | { phase: "live"; left?: string };

export function launchState(now: number): Launch {
  if (now > PRODUCT_HUNT_FROM + LAUNCH_BANNER_HOURS * HOUR) return { phase: "none" };
  if (now < PRODUCT_HUNT_FROM) {
    const wait = PRODUCT_HUNT_FROM - now;
    return wait > 24 * HOUR ? { phase: "soon" } : { phase: "soon", left: duration(wait) };
  }
  return now < LAUNCH_DAY_ENDS ? { phase: "live", left: duration(LAUNCH_DAY_ENDS - now) } : { phase: "live" };
}
