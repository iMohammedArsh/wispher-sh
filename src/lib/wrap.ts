// The words the weekly wrap uses. Counting happens in Rust (hams-core/src/insights.rs).
import { languageName } from "./languages";

/** "English", or "English or Malay" when their letters can't tell them apart. */
export const languageLabel = (codes: string[]): string => codes.map(languageName).join(" or ");

export function timesLabel(count: number): string {
  if (count === 0) return "Not used";
  if (count === 1) return "Once";
  return `${count.toLocaleString()} times`;
}

/** Every style used, with My style first and listed even when it wasn't used. */
export function styleRows(styles: { name: string; count: number }[]): { name: string; count: number }[] {
  const mine = styles.find((s) => s.name === "mine") ?? { name: "mine", count: 0 };
  return [mine, ...styles.filter((s) => s.name !== "mine")];
}

/** "19–25 Dec", from two local dates written YYYY-MM-DD. */
export function weekRange(from: string, to: string, locale?: string): string {
  const day = (iso: string) => {
    const [y, m, d] = iso.split("-").map(Number);
    return new Date(y, m - 1, d);
  };
  return new Intl.DateTimeFormat(locale, { day: "numeric", month: "short" }).formatRange(day(from), day(to));
}
