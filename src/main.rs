//! CountdownTimer for OpenDeck: an animated countdown on a deck key.
//!   press        start / pause (and, once time is up, back to the start)
//!   hold ~0.8 s  reset (a ring fills while you hold)
//! Four looks, picked per key in the settings panel (see render.rs). Duration, label,
//! look, sound and the running countdown itself are kept in the key's settings, so they
//! survive an OpenDeck restart; a running timer keeps going while its page is hidden.
//!
//! Built on the OpenAction API crate. Frames are SVGs pushed with setImage.

mod render;
mod sound;
mod timer;

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use openaction::{Action, Instance, OpenActionResult, async_trait, run, send_arbitrary_json};
use serde_json::Value;

use timer::{Out, Timer};

const TICK: Duration = Duration::from_millis(100); // ~10 fps

/// context -> Timer. Kept when a key disappears (page switch), so a running timer keeps
/// counting and still rings; it is shown again when the page comes back. Locked only
/// briefly, never across an await.
static TIMERS: LazyLock<Mutex<HashMap<String, Timer>>> = LazyLock::new(Default::default);

fn timers() -> std::sync::MutexGuard<'static, HashMap<String, Timer>> {
	TIMERS.lock().unwrap_or_else(|e| e.into_inner())
}

fn now_ms() -> f64 {
	SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64)
}

/// Sends raw events rather than going through `Instance`: a hidden key has no Instance
/// any more, but its countdown still has to be saved when it runs out.
async fn send(out: Vec<Out>) {
	for o in out {
		match o {
			Out::Event(v) => {
				if let Err(e) = send_arbitrary_json(v).await {
					log::error!("send: {e}");
				}
			}
			Out::PlaySound => sound::play(),
		}
	}
}

fn with_timer(context: &str, f: impl FnOnce(&mut Timer, &mut Vec<Out>)) -> Vec<Out> {
	let mut out = Vec::new();
	if let Some(t) = timers().get_mut(context) {
		f(t, &mut out);
	}
	out
}

struct CountdownTimer;

#[async_trait]
impl Action for CountdownTimer {
	const UUID: &'static str = "io.github.mspiechowicz.countdowntimer.timer";
	type Settings = Value;

	async fn will_appear(&self, instance: &Instance, settings: &Value) -> OpenActionResult<()> {
		let now = now_ms();
		let out = {
			let mut map = timers();
			let t = map.entry(instance.instance_id.clone()).or_insert_with(|| Timer::new(&instance.instance_id, &instance.action_uuid, settings, now));
			t.visible = true;
			t.action = instance.action_uuid.clone();
			let mut out = Vec::new();
			t.save(&mut out);
			t.render(true, now, &mut out);
			out
		};
		// Text lives in the image; keep the OpenDeck title empty so nothing overlaps it.
		instance.set_title(Some(""), Some(0)).await?;
		send(out).await;
		Ok(())
	}

	async fn will_disappear(&self, instance: &Instance, _: &Value) -> OpenActionResult<()> {
		with_timer(&instance.instance_id, |t, _| t.hide());
		Ok(())
	}

	async fn key_down(&self, instance: &Instance, _: &Value) -> OpenActionResult<()> {
		with_timer(&instance.instance_id, |t, _| t.key_down(now_ms()));
		Ok(())
	}

	async fn key_up(&self, instance: &Instance, _: &Value) -> OpenActionResult<()> {
		let now = now_ms();
		send(with_timer(&instance.instance_id, |t, out| {
			t.key_up(now, out);
			t.render(false, now, out);
		}))
		.await;
		Ok(())
	}

	async fn did_receive_settings(&self, instance: &Instance, settings: &Value) -> OpenActionResult<()> {
		// Only the user-facing options; the countdown state is owned by the plugin.
		send(with_timer(&instance.instance_id, |t, out| {
			t.load(settings);
			t.render(false, now_ms(), out);
		}))
		.await;
		Ok(())
	}

	async fn property_inspector_did_appear(&self, instance: &Instance, _: &Value) -> OpenActionResult<()> {
		send(with_timer(&instance.instance_id, |t, out| t.inspector_state(out))).await;
		Ok(())
	}

