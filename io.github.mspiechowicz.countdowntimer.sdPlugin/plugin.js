// CountdownTimer for OpenDeck: an animated countdown on a deck key.
//   press        start / pause (and, once time is up, back to the start)
//   hold ~0.8 s  reset (a ring fills while you hold)
// Four looks, picked per key in the settings panel (see render.js). Duration, label,
// look, sound and the running countdown itself are kept in the key's settings, so they
// survive an OpenDeck restart; a running timer keeps going while its page is hidden.
//
// Stream Deck SDK v2 protocol over the local WebSocket. Zero dependencies: Node >= 22
// ships a global WebSocket client. Frames are SVGs pushed with setImage.

const fs = require("node:fs");
const { spawn } = require("node:child_process");
const { STYLES, renderKey } = require("./render.js");
const { FILES: SOUNDS, writeSounds } = require("./sound.js");

// ---------- CLI args (-port N -pluginUUID U -registerEvent E -info {...}) ----------
const args = {};
for (let i = 2; i < process.argv.length; i += 2) args[process.argv[i].replace(/^-+/, "")] = process.argv[i + 1];

const log = (...m) => console.error("[countdowntimer]", ...m);

const TICK_MS = 100;        // ~10 fps
const HOLD_MS = 800;        // hold this long to reset
const MAX_DURATION = 99 * 3600 + 59 * 60 + 59;
const DEFAULTS = { style: "ring", label: "", duration: 30 * 60, sound: true };
const MODES = new Set(["ready", "running", "paused", "done"]);

// ---------- sound (synthesised in sound.js, played via PipeWire/Pulse/ALSA) ----------
function playSound(players = ["/usr/bin/pw-play", "/usr/bin/paplay", "/usr/bin/aplay"]) {
  const bin = players.find((p) => fs.existsSync(p));
  if (!bin) return;
  try {
    if (!fs.existsSync(SOUNDS.done)) writeSounds();
    const child = spawn(bin, bin.endsWith("aplay") ? ["-q", SOUNDS.done] : [SOUNDS.done], { stdio: "ignore", detached: true });
    child.on("error", () => playSound(players.slice(players.indexOf(bin) + 1)));
    child.unref();
  } catch (e) { log("sound:", e.message); }
}

// ---------- per-key timer ----------
const int = (v, def, min, max) => {
  const n = Number(v);
  return Number.isFinite(n) ? Math.max(min, Math.min(max, Math.round(n))) : def;
};

class Timer {
  constructor(context, action, settings = {}, now = Date.now()) {
    this.context = context;
    this.action = action;
    this.visible = true;
    this.lastSvg = "";
    this.holdStart = 0;     // ms when the key went down (0 = not held)
    this.holdFired = false; // the hold already reset the timer; ignore the key-up
    this.flipAt = 0;        // ms of the last reset (drives the reset flash / hourglass flip)
    this.mode = "ready";
    this.remaining = DEFAULTS.duration; // seconds, valid when not running
    this.endAt = 0;                     // ms, valid when running
    this.load(settings);
    this.restore(settings.state, now);
  }

  // User-facing options only.
  load(s = {}) {
    this.style = STYLES.includes(s.style) ? s.style : this.style || DEFAULTS.style;
    this.label = typeof s.label === "string" ? s.label.trim().slice(0, 24) : this.label ?? DEFAULTS.label;
    const prev = this.duration;
    this.duration = int(s.duration, prev || DEFAULTS.duration, 1, MAX_DURATION);
    this.sound = typeof s.sound === "boolean" ? s.sound : this.sound ?? DEFAULTS.sound;
    // A new duration shows at once on a timer that has not started; a running or paused
    // one keeps its countdown and uses the new duration from the next reset.
    if (this.mode === "ready") this.remaining = this.duration;
  }

  // The countdown saved in settings (after an OpenDeck restart). Time passed while
  // OpenDeck was closed counts; a timer that ran out meanwhile shows "done" silently.
  restore(st, now) {
    if (!st || !MODES.has(st.mode)) return;
    this.mode = st.mode;
    this.remaining = Math.max(0, Math.min(Number(st.remaining) || 0, MAX_DURATION));
    if (st.mode === "running") {
      this.endAt = Number(st.endAt) || now;
      this.remaining = Math.max(0, (this.endAt - now) / 1000);
      if (this.remaining <= 0) { this.mode = "done"; this.remaining = 0; }
    } else if (st.mode === "ready") {
      this.remaining = this.duration;
    }
  }

  settings() {
    return {
      style: this.style, label: this.label, duration: this.duration, sound: this.sound,
      state: { mode: this.mode, remaining: Math.round(this.remaining * 1000) / 1000, endAt: this.mode === "running" ? this.endAt : 0 },
    };
  }

  save() {
    send({ event: "setSettings", context: this.context, payload: this.settings() });
  }

  left(now) {
    return this.mode === "running" ? Math.max(0, (this.endAt - now) / 1000) : this.remaining;
  }

  start(now) { this.mode = "running"; this.endAt = now + this.remaining * 1000; }
  pause(now) { this.remaining = this.left(now); this.mode = "paused"; this.endAt = 0; }
  reset(now) { this.mode = "ready"; this.remaining = this.duration; this.endAt = 0; this.flipAt = now; }

