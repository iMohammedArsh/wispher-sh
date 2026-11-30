import test from "node:test";
import assert from "node:assert/strict";
import { boost, pcm16, toBase64 } from "./audio.js";

function wav(samples, rate = 16000) {
  const buffer = new ArrayBuffer(44 + samples.length * 2);
  const v = new DataView(buffer);
  const text = (at, s) => [...s].forEach((c, i) => v.setUint8(at + i, c.charCodeAt(0)));
  text(0, "RIFF"); v.setUint32(4, 36 + samples.length * 2, true); text(8, "WAVE"); text(12, "fmt ");
  v.setUint32(16, 16, true); v.setUint16(20, 1, true); v.setUint16(22, 1, true); v.setUint32(24, rate, true);
  v.setUint32(28, rate * 2, true); v.setUint16(32, 2, true); v.setUint16(34, 16, true); text(36, "data");
  v.setUint32(40, samples.length * 2, true);
  samples.forEach((s, i) => v.setInt16(44 + i * 2, s, true));
  return buffer;
}
const tone = (amp, n = 16000) => Array.from({ length: n }, (_, i) => Math.round(amp * Math.sin(i * 0.3)));
const peak = (buffer) => { const f = pcm16(buffer); const v = new DataView(buffer); let p = 0; for (let i = 0; i < f.length / 2; i++) p = Math.max(p, Math.abs(v.getInt16(f.offset + i * 2, true))); return p; };

test("quiet speech is lifted, within the cap", () => {
  const input = wav(tone(60)); // about -55 dBFS
  const out = boost(input);
  assert.ok(out.gainDb > 20 && out.gainDb <= 30, `${out.gainDb}`);
  assert.ok(peak(out.buffer) > peak(input) * 10);
  assert.ok(peak(out.buffer) <= 0.95 * 32768);
});
test("normal-level speech is left alone", () => {
  const input = wav(tone(8000));
  assert.equal(boost(input).gainDb, 0);
  assert.equal(boost(input).buffer, input);
});
test("silence and non-WAV data pass through untouched", () => {
  const silent = wav(new Array(16000).fill(0));
  assert.equal(boost(silent).buffer, silent);
  const junk = new Uint8Array(100).buffer;
  assert.equal(boost(junk).buffer, junk);
});
test("the encoder keeps every byte", () => {
  const bytes = Uint8Array.from({ length: 100_000 }, (_, i) => (i * 7) % 256);
  assert.deepEqual(Uint8Array.from(atob(toBase64(bytes.buffer)), (c) => c.charCodeAt(0)), bytes);
});
test("a long recording is judged from a sample of it, and a click anywhere still limits the lift", () => {
  const quiet = tone(600, 16000 * 30);
  const expected = boost(wav(tone(600))).gainDb;
  assert.ok(Math.abs(boost(wav(quiet)).gainDb - expected) < 1);
  quiet[123_457] = 16000; // between the sampled frames or not, the peak scan reads everything
  assert.ok(boost(wav(quiet)).gainDb <= 20 * Math.log10((0.95 * 32768) / 16000) + 0.1);
});
