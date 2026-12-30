import { describe, expect, it } from "vitest";
import { layers, liveSpeakers, ownerOf, shares, turnsOf, voiceColour } from "./meeting";
import { parseSummary } from "./summary";

const transcript = "Voice 1: can we ship on friday\n\nRavi: not yet\n\nNote: the build is red\n\nVoice 1: then monday";
const speakers = ["Voice 1", "Ravi"];

describe("a meeting", () => {
  it("splits into who said what, and only the meeting's own labels count", () => {
    expect(turnsOf(transcript, speakers).map((t) => t.speaker)).toEqual(["Voice 1", "Ravi", null, "Voice 1"]);
    expect(turnsOf(transcript, speakers)[2].text).toBe("Note: the build is red");
    expect(turnsOf("plain\n\ntext", [])).toEqual([{ speaker: null, text: "plain" }, { speaker: null, text: "text" }]);
  });

  it("says how much each person spoke", () => {
    expect(shares(turnsOf(transcript, speakers), speakers)).toEqual([{ name: "Voice 1", percent: 78 }, { name: "Ravi", percent: 22 }]);
    expect(shares([], speakers).map((s) => s.percent)).toEqual([0, 0]);
  });

  it("finds the voices of a meeting still being recorded", () => {
    expect(liveSpeakers("Voice 10: a\n\nVoice 2: b\n\nVoice 10: c\n\n[lost]")).toEqual(["Voice 2", "Voice 10"]);
  });

  it("puts to-dos and decisions in their own layer, to-dos first", () => {
    const { read, act } = layers(parseSummary("Overview\nWe met.\nDecisions\n- Monday\nAction items\n- Ravi: fix the build\nOpen questions\n- Who tests?"));
    expect(read.map((s) => s.heading)).toEqual(["Overview", "Open questions"]);
    expect(act.map((s) => s.heading)).toEqual(["Action items", "Decisions"]);
    expect(ownerOf(act[0].items[0].text, speakers)).toEqual({ owner: "Ravi", text: "fix the build" });
    expect(ownerOf("Friday: ship", speakers).owner).toBeNull();
  });

  it("gives each voice a colour of its own", () => {
    expect([voiceColour("Voice 1", speakers), voiceColour("Ravi", speakers), voiceColour(null, speakers)]).toEqual([1, 2, 0]);
  });
});
