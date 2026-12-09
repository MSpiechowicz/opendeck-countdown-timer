//! One timer key: its options, the countdown and the press / hold handling.
//! Methods push the messages for OpenDeck into an `Out` list; main.rs sends them.

use serde_json::{Value, json};

use crate::render::{self, Mode, STYLES, View, js_round};

pub const HOLD_MS: f64 = 800.0; // hold this long to reset
pub const MAX_DURATION: i64 = 99 * 3600 + 59 * 60 + 59;
const DEFAULT_DURATION: i64 = 30 * 60;

pub enum Out {
	/// An event as it goes on the wire.
	Event(Value),
	PlaySound,
}

/// JavaScript's Number(v) for the values settings can hold (NaN as None).
fn js_number(v: Option<&Value>) -> Option<f64> {
	match v? {
		Value::Null => Some(0.0),
		Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
		Value::Number(n) => n.as_f64(),
		Value::String(s) => {
			let s = s.trim();
			if s.is_empty() { Some(0.0) } else { s.parse().ok().filter(|n: &f64| n.is_finite()) }
		}
		_ => None,
	}
}

/// A whole number of ms (since the epoch) is written without ".0", as JavaScript does.
fn jnum(n: f64) -> Value {
	if n.fract() == 0.0 && n.abs() < 9e15 { json!(n as i64) } else { json!(n) }
}

pub struct Timer {
	pub context: String,
	pub action: String,
	pub visible: bool,
	last_svg: String,
	hold_start: Option<f64>, // ms when the key went down
	hold_fired: bool,        // the hold already reset the timer; ignore the key-up
	flip_at: Option<f64>,    // ms of the last reset (reset flash / hourglass flip)
	mode: Mode,
	remaining: f64, // s, valid when not running
	end_at: f64,    // ms since the epoch, valid when running
	pub style: String,
	label: String,
	duration: i64,
	sound: bool,
}

impl Timer {
	pub fn new(context: &str, action: &str, settings: &Value, now: f64) -> Timer {
		let mut t = Timer {
			context: context.into(),
			action: action.into(),
			visible: true,
			last_svg: String::new(),
			hold_start: None,
			hold_fired: false,
			flip_at: None,
			mode: Mode::Ready,
			remaining: DEFAULT_DURATION as f64,
			end_at: 0.0,
			style: "ring".into(),
			label: String::new(),
			duration: DEFAULT_DURATION,
			sound: true,
		};
		t.load(settings);
		t.restore(&settings["state"], now);
		t
	}

	/// User-facing options only; anything missing or invalid keeps its current value.
	pub fn load(&mut self, s: &Value) {
		if let Some(st) = s["style"].as_str().filter(|st| STYLES.contains(st)) {
			self.style = st.into();
		}
		if let Some(l) = s["label"].as_str() {
			self.label = l.trim().chars().take(24).collect();
		}
		if let Some(n) = js_number(s.get("duration")) {
			self.duration = (js_round(n) as i64).clamp(1, MAX_DURATION);
		}
		if let Some(b) = s["sound"].as_bool() {
			self.sound = b;
		}
		// A new duration shows at once on a timer that has not started; a running or paused
		// one keeps its countdown and uses the new duration from the next reset.
		if self.mode == Mode::Ready {
			self.remaining = self.duration as f64;
		}
	}

	/// The countdown saved in settings (after an OpenDeck restart). Time passed while
	/// OpenDeck was closed counts; a timer that ran out meanwhile shows "done" silently.
	fn restore(&mut self, st: &Value, now: f64) {
		let Some(mode) = st["mode"].as_str().and_then(Mode::parse) else { return };
		self.mode = mode;
		let rem = js_number(st.get("remaining")).unwrap_or(0.0);
		self.remaining = rem.min(MAX_DURATION as f64).max(0.0);
		match mode {
			Mode::Running => {
				self.end_at = js_number(st.get("endAt")).filter(|&n| n != 0.0).unwrap_or(now);
				self.remaining = ((self.end_at - now) / 1000.0).max(0.0);
				if self.remaining <= 0.0 {
					self.mode = Mode::Done;
					self.remaining = 0.0;
				}
			}
			Mode::Ready => self.remaining = self.duration as f64,
			_ => {}
		}
	}

	pub fn settings(&self) -> Value {
		json!({
			"style": self.style, "label": self.label, "duration": self.duration, "sound": self.sound,
			"state": {
				"mode": self.mode.name(),
				"remaining": jnum(js_round(self.remaining * 1000.0) / 1000.0),
				"endAt": if self.mode == Mode::Running { jnum(self.end_at) } else { json!(0) },
			},
		})
	}

	pub fn save(&self, out: &mut Vec<Out>) {
		out.push(Out::Event(json!({ "event": "setSettings", "context": self.context, "payload": self.settings() })));
	}

	pub fn inspector_state(&self, out: &mut Vec<Out>) {
		out.push(Out::Event(json!({
			"event": "sendToPropertyInspector", "action": self.action, "context": self.context,
			"payload": { "type": "state", "settings": self.settings() },
		})));
	}

	fn left(&self, now: f64) -> f64 {
		if self.mode == Mode::Running { ((self.end_at - now) / 1000.0).max(0.0) } else { self.remaining }
	}

	fn start(&mut self, now: f64) {
		self.mode = Mode::Running;
		self.end_at = now + self.remaining * 1000.0;
	}

	fn pause(&mut self, now: f64) {
		self.remaining = self.left(now);
		self.mode = Mode::Paused;
		self.end_at = 0.0;
	}

