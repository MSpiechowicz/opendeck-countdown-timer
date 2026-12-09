//! CountdownTimer key renderer: pure functions from a timer view to a 144x144 SVG frame.
//! Four styles, picked per key in the settings panel:
//!   ring      glowing arc around a minute-tick dial
//!   hourglass sand falls from the top bulb into a pile below
//!   liquid    the whole tile drains, violet -> amber -> red
//!   border    the tile's own border is the progress bar
//!
//! The settings panel draws its previews with pi/render.js, the same renderer in
//! JavaScript; tools/parity.js checks that both give identical SVGs.

use std::f64::consts::PI;
use std::fmt::Write;

pub const STYLES: [&str; 4] = ["ring", "hourglass", "liquid", "border"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
	Ready,
	Running,
	Paused,
	Done,
}

impl Mode {
	pub fn parse(s: &str) -> Option<Mode> {
		Some(match s {
			"ready" => Mode::Ready,
			"running" => Mode::Running,
			"paused" => Mode::Paused,
			"done" => Mode::Done,
			_ => return None,
		})
	}
	pub fn name(self) -> &'static str {
		match self {
			Mode::Ready => "ready",
			Mode::Running => "running",
			Mode::Paused => "paused",
			Mode::Done => "done",
		}
	}
}

/// What a key shows: remaining time in s, frac 0..1 left, hold 0..1 hold-to-reset
/// progress, reset_flash 0..1, flip 0..1 (hourglass turning after a reset).
#[derive(Clone, Debug)]
pub struct View {
	pub mode: Mode,
	pub remaining: f64,
	pub frac: f64,
	pub hold: f64,
	pub reset_flash: f64,
	pub flip: f64,
	pub label: String,
}

const BG: &str = "#0d1117";
const TRACK: &str = "#23262e";
const TEXT: &str = "#e8eaed";
const MUTED: &str = "#9aa0a6";
const CYAN: &str = "#4cc2ff";
const AMBER: &str = "#ffb020";
const RED: &str = "#ff5252";
const GREEN: &str = "#3ddc84";
const VIOLET: &str = "#a78bfa";

/// Rounds half up (towards +inf), like JavaScript's Math.round.
pub fn js_round(x: f64) -> f64 {
	let f = x.floor();
	if x - f >= 0.5 { f + 1.0 } else { f }
}

/// Formats a number the way JavaScript prints it (shortest form, no "-0").
fn num(n: f64) -> String {
	if n == 0.0 { "0".into() } else { format!("{n}") }
}

fn r1(n: f64) -> f64 {
	js_round(n * 10.0) / 10.0
}

fn f1(n: f64) -> String {
	num(r1(n))
}

fn ease_in_out(k: f64) -> f64 {
	if k < 0.5 { 2.0 * k * k } else { 1.0 - (-2.0 * k + 2.0).powf(2.0) / 2.0 }
}

fn esc(s: &str) -> String {
	s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn mix(hex: &str, k: f64) -> String {
	let p = |h: &str, i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0) as f64;
	let c = |i: usize| js_round(p(hex, i) * k + p(BG, i) * (1.0 - k)) as u8;
	format!("#{:02x}{:02x}{:02x}", c(1), c(3), c(5))
}

/// Colour by time left: calm, amber in the last 20 %, red in the last 5 %.
fn urgency(v: &View) -> Option<&'static str> {
	if v.mode == Mode::Done {
		Some(RED)
	} else if v.frac > 0.2 {
		None
	} else if v.frac > 0.05 {
		Some(AMBER)
	} else {
		Some(RED)
	}
}

/// "mm:ss", or "h:mm:ss" from one hour.
pub fn fmt(sec: f64) -> String {
	let sec = (sec - 1e-6).ceil().max(0.0) as i64;
	let (h, m, s) = (sec / 3600, (sec % 3600) / 60, sec % 60);
	if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m:02}:{s:02}") }
}

fn svg_open(defs: &str) -> String {
	format!(
		r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 144 144"><defs>{defs}</defs><rect width="144" height="144" rx="10" fill="{BG}"/>"#
	)
}

