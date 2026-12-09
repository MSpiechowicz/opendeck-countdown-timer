// CountdownTimer key renderer: pure functions from a timer view to a 144x144 SVG frame.
// Four styles, picked per key in the settings panel:
//   ring      - glowing arc around a minute-tick dial
//   hourglass - sand falls from the top bulb into a pile below
//   liquid    - the whole tile drains, violet -> amber -> red
//   border    - the tile's own border is the progress bar
// Only SVG features resvg/rsvg render: clipPath, gradients, paint-order, dasharray.
//
// A view is { mode: ready|running|paused|done, remaining (s), duration (s), frac (0..1),
//             hold (0..1 hold-to-reset progress), resetFlash (0..1), flip (0..1), label }.
// Used by the settings panel for its live previews (and by tools/ in Node). The plugin
// itself draws the keys with src/render.rs, the same renderer in Rust: keep the two in
// step, tools/parity.js checks they give identical SVGs.

const easeInOut = (k) => (k < 0.5 ? 2 * k * k : 1 - Math.pow(-2 * k + 2, 2) / 2);
// ---------------- SVG helpers ----------------
const BG = "#0d1117", TRACK = "#23262e", TEXT = "#e8eaed", MUTED = "#9aa0a6";
const CYAN = "#4cc2ff", AMBER = "#ffb020", RED = "#ff5252", GREEN = "#3ddc84", VIOLET = "#a78bfa";
const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
const f1 = (n) => Math.round(n * 10) / 10;
const esc = (s) => String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
function mix(hex, k, bg = BG) {
  const p = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
  const a = p(hex), b = p(bg);
  return "#" + a.map((v, i) => Math.round(v * k + b[i] * (1 - k)).toString(16).padStart(2, "0")).join("");
}
// Colour by time left: calm → amber in the last 20 % → red in the last 5 %.
const urgency = (v) => (v.mode === "done" ? RED : v.frac > 0.2 ? null : v.frac > 0.05 ? AMBER : RED);
function fmt(sec) {
  sec = Math.max(0, Math.ceil(sec - 1e-6));
  const h = Math.floor(sec / 3600), m = Math.floor((sec % 3600) / 60), s = sec % 60;
  return h ? `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}` : `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}
const svgOpen = (defs = "") => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 144 144"><defs>${defs}</defs><rect width="144" height="144" rx="10" fill="${BG}"/>`;
const TILE = `x="9" y="9" width="126" height="126" rx="14"`;
function digits(text, x, y, size, color = TEXT, extra = "") {
  return `<text x="${x}" y="${y}" text-anchor="middle" font-family="sans-serif" font-weight="800" font-size="${size}" fill="${color}" ${extra}>${esc(text)}</text>`;
}
// Bold digits are ~0.58 em wide, colons ~0.3 em.
const textEm = (txt) => [...txt].reduce((w, ch) => w + (ch === ":" ? 0.3 : 0.58), 0);
const digitSize = (txt, max, width) => Math.min(max, Math.floor(width / textEm(txt)));
function arc(cx, cy, r, a0, a1) {
  if (a1 - a0 >= Math.PI * 2 - 1e-3) return `M${cx},${cy - r} A${r},${r} 0 1 1 ${cx - 0.01},${cy - r}`;
  const p = (a) => [cx + r * Math.sin(a), cy - r * Math.cos(a)];
  const [xa, ya] = p(a0), [xb, yb] = p(a1);
  return `M${f1(xa)},${f1(ya)} A${r},${r} 0 ${a1 - a0 > Math.PI ? 1 : 0} 1 ${f1(xb)},${f1(yb)}`;
}
// Hold-to-reset overlay shared by every design: dim + sweeping ring + ↺.
function holdOverlay(v) {
  let o = "";
  if (v.hold > 0) {
    o += `<rect ${TILE} fill="${BG}" fill-opacity="${f1(0.96 * Math.min(1, v.hold * 3))}"/>` +
      `<circle cx="72" cy="72" r="30" fill="none" stroke="#ffffff" stroke-opacity="0.15" stroke-width="6"/>` +
      `<path d="${arc(72, 72, 30, 0, Math.max(0.01, v.hold) * Math.PI * 2)}" fill="none" stroke="#ffffff" stroke-width="6" stroke-linecap="round"/>` +
      `<text x="72" y="81" text-anchor="middle" font-family="sans-serif" font-weight="800" font-size="26" fill="#ffffff">↺</text>` +
      `<text x="72" y="124" text-anchor="middle" font-family="sans-serif" font-weight="700" font-size="12" fill="#ffffff" fill-opacity="0.85">hold to reset</text>`;
  }
  if (v.resetFlash > 0) o += `<rect ${TILE} fill="#ffffff" fill-opacity="${f1(v.resetFlash * 0.35)}"/>`;
  return o;
}
function doneOverlay(v, t) {
  if (v.mode !== "done") return "";
  const p = (Math.sin(t * Math.PI * 2 * 1.6) + 1) / 2;
  return `<rect ${TILE} fill="${RED}" fill-opacity="${f1(0.08 + p * 0.2)}" stroke="${RED}" stroke-opacity="${f1(0.5 + p * 0.5)}" stroke-width="4"/>`;
}
// Label shrinks to fit maxW (down to 9 px), then gets an ellipsis if still too long.
function fitLabel(text, maxW, maxSize) {
  let txt = text, size = Math.min(maxSize, Math.floor(maxW / (txt.length * 0.6)));
  while (size < 9 && txt.length > 1) { txt = txt.slice(0, -1); size = Math.min(maxSize, Math.floor(maxW / ((txt.length + 1) * 0.6))); }
  return { txt: txt === text ? txt : txt.trimEnd() + "…", size: Math.max(9, size) };
}
function labelText(v, y, color, maxW = 108, maxSize = 13) {
  if (!v.label) return "";
  const { txt, size } = fitLabel(v.label, maxW, maxSize);
  return `<text x="72" y="${y}" text-anchor="middle" font-family="sans-serif" font-weight="700" font-size="${size}" letter-spacing="0.3" fill="${color}">${esc(txt)}</text>`;
}
// State badge in the top-right corner (same place in every design).
function stateBadge(v, t, c) {
  if (v.mode !== "ready" && v.mode !== "paused") return "";
  const x = 120, y = 24;
  const op = v.mode === "paused" ? 0.6 + 0.4 * ((Math.sin(t * 5) + 1) / 2) : 1;
  const icon = v.mode === "paused"
    ? `<rect x="${x - 3.5}" y="${y - 4}" width="2.6" height="8" rx="1" fill="${BG}"/><rect x="${x + 0.9}" y="${y - 4}" width="2.6" height="8" rx="1" fill="${BG}"/>`
    : `<path d="M${x - 2.2},${y - 4} L${x + 4},${y} L${x - 2.2},${y + 4} Z" fill="${BG}" stroke="${BG}" stroke-width="1.2" stroke-linejoin="round"/>`;
  return `<g opacity="${f1(op)}"><circle cx="${x}" cy="${y}" r="7.5" fill="${c}"/>${icon}</g>`;
}

// ---------------- A · Glow ring ----------------
function renderA(v, t) {
  const c = urgency(v) || CYAN;
  const cx = 72, cy = v.label ? 64 : 72, r = v.label ? 43 : 49, a1 = v.frac * Math.PI * 2;
  const P = (rr, a) => [cx + rr * Math.sin(a), cy - rr * Math.cos(a)];
  const head = P(r, a1);
  const txt = v.mode === "done" ? "00:00" : fmt(v.remaining);
  const ds = digitSize(txt, 26, (r - 16) * 2);
  const blink = v.mode === "paused" ? 0.45 + 0.55 * ((Math.sin(t * 5) + 1) / 2) : v.mode === "done" ? ((t * 2) % 1 < 0.6 ? 1 : 0.25) : 1;
  let ticks = "";
  for (let i = 0; i < 60; i++) {
    const a = (i / 60) * Math.PI * 2, [x1, y1] = P(r - 11, a), [x2, y2] = P(r - (i % 5 ? 13 : 15), a);
    ticks += `<line x1="${f1(x1)}" y1="${f1(y1)}" x2="${f1(x2)}" y2="${f1(y2)}" stroke="${MUTED}" stroke-opacity="${i % 5 ? 0.25 : 0.5}" stroke-width="1.2"/>`;
  }
  const running = v.mode === "running";
  const ph = (t * 1.4) % 1;
  return svgOpen() +
    `<rect ${TILE} fill="${c}" fill-opacity="0.05" stroke="${mix(c, 0.35)}" stroke-width="2"/>` +
    `<circle cx="${cx}" cy="${cy}" r="${r}" fill="none" stroke="${TRACK}" stroke-width="8"/>` + ticks +
    (v.frac > 0.002 ? `<path d="${arc(cx, cy, r, 0, a1)}" fill="none" stroke="${c}" stroke-opacity="0.22" stroke-width="15" stroke-linecap="round"/>` +
      `<path d="${arc(cx, cy, r, 0, a1)}" fill="none" stroke="${c}" stroke-width="8" stroke-linecap="round"/>` : "") +
    (running && v.frac > 0.002 ? `<circle cx="${f1(head[0])}" cy="${f1(head[1])}" r="${f1(4 + ph * 5)}" fill="${c}" fill-opacity="${f1(0.5 * (1 - ph))}"/><circle cx="${f1(head[0])}" cy="${f1(head[1])}" r="3.2" fill="#fff"/>` : "") +
    // Cap height of the bold digits is ~0.72 em: put the baseline so the glyphs sit on the ring centre.
    digits(txt, cx, f1(cy + ds * 0.36), ds, TEXT, `fill-opacity="${f1(blink)}"`) +
    (v.mode === "done" ? digits("DONE", cx, f1(cy + ds * 0.36 + 15), 10, RED) : "") +
    labelText(v, 126, MUTED, 104, 13) +
    stateBadge(v, t, c) +
    doneOverlay(v, t) + holdOverlay(v) + `</svg>`;
}

// ---------------- B · Hourglass ----------------
// Curved glass bulbs between wooden caps; golden sand clipped to the glass. The top
// surface funnels down as it drains, a mound grows below, fed by a falling stream.
const HG = { top: 19, neck: 50, bot: 81 };
const BULB = "M51,19 L93,19 C95,36 76,43 74.5,50 C76,57 95,64 93,81 L51,81 C49,64 68,57 69.5,50 C68,43 49,36 51,19 Z";
function renderB(v, t) {
  const c = urgency(v) || AMBER;
  const done = v.mode === "done";
  const running = v.mode === "running" && v.frac > 0.001;
  const { neck, bot } = HG;
  // The top bulb narrows towards the neck, so little sand still has visible height:
  // map volume to height with a square root and keep a small cone until the very end.
  const hTop = v.frac > 0.001 ? Math.max(3, 30 * Math.sqrt(v.frac)) : 0;
  const sTop = neck - hTop;
  // Bottom mound: grows from the base, peak always stays below the neck.
  const g = 1 - v.frac;
  const edgeY = bot - 19 * Math.pow(g, 0.9);
  const peakY = Math.max(neck + 7, edgeY - 2 - 6 * Math.min(1, g * 2));
  const rot = v.flip < 1 ? 180 * (1 - easeInOut(v.flip)) : 0;
  const shake = done && (t % 1.5) < 0.5 ? Math.sin(t * 34) * 4 : 0;
  const sandA = done ? "#ff8a8a" : "#ffd98a", sandB = done ? "#d93b3b" : "#e0962a";
  const defs =
    `<clipPath id="bulb"><path d="${BULB}"/></clipPath>` +
    `<linearGradient id="sand" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${sandA}"/><stop offset="1" stop-color="${sandB}"/></linearGradient>` +
    `<linearGradient id="wood" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#c9925a"/><stop offset="1" stop-color="#7a4b22"/></linearGradient>` +
    `<radialGradient id="glow" cx="0.5" cy="0.5" r="0.5"><stop offset="0" stop-color="${c}" stop-opacity="0.35"/><stop offset="1" stop-color="${c}" stop-opacity="0"/></radialGradient>`;
  let sand = "";
  if (hTop > 0) {
    // Gentle funnel dip in the surface while sand flows out (never deeper than the sand).
    const dip = running ? Math.min(hTop * 0.5, 5) : Math.min(hTop * 0.3, 2);
    sand += `<path d="M40,${neck + 1} L40,${f1(sTop)} Q72,${f1(sTop + dip * 2)} 104,${f1(sTop)} L104,${neck + 1} Z" fill="url(#sand)"/>`;
  }
  if (g > 0.002) {
    sand += `<path d="M40,${bot + 1} L40,${f1(edgeY)} Q72,${f1(2 * peakY - edgeY)} 104,${f1(edgeY)} L104,${bot + 1} Z" fill="url(#sand)"/>`;
  }
  let stream = "";
  if (running) {
    // One clean, slightly tapered solid stream from the neck to the top of the mound.
    const y1 = g > 0.002 ? peakY + 1 : bot - 1;
    stream = `<path d="M70.9,${neck - 1} L73.1,${neck - 1} L72.7,${f1(y1)} L71.3,${f1(y1)} Z" fill="${sandA}"/>` +
      `<ellipse cx="72" cy="${f1(y1)}" rx="2.4" ry="1" fill="${sandA}" fill-opacity="0.8"/>`;
  }
  const glass =
    `<path d="${BULB}" fill="#ffffff" fill-opacity="0.05"/>` +
    `<g clip-path="url(#bulb)">${sand}${stream}</g>` +
    `<path d="${BULB}" fill="none" stroke="#d8ecff" stroke-opacity="0.55" stroke-width="1.6" stroke-linejoin="round"/>` +
    `<path d="M55,23 C54,33 60,40 66,45" fill="none" stroke="#ffffff" stroke-opacity="0.35" stroke-width="2" stroke-linecap="round"/>` +
    `<path d="M55,77 C54,70 58,63 63,58" fill="none" stroke="#ffffff" stroke-opacity="0.22" stroke-width="2" stroke-linecap="round"/>`;
  const frame =
    `<rect x="46" y="${HG.top - 6}" width="52" height="7" rx="3" fill="url(#wood)"/>` +
    `<rect x="46" y="${bot - 1}" width="52" height="7" rx="3" fill="url(#wood)"/>` +
    `<rect x="47.5" y="${HG.top}" width="3" height="${bot - HG.top}" rx="1.5" fill="#9a6a3a"/>` +
    `<rect x="93.5" y="${HG.top}" width="3" height="${bot - HG.top}" rx="1.5" fill="#9a6a3a"/>`;
  const txt = done ? "DONE" : fmt(v.remaining);
  const blink = v.mode === "paused" ? 0.45 + 0.55 * ((Math.sin(t * 5) + 1) / 2) : done ? ((t * 2) % 1 < 0.6 ? 1 : 0.35) : 1;
  const digitsY = v.label ? 126 : 121;
  return svgOpen(defs) +
    `<rect ${TILE} fill="${c}" fill-opacity="0.05" stroke="${mix(c, 0.4)}" stroke-width="2"/>` +
    (running || done ? `<ellipse cx="72" cy="50" rx="44" ry="42" fill="url(#glow)"/>` : "") +
    `<g transform="rotate(${f1(rot + shake)} 72 ${neck})">${glass}${frame}</g>` +
    stateBadge(v, t, c) +
    labelText(v, 103, MUTED, 100, 11) +
    digits(txt, 72, digitsY, digitSize(txt, v.label ? 22 : 26, 100), done ? RED : TEXT, `fill-opacity="${f1(done ? 1 : blink)}"`) +
    doneOverlay(v, t) + holdOverlay(v) + `</svg>`;
}

// ---------------- C · Draining liquid ----------------
function wave(y0, amp, wl, ph) {
  let d = "";
  for (let x = 6; x <= 138; x += 4) d += (d ? " L" : "M") + x + "," + f1(y0 + amp * Math.sin((x / wl) * Math.PI * 2 + ph));
  return d + " L138,140 L6,140 Z";
}
function renderC(v, t) {
  // colour drains from violet → amber → red as time runs out
  const c = v.mode === "done" ? RED : v.frac > 0.2 ? VIOLET : v.frac > 0.05 ? AMBER : RED;
  const y = 134 - v.frac * 112;
  const tt = v.mode === "paused" ? 0 : t; // waves freeze while paused
  const amp = v.mode === "running" ? 2.6 : 1.4;
  const txt = v.mode === "done" ? "00:00" : fmt(v.remaining);
  const blink = v.mode === "paused" ? 0.45 + 0.55 * ((Math.sin(t * 5) + 1) / 2) : v.mode === "done" ? ((t * 2) % 1 < 0.6 ? 1 : 0.3) : 1;
  const defs = `<clipPath id="cl"><rect ${TILE}/></clipPath><linearGradient id="lg" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${c}" stop-opacity="0.95"/><stop offset="1" stop-color="${c}" stop-opacity="0.35"/></linearGradient>`;
  return svgOpen(defs) +
    `<rect ${TILE} fill="${c}" fill-opacity="0.06"/>` +
    `<g clip-path="url(#cl)"><path d="${wave(y - 2, amp * 0.8, 52, -tt * 2.4 + 2)}" fill="${c}" fill-opacity="0.35"/><path d="${wave(y, amp, 40, tt * 3)}" fill="url(#lg)"/></g>` +
    `<rect ${TILE} fill="none" stroke="${mix(c, 0.9)}" stroke-width="3"/>` +
    labelText(v, 44, TEXT, 96, 13) +
    digits(txt, 72, 82, digitSize(txt, 34, 112), TEXT, `fill-opacity="${f1(blink)}" stroke="${BG}" stroke-width="5" stroke-opacity="0.55" paint-order="stroke"`) +
    (v.mode === "done" ? digits("DONE", 72, 110, 13, RED) : "") +
    stateBadge(v, t, "#ffffff") +
    doneOverlay(v, t) + holdOverlay(v) + `</svg>`;
}

// ---------------- D · Border runner ----------------
// The tile's own border is the progress bar: it shrinks clockwise from the top centre,
// with a bright spark running at its head.
const RR = { x: 9, y: 9, w: 126, h: 126, r: 14 };
const PERIM = 2 * (RR.w + RR.h - 4 * RR.r) + 2 * Math.PI * RR.r;
function rrPath() {
  const { x, y, w, h, r } = RR;
  return `M${x + w / 2},${y} L${x + w - r},${y} A${r},${r} 0 0 1 ${x + w},${y + r} L${x + w},${y + h - r} A${r},${r} 0 0 1 ${x + w - r},${y + h} L${x + r},${y + h} A${r},${r} 0 0 1 ${x},${y + h - r} L${x},${y + r} A${r},${r} 0 0 1 ${x + r},${y} Z`;
}
function rrPoint(len) {
  const { x, y, w, h, r } = RR;
  const segs = [
    ["L", w / 2 - r, (d) => [x + w / 2 + d, y]],
    ["A", (Math.PI * r) / 2, (d) => { const a = d / r; return [x + w - r + r * Math.sin(a), y + r - r * Math.cos(a)]; }],
    ["L", h - 2 * r, (d) => [x + w, y + r + d]],
    ["A", (Math.PI * r) / 2, (d) => { const a = d / r; return [x + w - r + r * Math.cos(a), y + h - r + r * Math.sin(a)]; }],
    ["L", w - 2 * r, (d) => [x + w - r - d, y + h]],
    ["A", (Math.PI * r) / 2, (d) => { const a = d / r; return [x + r - r * Math.sin(a), y + h - r + r * Math.cos(a)]; }],
    ["L", h - 2 * r, (d) => [x, y + h - r - d]],
    ["A", (Math.PI * r) / 2, (d) => { const a = d / r; return [x + r - r * Math.cos(a), y + r - r * Math.sin(a)]; }],
    ["L", w / 2 - r, (d) => [x + r + d, y]],
  ];
  let rest = ((len % PERIM) + PERIM) % PERIM;
  for (const [, l, f] of segs) { if (rest <= l) return f(rest); rest -= l; }
  return [x + w / 2, y];
}
function renderD(v, t) {
  const c = urgency(v) || GREEN;
  const len = PERIM * v.frac;
  const head = rrPoint(len);
  const txt = v.mode === "done" ? "00:00" : fmt(v.remaining);
  const blink = v.mode === "paused" ? 0.45 + 0.55 * ((Math.sin(t * 5) + 1) / 2) : v.mode === "done" ? ((t * 2) % 1 < 0.6 ? 1 : 0.3) : 1;
  const running = v.mode === "running";
  // seconds ticker: 12 dots, the active one sweeps once per real second of countdown
  const sec = Math.ceil(v.remaining) % 60;
  let dots = "";
  for (let i = 0; i < 12; i++) {
    const on = Math.floor(sec / 5) >= i;
    dots += `<circle cx="${f1(39 + i * 6)}" cy="104" r="1.8" fill="${on ? c : TRACK}" fill-opacity="${on ? 0.9 : 1}"/>`;
  }
  const ph = (t * 1.6) % 1;
  return svgOpen() +
    `<path d="${rrPath()}" fill="${c}" fill-opacity="0.05" stroke="${TRACK}" stroke-width="5"/>` +
    (v.frac > 0.001 ? `<path d="${rrPath()}" fill="none" stroke="${c}" stroke-opacity="0.25" stroke-width="11" stroke-dasharray="${f1(len)} ${f1(PERIM)}" stroke-linecap="round"/>` +
      `<path d="${rrPath()}" fill="none" stroke="${c}" stroke-width="5" stroke-dasharray="${f1(len)} ${f1(PERIM)}" stroke-linecap="round"/>` : "") +
    (running && v.frac > 0.001 ? `<circle cx="${f1(head[0])}" cy="${f1(head[1])}" r="${f1(4 + ph * 6)}" fill="${c}" fill-opacity="${f1(0.55 * (1 - ph))}"/><circle cx="${f1(head[0])}" cy="${f1(head[1])}" r="3.2" fill="#fff"/>` : "") +
    labelText(v, 44, MUTED, 96, 13) +
    digits(txt, 72, 82, digitSize(txt, 34, 108), TEXT, `fill-opacity="${f1(blink)}"`) +
    (v.mode === "done" ? digits("DONE", 72, 110, 13, RED) : v.mode === "running" ? dots : "") +
    stateBadge(v, t, c) +
    doneOverlay(v, t) + holdOverlay(v) + `</svg>`;
}


const STYLES = ["ring", "hourglass", "liquid", "border"];
const RENDER = { ring: renderA, hourglass: renderB, liquid: renderC, border: renderD };

function renderKey(style, v, t) {
  return (RENDER[style] || renderA)(v, t);
}

// A view for a timer that is not touched by the user: handy for icons and previews.
function staticView(mode, remaining, duration, label = "") {
  return { mode, remaining, duration, frac: duration ? clamp(remaining / duration, 0, 1) : 0, hold: 0, resetFlash: 0, flip: 1, label };
}

const api = { STYLES, renderKey, staticView, fmt };
if (typeof module !== "undefined" && module.exports) module.exports = api;
else globalThis.TimerRender = api;
