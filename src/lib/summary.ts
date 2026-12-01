// A note's summary is plain text with headings and "- " bullets (see
// llm/prompts.rs). Parsed here for the Notes screen and the Markdown copy.

export type Section = { heading: string | null; items: { point: boolean; text: string }[] };

const HEADINGS = ["overview", "key points", "decisions", "action items", "open questions"];
const BULLET = /^[-•*]\s+/;

export function parseSummary(summary: string): Section[] {
  const lines = summary.split("\n").map((l) => l.trim()).filter(Boolean);
  const out: Section[] = [{ heading: null, items: [] }];
  lines.forEach((line, i) => {
    const point = BULLET.test(line);
    const bare = line.replace(/:$/, "");
    // The known headings, or any short line that introduces bullets (a model
    // writing in another language may translate them).
    const heading = !point && (HEADINGS.includes(bare.toLowerCase()) || (bare.length <= 40 && !/[.!?。]$/.test(line) && BULLET.test(lines[i + 1] ?? "")));
    if (heading) out.push({ heading: bare, items: [] });
    else out[out.length - 1].items.push({ point, text: line.replace(BULLET, "") });
  });
  return out.filter((s) => s.items.length);
}

export function noteMarkdown(note: { title: string; summary: string; transcript: string }, meta: string): string {
  const parts = [`# ${note.title || "Untitled note"}`, meta];
  for (const section of parseSummary(note.summary)) {
    parts.push(`## ${section.heading ?? "Key points"}`);
    parts.push(section.items.map((i) => (i.point ? `- ${i.text}` : i.text)).join("\n"));
  }
  parts.push("## Transcript", note.transcript);
  return parts.join("\n\n");
}
