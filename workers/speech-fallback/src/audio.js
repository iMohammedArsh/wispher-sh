// CPU time is what the free plan limits. The built-in base64 encoder takes 0.1 ms for 30 s
// of audio; encoding in JavaScript took 14 ms.
import { Buffer } from "node:buffer";

// Gives a quiet 16-bit mono WAV a lift before Whisper hears it. This is the small part of
// Hams' quiet-speech clean-up that fits in a Worker: no noise gate, no voice-band trim.
const TARGET = 0.08; // about -22 dBFS: where normal speech sits
const MAX_GAIN = 31.6; // +30 dB
const PEAK = 0.95;
// The level is judged from this many 20 ms frames, spread over the recording. Reading every
// sample cost most of the Worker's CPU time, even for recordings that needed no lift.
const LEVEL_FRAMES = 100;

/** The 44-byte header of `length` bytes of 16-bit mono audio. */
export function wavHeader(length, rate) {
  const header = new Uint8Array(44);
  const view = new DataView(header.buffer);
  const text = (at, s) => [...s].forEach((c, i) => view.setUint8(at + i, c.charCodeAt(0)));
  text(0, "RIFF");
  view.setUint32(4, 36 + length, true);
  text(8, "WAVE");
  text(12, "fmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true); // PCM
  view.setUint16(22, 1, true); // mono
  view.setUint32(24, rate, true);
  view.setUint32(28, rate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  text(36, "data");
  view.setUint32(40, length, true);
  return header;
}

/**
 * Finds the PCM data of a 16-bit WAV, or null when it is anything else. `length` is what
 * `buffer` holds of it; `size` is what the file says there is.
 */
export function pcm16(buffer) {
  const view = new DataView(buffer);
  if (buffer.byteLength < 44 || view.getUint32(0, false) !== 0x52494646 || view.getUint32(8, false) !== 0x57415645) return null;
  let at = 12;
  let ok = false;
  let rate = 16000;
  while (at + 8 <= buffer.byteLength) {
    const id = view.getUint32(at, false);
    const size = view.getUint32(at + 4, true);
    if (id === 0x666d7420) { // "fmt "
      ok = view.getUint16(at + 8, true) === 1 && view.getUint16(at + 10, true) === 1 && view.getUint16(at + 22, true) === 16;
      rate = view.getUint32(at + 12, true);
    } else if (id === 0x64617461) { // "data"
      if (!ok) return null;
      const length = Math.min(size, buffer.byteLength - at - 8) & ~1;
      return { offset: at + 8, length, size, rate };
    }
    at += 8 + size + (size & 1);
  }
  return null;
}

/** Level of the louder frames (the 90th percentile of 20 ms RMS), 0..1. */
function speechLevel(view, offset, count, rate) {
  const frame = Math.max(1, Math.round(rate * 0.02));
  const levels = [];
  const stride = frame * Math.max(1, Math.floor(count / frame / LEVEL_FRAMES));
  for (let start = 0; start + frame <= count; start += stride) {
    let sum = 0;
    for (let i = start; i < start + frame; i++) {
      const s = view.getInt16(offset + i * 2, true) / 32768;
      sum += s * s;
    }
    levels.push(Math.sqrt(sum / frame));
  }
  if (!levels.length) return 0;
  levels.sort((a, b) => a - b);
  return levels[Math.min(levels.length - 1, Math.floor(levels.length * 0.9))];
}

/** Returns the audio, louder when it was quiet. Anything unexpected comes back unchanged. */
export function boost(buffer) {
  const found = pcm16(buffer);
  if (!found) return { buffer, gainDb: 0 };
  const view = new DataView(buffer);
  const count = found.length / 2;
  const level = speechLevel(view, found.offset, count, found.rate || 16000);
  if (level === 0) return { buffer, gainDb: 0 };
  const wanted = Math.min(TARGET / level, MAX_GAIN);
  if (wanted <= 1.2) return { buffer, gainDb: 0 };
  // Only now read every sample: the loudest one limits the lift.
  let peak = 0;
  for (let i = 0; i < count; i++) peak = Math.max(peak, Math.abs(view.getInt16(found.offset + i * 2, true)) / 32768);
  const gain = Math.min(wanted, PEAK / peak);
  if (gain <= 1.2) return { buffer, gainDb: 0 };
  const out = buffer.slice(0);
  const target = new DataView(out);
  for (let i = 0; i < count; i++) {
    const v = Math.round(view.getInt16(found.offset + i * 2, true) * gain);
    target.setInt16(found.offset + i * 2, Math.max(-32768, Math.min(32767, v)), true);
  }
  return { buffer: out, gainDb: Math.round(20 * Math.log10(gain) * 10) / 10 };
}

export function toBase64(buffer) {
  return Buffer.from(buffer).toString("base64");
}
