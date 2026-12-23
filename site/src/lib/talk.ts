// What a snowman says once he is built, or two say to each other, and what Hams would write. Only things
// the page already promises: fillers are dropped, "scratch that" takes back what was just said,
// punctuation is added.

export type Word = { text: string; cut: boolean };
export type Line = { heard: Word[]; written: string; note: string };

/** Words in [square brackets] are the ones Hams takes out. */
const line = (heard: string, written: string, note = ""): Line => ({
  heard: heard
    .split(/(\[[^\]]*\])/)
    .flatMap((part) => part.replace(/[[\]]/g, "").split(" ").filter(Boolean).map((text) => ({ text, cut: part.startsWith("[") }))),
  written,
  note,
});

export const LINES: Line[] = [
  line("[um] merry christmas [uh] everyone", "Merry Christmas, everyone.", "Hams took out the ums."),
  line("[Can I have a hot bath? Scratch that.] Can I have an ice cream?", "Can I have an ice cream?", "“Scratch that” saved my life."),
  line("[um] please [uh] do not eat my nose", "Please do not eat my nose.", "No ums. Still a carrot."),
  line("[uh] is it just me [um] or is it cold", "Is it just me or is it cold?", "You talk. Hams types."),
];

/**
 * Two snowmen standing together. `who` 0 has Hams; 1 has just arrived without it, so what he types stays
 * as messy as he typed it, until he gets it.
 */
export type Turn = { who: 0 | 1; line: Line; typed?: boolean; getsHams?: boolean };

const byHand = (text: string) => line(text, text);

export const CHAT: Turn[] = [
  { who: 0, line: line("[um] merry christmas [uh] friend", "Merry Christmas, friend.") },
  { who: 1, line: byHand("mery chrismas um 2 u 2"), typed: true },
  { who: 0, line: line("[uh] why do you [um] talk like that", "Why do you talk like that?") },
  { who: 1, line: byHand("i typ wit stiks ok??"), typed: true },
  { who: 0, line: line("[um] don't type [uh] just talk", "Don't type. Just talk."), getsHams: true },
  { who: 1, line: line("[Can I eat your nose? Scratch that.] Nice nose.", "Nice nose.", "“Scratch that” saved a friendship.") },
];