const TILE: &str = r#"x="9" y="9" width="126" height="126" rx="14""#;

fn digits(text: &str, x: f64, y: f64, size: f64, color: &str, extra: &str) -> String {
	format!(
		r#"<text x="{}" y="{}" text-anchor="middle" font-family="sans-serif" font-weight="800" font-size="{}" fill="{color}" {extra}>{}</text>"#,
		num(x),
		num(y),
		num(size),
		esc(text)
	)
}

/// Bold digits are ~0.58 em wide, colons ~0.3 em.
fn text_em(txt: &str) -> f64 {
	txt.chars().fold(0.0, |w, ch| w + if ch == ':' { 0.3 } else { 0.58 })
}

fn digit_size(txt: &str, max: f64, width: f64) -> f64 {
	max.min((width / text_em(txt)).floor())
}

fn arc(cx: f64, cy: f64, r: f64, a0: f64, a1: f64) -> String {
	if a1 - a0 >= PI * 2.0 - 1e-3 {
		return format!("M{},{} A{},{} 0 1 1 {},{}", num(cx), num(cy - r), num(r), num(r), num(cx - 0.01), num(cy - r));
	}
	let p = |a: f64| (cx + r * a.sin(), cy - r * a.cos());
	let ((xa, ya), (xb, yb)) = (p(a0), p(a1));
	format!(
		"M{},{} A{},{} 0 {} 1 {},{}",
		f1(xa),
		f1(ya),
		num(r),
		num(r),
		if a1 - a0 > PI { 1 } else { 0 },
		f1(xb),
		f1(yb)
	)
}