  // Short press.
  press(now = Date.now()) {
    if (this.mode === "running") this.pause(now);
    else if (this.mode === "done") this.reset(now);
    else this.start(now);
    this.save();
  }

  keyDown(now = Date.now()) { this.holdStart = now; this.holdFired = false; }

  keyUp(now = Date.now()) {
    const shortPress = this.holdStart && !this.holdFired; // a hold already reset it
    this.holdStart = 0;
    if (shortPress) this.press(now);
    this.holdFired = false;
  }

  // Called every tick, visible or not: finishes the countdown and fires the hold.
  update(now = Date.now()) {
    if (this.mode === "running" && now >= this.endAt) {
      this.mode = "done";
      this.remaining = 0;
      this.endAt = 0;
      this.save();
      if (this.sound) playSound();
    }
    if (this.holdStart && !this.holdFired && now - this.holdStart >= HOLD_MS) {
      this.holdFired = true;
      this.reset(now);
      this.save();
    }
  }

  view(now) {
    const remaining = this.left(now);
    return {
      mode: this.mode,
      remaining,
      duration: this.duration,
      frac: Math.max(0, Math.min(1, remaining / this.duration)),
      hold: this.holdStart && !this.holdFired ? Math.min(1, (now - this.holdStart) / HOLD_MS) : 0,
      resetFlash: this.flipAt ? Math.max(0, 1 - (now - this.flipAt) / 500) : 0,
      flip: this.flipAt ? Math.min(1, (now - this.flipAt) / 700) : 1,
      label: this.label,
    };
  }

  render(force = false, now = Date.now()) {
    if (!this.visible) return;
    const svg = renderKey(this.style, this.view(now), now / 1000);
    if (!force && svg === this.lastSvg) return;
    this.lastSvg = svg;
    send({ event: "setImage", context: this.context, payload: { image: "data:image/svg+xml;base64," + Buffer.from(svg).toString("base64"), target: 0, state: 0 } });
  }
}

// ---------- Stream Deck SDK v2 protocol ----------
let ws = null;
// context -> Timer. Kept when a key disappears (page switch), so a running timer keeps
// counting and still rings; it is shown again when the page comes back.
const timers = new Map();

function send(obj) {
  if (ws && ws.readyState === 1) ws.send(JSON.stringify(obj));
}

function stateToInspector(k) {
  send({ event: "sendToPropertyInspector", action: k.action, context: k.context, payload: { type: "state", settings: k.settings() } });
}

function handle(msg, now = Date.now()) {
  const { event, context, payload = {} } = msg;
  const k = timers.get(context);
  switch (event) {
    case "willAppear": {
      let t = k;
      if (t) { t.visible = true; t.action = msg.action || t.action; }
      else { t = new Timer(context, msg.action, payload.settings || {}, now); timers.set(context, t); }
      // Text lives in the image; keep the OpenDeck title empty so nothing overlaps it.
      send({ event: "setTitle", context, payload: { title: "", target: 0, state: 0 } });
      t.save();
      t.render(true, now);
      break;
    }
    case "willDisappear":
      if (k) { k.visible = false; k.holdStart = 0; k.lastSvg = ""; }
      break;
    case "keyDown":
      if (k) k.keyDown(now);
      break;
    case "keyUp":
      if (k) { k.keyUp(now); k.render(false, now); }
      break;
    case "didReceiveSettings":
      // Only the user-facing options; the countdown state is owned by the plugin.
      if (k && payload.settings) { k.load(payload.settings); k.render(false, now); }
      break;
    case "propertyInspectorDidAppear":
      if (k) stateToInspector(k);
      break;
    case "sendToPlugin": {
      if (!k) break;
      const p = payload || {};
      if (p.type === "config") {
        k.load({ ...k.settings(), ...p });
        k.save();
      } else if (p.type === "styleAll") {
        const style = STYLES.includes(p.style) ? p.style : k.style;
        for (const t of timers.values()) { t.style = style; t.save(); t.render(true, now); }
      } else if (p.type === "reset") {
        k.reset(now);
        k.save();
      } else if (p.type === "testSound") {
        playSound();
      }
      k.render(true, now);
      break;
    }
    default:
      break;
  }
}

function tick(now = Date.now()) {
  for (const k of timers.values()) {
    try { k.update(now); k.render(false, now); } catch (e) { log("tick:", e.message); }
  }
}

function connect() {
  if (!args.port || !args.pluginUUID || !args.registerEvent) {
    console.error("countdowntimer: missing -port / -pluginUUID / -registerEvent");
    process.exit(1);
  }
  try { writeSounds(); } catch (e) { log("sound file:", e.message); }
  ws = new WebSocket(`ws://127.0.0.1:${args.port}`);
  ws.addEventListener("open", () => {
    ws.send(JSON.stringify({ event: args.registerEvent, uuid: args.pluginUUID }));
    log("registered", args.pluginUUID);
    setInterval(tick, TICK_MS);
  });
  ws.addEventListener("message", (e) => {
    let msg;
    try { msg = JSON.parse(e.data); } catch { return; }
    try { handle(msg); } catch (err) { log(err); }
  });
  ws.addEventListener("close", () => process.exit(0)); // OpenDeck owns our lifetime
  ws.addEventListener("error", () => {});
}

if (require.main === module) connect();

module.exports = { Timer, handle, tick, timers, _setSocket: (s) => { ws = s; } };
