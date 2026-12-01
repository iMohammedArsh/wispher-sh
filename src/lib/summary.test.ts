import { describe, expect, it } from "vitest";
import { noteMarkdown, parseSummary } from "./summary";

const meeting = "Overview\nWe planned the launch.\nDecisions\n- Ship on Friday\nAction items:\n- Sam: write the notes";

describe("a note's summary", () => {
  it("splits into its sections", () => {
    expect(parseSummary(meeting).map((s) => [s.heading, s.items.map((i) => i.text)])).toEqual([
      ["Overview", ["We planned the launch."]],
      ["Decisions", ["Ship on Friday"]],
      ["Action items", ["Sam: write the notes"]],
    ]);
  });

  it("keeps plain bullets without a heading, and takes a translated heading", () => {
    expect(parseSummary("- one\n- two")[0].heading).toBeNull();
    expect(parseSummary("തീരുമാനങ്ങൾ\n- one")[0].heading).toBe("തീരുമാനങ്ങൾ");
  });

  it("copies as Markdown", () => {
    const text = noteMarkdown({ title: "Sync", summary: "- Ship", transcript: "we ship" }, "Today");
    expect(text).toBe("# Sync\n\nToday\n\n## Key points\n\n- Ship\n\n## Transcript\n\nwe ship");
  });
});
