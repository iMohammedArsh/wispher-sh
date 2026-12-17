// Ready-made word lists a user can add to their Dictionary. Kept short: speech
// recognition is only hinted with the first couple of hundred characters of words.

export const powerSectorWords = [
  "kV", "MVA", "MVAR", "SF6", "OLTC", "RMU", "SCADA", "busbar", "switchgear",
  "feeder", "isolator", "earthing", "Buchholz relay", "permit to work", "LOTO",
];

/** The words of a pack that aren't in the dictionary yet, whichever side they're on. */
export function missingWords(pack: string[], entries: { term: string; replacement: string | null }[]): string[] {
  const have = new Set(entries.flatMap((e) => [e.term, e.replacement ?? ""]).map((w) => w.trim().toLowerCase()));
  return pack.filter((word) => !have.has(word.toLowerCase()));
}