	async fn send_to_plugin(&self, instance: &Instance, _: &Value, payload: &Value) -> OpenActionResult<()> {
		let now = now_ms();
		let ctx = &instance.instance_id;
		let mut out = Vec::new();
		{
			let mut map = timers();
			if !map.contains_key(ctx) {
				return Ok(());
			}
			match payload["type"].as_str() {
				Some("config") => {
					let t = map.get_mut(ctx).unwrap();
					t.load(payload);
					t.save(&mut out);
				}
				Some("styleAll") => {
					let style = payload["style"].as_str().filter(|s| render::STYLES.contains(s)).map(str::to_string).unwrap_or_else(|| map[ctx].style.clone());
					for t in map.values_mut() {
						t.style = style.clone();
						t.save(&mut out);
						t.render(true, now, &mut out);
					}
				}
				Some("reset") => {
					let t = map.get_mut(ctx).unwrap();
					t.reset(now);
					t.save(&mut out);
				}
				Some("testSound") => out.push(Out::PlaySound),
				_ => {}
			}
			map.get_mut(ctx).unwrap().render(true, now, &mut out);
		}
		send(out).await;
		Ok(())
	}
}

/// Every tick, visible or not: finish countdowns, fire holds, redraw what changed.
async fn tick_loop() {
	let mut timer = tokio::time::interval(TICK);
	timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
	loop {
		timer.tick().await;
		let now = now_ms();
		let mut out = Vec::new();
		for t in timers().values_mut() {
			t.update(now, &mut out);
			t.render(false, now, &mut out);
		}
		send(out).await;
	}
}

struct StderrLog;
impl log::Log for StderrLog {
	fn enabled(&self, m: &log::Metadata) -> bool {
		m.level() <= log::Level::Warn
	}
	fn log(&self, r: &log::Record) {
		if self.enabled(r.metadata()) {
			eprintln!("[countdowntimer] {}: {}", r.level(), r.args());
		}
	}
	fn flush(&self) {}
}

/// Developer commands, used by tools/; OpenDeck never passes these.
fn dev_command(args: &[String]) -> Option<i32> {
	use std::io::{BufRead, Write};
	let out = &mut std::io::stdout().lock();
	match args.get(1).map(String::as_str)? {
		// Reads JSON lines {"style", "view": {mode, remaining, frac, hold, resetFlash, flip, label}, "t"}
		// and prints one SVG per line.
		"--render-key" => {
			for line in std::io::stdin().lock().lines().map_while(Result::ok) {
				let v: Value = serde_json::from_str(&line).unwrap_or_default();
				let w = &v["view"];
				let f = |k: &str| w[k].as_f64().unwrap_or(0.0);
				let view = render::View {
					mode: w["mode"].as_str().and_then(render::Mode::parse).unwrap_or(render::Mode::Ready),
					remaining: f("remaining"),
					frac: f("frac"),
					hold: f("hold"),
					reset_flash: f("resetFlash"),
					flip: f("flip"),
					label: w["label"].as_str().unwrap_or("").into(),
				};
				let svg = render::render_key(v["style"].as_str().unwrap_or(""), &view, v["t"].as_f64().unwrap_or(0.0));
				let _ = writeln!(out, "{svg}");
			}
		}
		"--sound" => {
			let _ = out.write_all(&sound::done_wav());
		}
		_ => return None,
	}
	Some(0)
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
	let args: Vec<String> = std::env::args().collect();
	if let Some(code) = dev_command(&args) {
		std::process::exit(code);
	}
	let _ = log::set_logger(&StderrLog).map(|()| log::set_max_level(log::LevelFilter::Warn));
	if let Err(e) = sound::write_sounds() {
		log::error!("sound file: {e}");
	}
	openaction::register_action(CountdownTimer).await;
	tokio::spawn(tick_loop());
	// OpenDeck owns our lifetime: run() returns when it closes the connection.
	if let Err(e) = run(args).await {
		log::error!("{e}");
		std::process::exit(1);
	}
}
