// A meeting, organised for reading: who said what, how much each spoke, and the
// summary split into "what it was about" and "what has to happen".
import type { Section } from "./summary";

export type Turn = { speaker: string | null; text: string };

/** The transcript's paragraphs, each with the speaker it starts with (see notes.rs). */
export function turnsOf(transcript: string, speakers: string[]): Turn[] {
  return transcript
    .split("\n\n")
    .filter((p) => p.trim())
    .map((paragraph) => {
      const speaker = speakers.find((s) => paragraph.startsWith(`${s}: `)) ?? null;
      return { speaker, text: speaker ? paragraph.slice(speaker.length + 2) : paragraph };
    });
}

/** The speakers in a live transcript, where the labels are still "Voice 1", "Voice 2"… */
export function liveSpeakers(transcript: string): string[] {
  const found = new Set<string>();
  for (const paragraph of transcript.split("\n\n")) {
    const match = /^(Voice \d+): /.exec(paragraph);
    if (match) found.add(match[1]);
  }
  return [...found].sort((a, b) => a.localeCompare(b, undefined, { numeric: true }));
}

/** Each speaker's part of the words said, in whole per cent. */
export function shares(turns: Turn[], speakers: string[]): { name: string; percent: number }[] {
  const words = speakers.map((name) => turns.filter((t) => t.speaker === name).reduce((n, t) => n + t.text.split(/\s+/).filter(Boolean).length, 0));
  const total = words.reduce((a, b) => a + b, 0);
  return speakers.map((name, i) => ({ name, percent: total ? Math.round((words[i] / total) * 100) : 0 }));
}

const TO_DO = ["action items", "decisions"];

/** The summary's sections in two layers: to read, and to act on (to-dos first). */
export function layers(sections: Section[]): { read: Section[]; act: Section[] } {
  const rank = (s: Section) => TO_DO.indexOf((s.heading ?? "").toLowerCase());
  return {
    read: sections.filter((s) => rank(s) < 0),
    act: sections.filter((s) => rank(s) >= 0).sort((a, b) => rank(a) - rank(b)),
  };
}

/** "Ravi: send the build" is Ravi's, when Ravi is one of the people in the meeting. */
export function ownerOf(item: string, speakers: string[]): { owner: string | null; text: string } {
  const owner = speakers.find((s) => item.startsWith(`${s}: `)) ?? null;
  return { owner, text: owner ? item.slice(owner.length + 2) : item };
}

/** Which of six quiet colours a speaker is drawn in: by their place in the list. */
export function voiceColour(name: string | null, speakers: string[]): number {
  const at = name === null ? -1 : speakers.indexOf(name);
  return at < 0 ? 0 : (at % 6) + 1;
}
