// Renders the README previews (needs rsvg-convert + ImageMagick):
//   docs/preview.gif - the four looks side by side counting down (time-lapse),
//                      then a pause, a hold-to-reset and the "done" state
//   docs/states.png  - every look in every state
// Usage: node tools/preview.js [outdir]
const fs = require("node:fs");
const path = require("node:path");
const { execFileSync } = require("node:child_process");
const { STYLES, renderKey, staticView } = require("../io.github.mspiechowicz.countdowntimer.sdPlugin/pi/render.js");
const out = process.argv[2] || "docs";
const tmp = fs.mkdtempSync(path.join(require("node:os").tmpdir(), "timer-preview-"));
fs.mkdirSync(out, { recursive: true });
let n = 0;
const png = (svg) => {
  const f = path.join(tmp, `k${n++}`);
  fs.writeFileSync(f + ".svg", svg);
  execFileSync("rsvg-convert", ["-w", "144", "-h", "144", f + ".svg", "-o", f + ".png"]);
  return f + ".png";
};
const row = (views, t) => {
  const keys = STYLES.map((s) => png(renderKey(s, views(s), t)));
  const f = path.join(tmp, `r${n++}.png`);
  execFileSync("magick", [...keys, "-background", "#0b0c0f", "-splice", "8x0", "+append", "-chop", "8x0", "+repage", "-bordercolor", "#0b0c0f", "-border", "8", f]);
  return f;
};
const D = 1800, L = "Stream", fps = 10, frames = [];
const v = (mode, rem, extra = {}) => () => ({ ...staticView(mode, rem, D, L), ...extra });
frames.push(...Array.from({ length: 10 }, (_, i) => row(v("ready", D), i / fps)));
for (let i = 0; i < 70; i++) frames.push(row(v("running", D * (1 - i / 69) * 0.985 + 4), (10 + i) / fps));
for (let i = 0; i < 12; i++) frames.push(row(v("paused", 25), (80 + i) / fps));
for (let i = 0; i < 9; i++) frames.push(row(v("paused", 25, { hold: i / 8 }), (92 + i) / fps));
for (let i = 0; i < 8; i++) frames.push(row(v("ready", D, { resetFlash: 1 - i / 7, flip: i / 7 }), (101 + i) / fps));
for (let i = 0; i < 25; i++) frames.push(row(v("done", 0), (109 + i) / fps));
execFileSync("magick", ["-delay", String(100 / fps), "-loop", "0", ...frames, "-layers", "Optimize", path.join(out, "preview.gif")]);
const states = [["ready", D], ["running", D * 0.62], ["paused", D * 0.4], ["running", D * 0.04], ["done", 0]];
const rows = STYLES.map((s) => {
  const keys = states.map(([m, r]) => png(renderKey(s, staticView(m, r, D, L), 0.4)));
  const f = path.join(tmp, `s${n++}.png`);
  execFileSync("magick", [...keys, "-background", "#0b0c0f", "-splice", "8x0", "+append", "-chop", "8x0", "+repage", f]);
  return f;
});
execFileSync("magick", [...rows, "-background", "#0b0c0f", "-splice", "0x8", "-append", "-chop", "0x8", "+repage", "-bordercolor", "#0b0c0f", "-border", "8", path.join(out, "states.png")]);
fs.rmSync(tmp, { recursive: true, force: true });
console.log("wrote", path.join(out, "preview.gif"), path.join(out, "states.png"));