	pub fn reset(&mut self, now: f64) {
		self.mode = Mode::Ready;
		self.remaining = self.duration as f64;
		self.end_at = 0.0;
		self.flip_at = Some(now);
	}

	/// Short press: start / pause, and once time is up, back to the start.
	fn press(&mut self, now: f64, out: &mut Vec<Out>) {
		match self.mode {
			Mode::Running => self.pause(now),
			Mode::Done => self.reset(now),
			_ => self.start(now),
		}
		self.save(out);
	}

	pub fn key_down(&mut self, now: f64) {
		self.hold_start = Some(now);
		self.hold_fired = false;
	}

	pub fn key_up(&mut self, now: f64, out: &mut Vec<Out>) {
		let short_press = self.hold_start.is_some() && !self.hold_fired; // a hold already reset it
		self.hold_start = None;
		if short_press {
			self.press(now, out);
		}
		self.hold_fired = false;
	}

	pub fn hide(&mut self) {
		self.visible = false;
		self.hold_start = None;
		self.last_svg.clear();
	}

	/// Called every tick, visible or not: finishes the countdown and fires the hold.
	pub fn update(&mut self, now: f64, out: &mut Vec<Out>) {
		if self.mode == Mode::Running && now >= self.end_at {
			self.mode = Mode::Done;
			self.remaining = 0.0;
			self.end_at = 0.0;
			self.save(out);
			if self.sound {
				out.push(Out::PlaySound);
			}
		}
		if let Some(start) = self.hold_start
			&& !self.hold_fired
			&& now - start >= HOLD_MS
		{
			self.hold_fired = true;
			self.reset(now);
			self.save(out);
		}
	}

	pub fn view(&self, now: f64) -> View {
		let remaining = self.left(now);
		View {
			mode: self.mode,
			remaining,
			frac: (remaining / self.duration as f64).clamp(0.0, 1.0),
			hold: match self.hold_start {
				Some(s) if !self.hold_fired => ((now - s) / HOLD_MS).min(1.0),
				_ => 0.0,
			},
			reset_flash: self.flip_at.map_or(0.0, |f| (1.0 - (now - f) / 500.0).max(0.0)),
			flip: self.flip_at.map_or(1.0, |f| ((now - f) / 700.0).min(1.0)),
			label: self.label.clone(),
		}
	}

	pub fn render(&mut self, force: bool, now: f64, out: &mut Vec<Out>) {
		if !self.visible {
			return;
		}
		let svg = render::render_key(&self.style, &self.view(now), now / 1000.0);
		if !force && svg == self.last_svg {
			return;
		}
		out.push(Out::Event(json!({
			"event": "setImage", "context": self.context,
			"payload": { "image": format!("data:image/svg+xml;base64,{}", base64(svg.as_bytes())), "target": 0, "state": 0 },
		})));
		self.last_svg = svg;
	}
}

fn base64(data: &[u8]) -> String {
	const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
	let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
	for c in data.chunks(3) {
		let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
		out.push(T[(n >> 18) as usize & 63] as char);
		out.push(T[(n >> 12) as usize & 63] as char);
		out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
		out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
	}
	out
}

#[cfg(test)]
mod tests {
	use super::*;

	fn events(out: &[Out]) -> Vec<&Value> {
		out.iter().filter_map(|o| if let Out::Event(v) = o { Some(v) } else { None }).collect()
	}

	#[test]
	fn press_hold_and_finish() {
		let mut out = Vec::new();
		let mut t = Timer::new("c", "a", &json!({ "duration": 10, "style": "liquid" }), 1000.0);
		assert_eq!(t.settings()["state"], json!({ "mode": "ready", "remaining": 10, "endAt": 0 }));
		t.key_down(1000.0);
		t.key_up(1100.0, &mut out);
		assert_eq!(t.settings()["state"]["mode"], "running");
		t.update(5100.0, &mut out);
		t.key_down(5100.0);
		t.key_up(5200.0, &mut out);
		assert_eq!(t.settings()["state"], json!({ "mode": "paused", "remaining": 5.9, "endAt": 0 }));
		// A hold resets and swallows the key-up.
		t.key_down(6000.0);
		t.update(6900.0, &mut out);
		t.key_up(7000.0, &mut out);
		assert_eq!(t.settings()["state"]["mode"], "ready");
		t.key_down(8000.0);
		t.key_up(8050.0, &mut out);
		out.clear();
		t.update(18050.0, &mut out);
		assert_eq!(t.settings()["state"]["mode"], "done");
		assert!(matches!(out.last(), Some(Out::PlaySound)));
		assert_eq!(events(&out)[0]["event"], "setSettings");
	}

	#[test]
	fn restores_after_restart() {
		let saved = json!({ "duration": 60, "state": { "mode": "running", "remaining": 60, "endAt": 100_000 } });
		let t = Timer::new("c", "a", &saved, 70_000.0);
		assert_eq!(t.settings()["state"], json!({ "mode": "running", "remaining": 30, "endAt": 100_000 }));
		let t = Timer::new("c", "a", &saved, 200_000.0);
		assert_eq!(t.settings()["state"]["mode"], "done");
		let t = Timer::new("c", "a", &json!({ "duration": "90", "label": "  Tea  ", "style": "nope" }), 0.0);
		assert_eq!((t.duration, t.label.as_str(), t.style.as_str()), (90, "Tea", "ring"));
	}

	#[test]
	fn base64_matches_reference() {
		assert_eq!(base64(b"fo"), "Zm8=");
		assert_eq!(base64("↺".as_bytes()), "4oa6");
	}
}
