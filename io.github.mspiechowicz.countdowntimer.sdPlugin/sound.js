// Synthesised "time is up" chime (no audio files shipped): a rising three-note bell
// arpeggio, played twice, through a small Schroeder reverb so it is not dry.

const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");

const RATE = 48000;

// Bell: a few inharmonic partials with long, soft decay.
function ting(buf, at, { f = 1760, vol = 0.22 } = {}) {
  const start = Math.floor(at * RATE);
  const partials = [[1, 1, 0.9], [2.32, 0.45, 0.5], [4.25, 0.2, 0.25]];
  for (let i = 0; start + i < buf.length; i++) {
    const t = i / RATE;
    let v = 0;
    for (const [mul, amp, dec] of partials) v += Math.sin(2 * Math.PI * f * mul * t) * amp * Math.exp(-t / dec);
    buf[start + i] += v * vol * Math.min(1, t / 0.003);
  }
}

function reverb(dry, wet = 0.28) {
  const combs = [0.0297, 0.0371, 0.0411, 0.0437].map((d) => ({ buf: new Float32Array(Math.floor(d * RATE)), i: 0, lp: 0 }));
  const aps = [0.005, 0.0017].map((d) => ({ buf: new Float32Array(Math.floor(d * RATE)), i: 0 }));
  const out = new Float32Array(dry.length);
  for (let n = 0; n < dry.length; n++) {
    let s = 0;
    for (const c of combs) {
      const y = c.buf[c.i];
      c.lp = y * 0.6 + c.lp * 0.4; // damping
      c.buf[c.i] = dry[n] + c.lp * 0.74;
      c.i = (c.i + 1) % c.buf.length;
      s += y;
    }
    s *= 0.25;
    for (const a of aps) {
      const y = a.buf[a.i];
      a.buf[a.i] = s + y * 0.5;
      a.i = (a.i + 1) % a.buf.length;
      s = y - s * 0.5;
    }
    out[n] = dry[n] + s * wet;
  }
  return out;
}

function toWav(samples, peak = 0.55) {
  let max = 0;
  for (const v of samples) max = Math.max(max, Math.abs(v));
  const gain = max > 0 ? peak / max : 1;
  const fadeLen = Math.floor(RATE * 0.05);
  const data = Buffer.alloc(samples.length * 2);
  for (let i = 0; i < samples.length; i++) {
    const fade = Math.min(1, (samples.length - i) / fadeLen);
    data.writeInt16LE(Math.round(samples[i] * gain * fade * 32767), i * 2);
  }
  const h = Buffer.alloc(44);
  h.write("RIFF", 0); h.writeUInt32LE(36 + data.length, 4); h.write("WAVE", 8);
  h.write("fmt ", 12); h.writeUInt32LE(16, 16); h.writeUInt16LE(1, 20); h.writeUInt16LE(1, 22);
  h.writeUInt32LE(RATE, 24); h.writeUInt32LE(RATE * 2, 28); h.writeUInt16LE(2, 32); h.writeUInt16LE(16, 34);
  h.write("data", 36); h.writeUInt32LE(data.length, 40);
  return Buffer.concat([h, data]);
}

function doneSound() {
  const b = new Float32Array(Math.floor(RATE * 2.6));
  const notes = [1046.5, 1318.5, 1568.0]; // C6 E6 G6
  for (const [rep, at0] of [[0, 0], [1, 0.75]]) {
    notes.forEach((f, i) => ting(b, at0 + i * 0.14, { f, vol: rep ? 0.26 : 0.3 }));
  }
  ting(b, 1.55, { f: 2093.0, vol: 0.22 }); // C7, the final "ding"
  return toWav(reverb(b, 0.3), 0.5);
}

const FILES = { done: path.join(os.tmpdir(), "opendeck-countdowntimer-done.wav") };

function writeSounds() {
  fs.writeFileSync(FILES.done, doneSound());
}

module.exports = { FILES, writeSounds, doneSound };
