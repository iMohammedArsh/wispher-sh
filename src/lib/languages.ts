/** Languages offered in Settings and onboarding: Whisper code and English name. */
export const LANGUAGES: [string, string][] = [
  ["en", "English"], ["ml", "Malayalam"], ["hi", "Hindi"], ["ta", "Tamil"], ["te", "Telugu"], ["kn", "Kannada"],
  ["bn", "Bengali"], ["mr", "Marathi"], ["gu", "Gujarati"], ["pa", "Punjabi"], ["ur", "Urdu"], ["ar", "Arabic"],
  ["zh", "Chinese"], ["ms", "Malay"], ["id", "Indonesian"], ["es", "Spanish"], ["fr", "French"], ["de", "German"],
  ["pt", "Portuguese"], ["ru", "Russian"], ["tr", "Turkish"], ["ja", "Japanese"], ["ko", "Korean"],
];

export const languageName = (id: string): string => LANGUAGES.find(([code]) => code === id)?.[1] ?? id;

/** The settings that mean "these are the languages I speak", main language first. */
export function spokenSettings(picked: string[]): { language: string; languages: string[] } {
  // One language needs no detection (it also saves a pass over the audio).
  if (picked.length === 1) return { language: picked[0], languages: [] };
  return { language: "auto", languages: picked };
}
