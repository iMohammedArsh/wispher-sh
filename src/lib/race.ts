// The typing race in setup: how fast someone types one sentence, against how fast people talk.

/** A common figure for conversational English. */
export const TALKING_WPM = 150;

export const RACE_SENTENCE = "I will be there in ten minutes, please start without me.";

/** Words a minute, counting five characters as a word, as typing tests do. */
export function typingSpeed(chars: number, ms: number): number {
  return ms > 0 ? Math.round(chars / 5 / (ms / 60_000)) : 0;
}

export function verdict(wpm: number): string {
  if (wpm < 25) return "Two fingers and a dream. Respect.";
  if (wpm < 45) return "Solid. The keyboard is still winning, though.";
  if (wpm < 75) return "Quick fingers! Your mouth is still quicker.";
  if (wpm < TALKING_WPM) return "Show-off. Talking still beats you.";
  return "Okay, you might not need me. Your wrists still do.";
}