/// Hold-to-reset overlay shared by every design: dim + sweeping ring + ↺.
fn hold_overlay(v: &View) -> String {
	let mut o = String::new();
	if v.hold > 0.0 {
		let _ = write!(
			o,
			r##"<rect {TILE} fill="{BG}" fill-opacity="{}"/><circle cx="72" cy="72" r="30" fill="none" stroke="#ffffff" stroke-opacity="0.15" stroke-width="6"/><path d="{}" fill="none" stroke="#ffffff" stroke-width="6" stroke-linecap="round"/><text x="72" y="81" text-anchor="middle" font-family="sans-serif" font-weight="800" font-size="26" fill="#ffffff">↺</text><text x="72" y="124" text-anchor="middle" font-family="sans-serif" font-weight="700" font-size="12" fill="#ffffff" fill-opacity="0.85">hold to reset</text>"##,
			f1(0.96 * (v.hold * 3.0).min(1.0)),
			arc(72.0, 72.0, 30.0, 0.0, v.hold.max(0.01) * PI * 2.0)
		);
	}
	if v.reset_flash > 0.0 {
		let _ = write!(o, r##"<rect {TILE} fill="#ffffff" fill-opacity="{}"/>"##, f1(v.reset_flash * 0.35));
	}
	o
}

fn done_overlay(v: &View, t: f64) -> String {
	if v.mode != Mode::Done {
		return String::new();
	}
	let p = ((t * PI * 2.0 * 1.6).sin() + 1.0) / 2.0;
	format!(
		r#"<rect {TILE} fill="{RED}" fill-opacity="{}" stroke="{RED}" stroke-opacity="{}" stroke-width="4"/>"#,
		f1(0.08 + p * 0.2),
		f1(0.5 + p * 0.5)
	)
}

/// Label shrinks to fit max_w (down to 9 px), then gets an ellipsis if still too long.
fn fit_label(text: &str, max_w: f64, max_size: f64) -> (String, f64) {
	let chars: Vec<char> = text.chars().collect();
	let mut n = chars.len();
	let mut size = max_size.min((max_w / (n as f64 * 0.6)).floor());
	while size < 9.0 && n > 1 {
		n -= 1;
		size = max_size.min((max_w / ((n + 1) as f64 * 0.6)).floor());
	}
	let txt: String = chars[..n].iter().collect();
	let txt = if n == chars.len() { txt } else { txt.trim_end().to_string() + "…" };
	(txt, size.max(9.0))
}

fn label_text(v: &View, y: i32, color: &str, max_w: f64, max_size: f64) -> String {
	if v.label.is_empty() {
		return String::new();
	}
	let (txt, size) = fit_label(&v.label, max_w, max_size);
	format!(
		r#"<text x="72" y="{y}" text-anchor="middle" font-family="sans-serif" font-weight="700" font-size="{}" letter-spacing="0.3" fill="{color}">{}</text>"#,
		num(size),
		esc(&txt)
	)
}

/// State badge in the top-right corner (same place in every design).
fn state_badge(v: &View, t: f64, c: &str) -> String {
	if v.mode != Mode::Ready && v.mode != Mode::Paused {
		return String::new();
	}
	let (x, y) = (120.0, 24.0);
	let paused = v.mode == Mode::Paused;
	let op = if paused { 0.6 + 0.4 * (((t * 5.0).sin() + 1.0) / 2.0) } else { 1.0 };
	let icon = if paused {
		format!(
			r#"<rect x="{}" y="{}" width="2.6" height="8" rx="1" fill="{BG}"/><rect x="{}" y="{}" width="2.6" height="8" rx="1" fill="{BG}"/>"#,
			num(x - 3.5),
			num(y - 4.0),
			num(x + 0.9),
			num(y - 4.0)
		)
	} else {
		format!(
			r#"<path d="M{},{} L{},{} L{},{} Z" fill="{BG}" stroke="{BG}" stroke-width="1.2" stroke-linejoin="round"/>"#,
			num(x - 2.2),
			num(y - 4.0),
			num(x + 4.0),
			num(y),
			num(x - 2.2),
			num(y + 4.0)
		)
	};
	format!(r#"<g opacity="{}"><circle cx="{}" cy="{}" r="7.5" fill="{c}"/>{icon}</g>"#, f1(op), num(x), num(y))
}

fn blink(v: &View, t: f64, done_low: f64) -> f64 {
	match v.mode {
		Mode::Paused => 0.45 + 0.55 * (((t * 5.0).sin() + 1.0) / 2.0),
		Mode::Done => {
			if (t * 2.0) % 1.0 < 0.6 {
				1.0
			} else {
				done_low
			}
		}
		_ => 1.0,
	}
}

fn time_text(v: &View) -> String {
	if v.mode == Mode::Done { "00:00".into() } else { fmt(v.remaining) }
}

// ---------------- A · Glow ring ----------------
fn render_ring(v: &View, t: f64) -> String {
	let c = urgency(v).unwrap_or(CYAN);
	let has_label = !v.label.is_empty();
	let (cx, cy, r) = (72.0, if has_label { 64.0 } else { 72.0 }, if has_label { 43.0 } else { 49.0 });
	let a1 = v.frac * PI * 2.0;
	let p = |rr: f64, a: f64| (cx + rr * a.sin(), cy - rr * a.cos());
	let head = p(r, a1);
	let txt = time_text(v);
	let ds = digit_size(&txt, 26.0, (r - 16.0) * 2.0);
	let bl = blink(v, t, 0.25);
	let mut ticks = String::new();
	for i in 0..60 {
		let a = (i as f64 / 60.0) * PI * 2.0;
		let (x1, y1) = p(r - 11.0, a);
		let (x2, y2) = p(r - if i % 5 != 0 { 13.0 } else { 15.0 }, a);
		let _ = write!(
			ticks,
			r#"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="{MUTED}" stroke-opacity="{}" stroke-width="1.2"/>"#,
			f1(x1),
			f1(y1),
			f1(x2),
			f1(y2),
			if i % 5 != 0 { "0.25" } else { "0.5" }
		);
	}
	let running = v.mode == Mode::Running;
	let ph = (t * 1.4) % 1.0;
	let mut s = svg_open("");
	let _ = write!(
		s,
		r#"<rect {TILE} fill="{c}" fill-opacity="0.05" stroke="{}" stroke-width="2"/><circle cx="{}" cy="{}" r="{}" fill="none" stroke="{TRACK}" stroke-width="8"/>{ticks}"#,
		mix(c, 0.35),
		num(cx),
		num(cy),
		num(r)
	);
	if v.frac > 0.002 {
		let d = arc(cx, cy, r, 0.0, a1);
		let _ = write!(
			s,
			r#"<path d="{d}" fill="none" stroke="{c}" stroke-opacity="0.22" stroke-width="15" stroke-linecap="round"/><path d="{d}" fill="none" stroke="{c}" stroke-width="8" stroke-linecap="round"/>"#
		);
	}
	if running && v.frac > 0.002 {
		let _ = write!(
			s,
			r##"<circle cx="{0}" cy="{1}" r="{2}" fill="{c}" fill-opacity="{3}"/><circle cx="{0}" cy="{1}" r="3.2" fill="#fff"/>"##,
			f1(head.0),
			f1(head.1),
			f1(4.0 + ph * 5.0),
			f1(0.5 * (1.0 - ph))
		);
	}
	// Cap height of the bold digits is ~0.72 em: put the baseline so the glyphs sit on the ring centre.
	s += &digits(&txt, cx, r1(cy + ds * 0.36), ds, TEXT, &format!(r#"fill-opacity="{}""#, f1(bl)));
	if v.mode == Mode::Done {
		s += &digits("DONE", cx, r1(cy + ds * 0.36 + 15.0), 10.0, RED, "");
	}
	s + &label_text(v, 126, MUTED, 104.0, 13.0) + &state_badge(v, t, c) + &done_overlay(v, t) + &hold_overlay(v) + "</svg>"
}

// ---------------- B · Hourglass ----------------
// Curved glass bulbs between wooden caps; golden sand clipped to the glass. The top
// surface funnels down as it drains, a mound grows below, fed by a falling stream.
const HG_TOP: f64 = 19.0;
const HG_NECK: f64 = 50.0;
const HG_BOT: f64 = 81.0;
const BULB: &str = "M51,19 L93,19 C95,36 76,43 74.5,50 C76,57 95,64 93,81 L51,81 C49,64 68,57 69.5,50 C68,43 49,36 51,19 Z";

fn render_hourglass(v: &View, t: f64) -> String {
	let c = urgency(v).unwrap_or(AMBER);
	let done = v.mode == Mode::Done;
	let running = v.mode == Mode::Running && v.frac > 0.001;
	let (neck, bot) = (HG_NECK, HG_BOT);
	// The top bulb narrows towards the neck, so little sand still has visible height:
	// map volume to height with a square root and keep a small cone until the very end.
	let h_top = if v.frac > 0.001 { (30.0 * v.frac.sqrt()).max(3.0) } else { 0.0 };
	let s_top = neck - h_top;
	// Bottom mound: grows from the base, peak always stays below the neck.
	let g = 1.0 - v.frac;
	let edge_y = bot - 19.0 * g.powf(0.9);
	let peak_y = (neck + 7.0).max(edge_y - 2.0 - 6.0 * (g * 2.0).min(1.0));
	let rot = if v.flip < 1.0 { 180.0 * (1.0 - ease_in_out(v.flip)) } else { 0.0 };
	let shake = if done && (t % 1.5) < 0.5 { (t * 34.0).sin() * 4.0 } else { 0.0 };
	let (sand_a, sand_b) = if done { ("#ff8a8a", "#d93b3b") } else { ("#ffd98a", "#e0962a") };
	let defs = format!(
		concat!(
			r#"<clipPath id="bulb"><path d="{bulb}"/></clipPath>"#,
			r#"<linearGradient id="sand" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient>"#,
			r##"<linearGradient id="wood" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#c9925a"/><stop offset="1" stop-color="#7a4b22"/></linearGradient>"##,
			r#"<radialGradient id="glow" cx="0.5" cy="0.5" r="0.5"><stop offset="0" stop-color="{c}" stop-opacity="0.35"/><stop offset="1" stop-color="{c}" stop-opacity="0"/></radialGradient>"#
		),
		bulb = BULB,
		a = sand_a,
		b = sand_b,
		c = c
	);
	let mut sand = String::new();
	if h_top > 0.0 {
		// Gentle funnel dip in the surface while sand flows out (never deeper than the sand).
		let dip = if running { (h_top * 0.5).min(5.0) } else { (h_top * 0.3).min(2.0) };
		let _ = write!(
			sand,
			r#"<path d="M40,{} L40,{} Q72,{} 104,{} L104,{} Z" fill="url(#sand)"/>"#,
			num(neck + 1.0),
			f1(s_top),
			f1(s_top + dip * 2.0),
			f1(s_top),
			num(neck + 1.0)
		);
	}
	if g > 0.002 {
		let _ = write!(
			sand,
			r#"<path d="M40,{} L40,{} Q72,{} 104,{} L104,{} Z" fill="url(#sand)"/>"#,
			num(bot + 1.0),
			f1(edge_y),
			f1(2.0 * peak_y - edge_y),
			f1(edge_y),
			num(bot + 1.0)
		);
	}
	let mut stream = String::new();
	if running {
		// One clean, slightly tapered solid stream from the neck to the top of the mound.
		let y1 = if g > 0.002 { peak_y + 1.0 } else { bot - 1.0 };
		stream = format!(
			r#"<path d="M70.9,{n} L73.1,{n} L72.7,{y} L71.3,{y} Z" fill="{a}"/><ellipse cx="72" cy="{y}" rx="2.4" ry="1" fill="{a}" fill-opacity="0.8"/>"#,
			n = num(neck - 1.0),
			y = f1(y1),
			a = sand_a
		);
	}
	let glass = format!(
		concat!(
			r##"<path d="{bulb}" fill="#ffffff" fill-opacity="0.05"/>"##,
			r#"<g clip-path="url(#bulb)">{sand}{stream}</g>"#,
			r##"<path d="{bulb}" fill="none" stroke="#d8ecff" stroke-opacity="0.55" stroke-width="1.6" stroke-linejoin="round"/>"##,
			r##"<path d="M55,23 C54,33 60,40 66,45" fill="none" stroke="#ffffff" stroke-opacity="0.35" stroke-width="2" stroke-linecap="round"/>"##,
			r##"<path d="M55,77 C54,70 58,63 63,58" fill="none" stroke="#ffffff" stroke-opacity="0.22" stroke-width="2" stroke-linecap="round"/>"##
		),
		bulb = BULB,
		sand = sand,
		stream = stream
	);
	let frame = format!(
		concat!(
			r#"<rect x="46" y="{t6}" width="52" height="7" rx="3" fill="url(#wood)"/>"#,
			r#"<rect x="46" y="{b1}" width="52" height="7" rx="3" fill="url(#wood)"/>"#,
			r##"<rect x="47.5" y="{top}" width="3" height="{h}" rx="1.5" fill="#9a6a3a"/>"##,
			r##"<rect x="93.5" y="{top}" width="3" height="{h}" rx="1.5" fill="#9a6a3a"/>"##
		),
		t6 = num(HG_TOP - 6.0),
		b1 = num(bot - 1.0),
		top = num(HG_TOP),
		h = num(bot - HG_TOP)
	);
	let txt = if done { "DONE".to_string() } else { fmt(v.remaining) };
	let bl = blink(v, t, 0.35);
	let has_label = !v.label.is_empty();
	let mut s = svg_open(&defs);
	let _ = write!(s, r#"<rect {TILE} fill="{c}" fill-opacity="0.05" stroke="{}" stroke-width="2"/>"#, mix(c, 0.4));
	if v.mode == Mode::Running && v.frac > 0.001 || done {
		s += r#"<ellipse cx="72" cy="50" rx="44" ry="42" fill="url(#glow)"/>"#;
	}
	let _ = write!(s, r#"<g transform="rotate({} 72 {})">{glass}{frame}</g>"#, f1(rot + shake), num(neck));
	s += &state_badge(v, t, c);
	s += &label_text(v, 103, MUTED, 100.0, 11.0);
	s += &digits(
		&txt,
		72.0,
		if has_label { 126.0 } else { 121.0 },
		digit_size(&txt, if has_label { 22.0 } else { 26.0 }, 100.0),
		if done { RED } else { TEXT },
		&format!(r#"fill-opacity="{}""#, f1(if done { 1.0 } else { bl })),
	);
	s + &done_overlay(v, t) + &hold_overlay(v) + "</svg>"
}

// ---------------- C · Draining liquid ----------------
fn wave(y0: f64, amp: f64, wl: f64, ph: f64) -> String {
	let mut d = String::new();
	let mut x = 6;
	while x <= 138 {
		let _ = write!(d, "{}{},{}", if d.is_empty() { "M" } else { " L" }, x, f1(y0 + amp * ((x as f64 / wl) * PI * 2.0 + ph).sin()));
		x += 4;
	}
	d + " L138,140 L6,140 Z"
}

fn render_liquid(v: &View, t: f64) -> String {
	// colour drains from violet to amber to red as time runs out
	let c = if v.mode == Mode::Done {
		RED
	} else if v.frac > 0.2 {
		VIOLET
	} else if v.frac > 0.05 {
		AMBER
	} else {
		RED
	};
	let y = 134.0 - v.frac * 112.0;
	let tt = if v.mode == Mode::Paused { 0.0 } else { t }; // waves freeze while paused
	let amp = if v.mode == Mode::Running { 2.6 } else { 1.4 };
	let txt = time_text(v);
	let bl = blink(v, t, 0.3);
	let defs = format!(
		r#"<clipPath id="cl"><rect {TILE}/></clipPath><linearGradient id="lg" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{c}" stop-opacity="0.95"/><stop offset="1" stop-color="{c}" stop-opacity="0.35"/></linearGradient>"#
	);
	let mut s = svg_open(&defs);
	let _ = write!(
		s,
		r#"<rect {TILE} fill="{c}" fill-opacity="0.06"/><g clip-path="url(#cl)"><path d="{}" fill="{c}" fill-opacity="0.35"/><path d="{}" fill="url(#lg)"/></g><rect {TILE} fill="none" stroke="{}" stroke-width="3"/>"#,
		wave(y - 2.0, amp * 0.8, 52.0, -tt * 2.4 + 2.0),
		wave(y, amp, 40.0, tt * 3.0),
		mix(c, 0.9)
	);
	s += &label_text(v, 44, TEXT, 96.0, 13.0);
	s += &digits(
		&txt,
		72.0,
		82.0,
		digit_size(&txt, 34.0, 112.0),
		TEXT,
		&format!(r#"fill-opacity="{}" stroke="{BG}" stroke-width="5" stroke-opacity="0.55" paint-order="stroke""#, f1(bl)),
	);
	if v.mode == Mode::Done {
		s += &digits("DONE", 72.0, 110.0, 13.0, RED, "");
	}
	s + &state_badge(v, t, "#ffffff") + &done_overlay(v, t) + &hold_overlay(v) + "</svg>"
}

// ---------------- D · Border runner ----------------
// The tile's own border is the progress bar: it shrinks clockwise from the top centre,
// with a bright spark running at its head.
const RR: (f64, f64, f64, f64, f64) = (9.0, 9.0, 126.0, 126.0, 14.0);

fn perim() -> f64 {
	let (_, _, w, h, r) = RR;
	2.0 * (w + h - 4.0 * r) + 2.0 * PI * r
}

fn rr_path() -> String {
	let (x, y, w, h, r) = RR;
	let n = num;
	format!(
		"M{},{} L{},{} A{},{} 0 0 1 {},{} L{},{} A{},{} 0 0 1 {},{} L{},{} A{},{} 0 0 1 {},{} L{},{} A{},{} 0 0 1 {},{} Z",
		n(x + w / 2.0), n(y), n(x + w - r), n(y), n(r), n(r), n(x + w), n(y + r), n(x + w), n(y + h - r), n(r), n(r),
		n(x + w - r), n(y + h), n(x + r), n(y + h), n(r), n(r), n(x), n(y + h - r), n(x), n(y + r), n(r), n(r), n(x + r), n(y)
	)
}

/// The point `len` along the border, clockwise from the top centre.
fn rr_point(len: f64) -> (f64, f64) {
	let (x, y, w, h, r) = RR;
	let q = (PI * r) / 2.0;
	type Seg<'a> = (f64, &'a dyn Fn(f64) -> (f64, f64));
	let segs: [Seg; 9] = [
		(w / 2.0 - r, &|d| (x + w / 2.0 + d, y)),
		(q, &|d| {
			let a = d / r;
			(x + w - r + r * a.sin(), y + r - r * a.cos())
		}),
		(h - 2.0 * r, &|d| (x + w, y + r + d)),
		(q, &|d| {
			let a = d / r;
			(x + w - r + r * a.cos(), y + h - r + r * a.sin())
		}),
		(w - 2.0 * r, &|d| (x + w - r - d, y + h)),
		(q, &|d| {
			let a = d / r;
			(x + r - r * a.sin(), y + h - r + r * a.cos())
		}),
		(h - 2.0 * r, &|d| (x, y + h - r - d)),
		(q, &|d| {
			let a = d / r;
			(x + r - r * a.cos(), y + r - r * a.sin())
		}),
		(w / 2.0 - r, &|d| (x + r + d, y)),
	];
	let p = perim();
	let mut rest = ((len % p) + p) % p;
	for (l, f) in segs {
		if rest <= l {
			return f(rest);
		}
		rest -= l;
	}
	(x + w / 2.0, y)
}

fn render_border(v: &View, t: f64) -> String {
	let c = urgency(v).unwrap_or(GREEN);
	let p = perim();
	let len = p * v.frac;
	let head = rr_point(len);
	let txt = time_text(v);
	let bl = blink(v, t, 0.3);
	let running = v.mode == Mode::Running;
	// seconds ticker: 12 dots, the active one sweeps once per real second of countdown
	let sec = (v.remaining.ceil() % 60.0) as i64;
	let mut dots = String::new();
	for i in 0..12 {
		let on = sec / 5 >= i;
		let _ = write!(
			dots,
			r#"<circle cx="{}" cy="104" r="1.8" fill="{}" fill-opacity="{}"/>"#,
			f1(39.0 + i as f64 * 6.0),
			if on { c } else { TRACK },
			if on { "0.9" } else { "1" }
		);
	}
	let ph = (t * 1.6) % 1.0;
	let path = rr_path();
	let mut s = svg_open("");
	let _ = write!(s, r#"<path d="{path}" fill="{c}" fill-opacity="0.05" stroke="{TRACK}" stroke-width="5"/>"#);
	if v.frac > 0.001 {
		let dash = format!(r#"stroke-dasharray="{} {}""#, f1(len), f1(p));
		let _ = write!(
			s,
			r#"<path d="{path}" fill="none" stroke="{c}" stroke-opacity="0.25" stroke-width="11" {dash} stroke-linecap="round"/><path d="{path}" fill="none" stroke="{c}" stroke-width="5" {dash} stroke-linecap="round"/>"#
		);
	}
	if running && v.frac > 0.001 {
		let _ = write!(
			s,
			r##"<circle cx="{0}" cy="{1}" r="{2}" fill="{c}" fill-opacity="{3}"/><circle cx="{0}" cy="{1}" r="3.2" fill="#fff"/>"##,
			f1(head.0),
			f1(head.1),
			f1(4.0 + ph * 6.0),
			f1(0.55 * (1.0 - ph))
		);
	}
	s += &label_text(v, 44, MUTED, 96.0, 13.0);
	s += &digits(&txt, 72.0, 82.0, digit_size(&txt, 34.0, 108.0), TEXT, &format!(r#"fill-opacity="{}""#, f1(bl)));
	if v.mode == Mode::Done {
		s += &digits("DONE", 72.0, 110.0, 13.0, RED, "");
	} else if running {
		s += &dots;
	}
	s + &state_badge(v, t, c) + &done_overlay(v, t) + &hold_overlay(v) + "</svg>"
}

pub fn render_key(style: &str, v: &View, t: f64) -> String {
	match style {
		"hourglass" => render_hourglass(v, t),
		"liquid" => render_liquid(v, t),
		"border" => render_border(v, t),
		_ => render_ring(v, t),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn formats_time() {
		assert_eq!(fmt(1800.0), "30:00");
		assert_eq!(fmt(59.2), "01:00");
		assert_eq!(fmt(3600.0), "1:00:00");
		assert_eq!(fmt(-3.0), "00:00");
	}
}
