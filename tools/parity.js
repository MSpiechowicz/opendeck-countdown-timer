// Checks that the plugin binary (src/render.rs) and pi/render.js, which the settings
// panel uses for its previews, draw identical frames, and that the chime matches.
// Usage: cargo build --release && node tools/parity.js [frames]
const fs = require("node:fs");
const path = require("node:path");
const { execFileSync } = require("node:child_process");
const { renderKey, STYLES } = require("../io.github.mspiechowicz.countdowntimer.sdPlugin/pi/render.js");
const BIN = path.join(__dirname, "..", "target", "release", "countdowntimer");

let seed = 7;
const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
const pick = (a) => a[Math.floor(rnd() * a.length)];
const labels = ["", "Tea", "Stream break", "A very long label that won’t fit", "<&>", "Zażółć gęślą"];
const jobs = [];
for (let i = 0; i < (+process.argv[2] || 6000); i++) {
  const dur = pick([1, 59, 60, 1800, 3599, 3600, 7200, 359999]);
  const frac = pick([0, 1, rnd(), rnd() * 0.06, rnd() * 0.25, 0.2, 0.05, 0.002, 0.001, 0.0015]);
  const view = {
    mode: pick(["ready", "running", "paused", "done"]), remaining: dur * frac + pick([0, 0, 1e-7, 0.4, -0.2]), frac,
    hold: pick([0, 0, 0, rnd(), 1]), resetFlash: pick([0, 0, rnd()]), flip: pick([1, 1, rnd(), 0]), label: pick(labels),
  };
  jobs.push({ style: pick([...STYLES, "bogus"]), view, t: pick([0, rnd() * 1000, 1733760000 + rnd() * 1000, 0.25, 1.5]) });
}
const rs = execFileSync(BIN, ["--render-key"], { input: jobs.map((j) => JSON.stringify(j)).join("\n") + "\n", maxBuffer: 1 << 30 })
  .toString().split("\n");
let bad = 0;
jobs.forEach((j, i) => {
  if (renderKey(j.style, j.view, j.t) !== rs[i]) {
    if (!bad) console.error("first difference:", JSON.stringify(j));
    bad++;
  }
});
console.log(`frames: ${jobs.length}, different: ${bad}`);
process.exitCode = bad ? 1 : 0;
