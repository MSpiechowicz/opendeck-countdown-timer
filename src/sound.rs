//! Synthesised "time is up" chime (no audio files shipped): a rising three-note bell
//! arpeggio, played twice, through a small Schroeder reverb so it is not dry.
//!
//! Samples are kept as f32 and the maths is done in f64, so the WAV comes out the
//! same as the earlier JavaScript version (Float32Array buffers).

use std::f64::consts::PI;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::render::js_round;

const RATE: f64 = 48000.0;

fn add(buf: &mut [f32], i: usize, v: f64) {
	buf[i] = (buf[i] as f64 + v) as f32;
}

fn ting(buf: &mut [f32], at: f64, f: f64, vol: f64) {
	let start = (at * RATE).floor() as usize;
	const PARTIALS: [(f64, f64, f64); 3] = [(1.0, 1.0, 0.9), (2.32, 0.45, 0.5), (4.25, 0.2, 0.25)];
	for i in 0..buf.len().saturating_sub(start) {
		let t = i as f64 / RATE;
		let mut v = 0.0;
		for (mul, amp, dec) in PARTIALS {
			v += (2.0 * PI * f * mul * t).sin() * amp * (-t / dec).exp();
		}
		add(buf, start + i, v * vol * (t / 0.003).min(1.0));
	}
}

fn reverb(dry: &[f32], wet: f64) -> Vec<f32> {
	struct Comb {
		buf: Vec<f32>,
		i: usize,
		lp: f64,
	}
	struct AllPass {
		buf: Vec<f32>,
		i: usize,
	}
	let mut combs: Vec<Comb> = [0.0297, 0.0371, 0.0411, 0.0437]
		.iter()
		.map(|d| Comb { buf: vec![0.0; (d * RATE).floor() as usize], i: 0, lp: 0.0 })
		.collect();
	let mut aps: Vec<AllPass> =
		[0.005, 0.0017].iter().map(|d| AllPass { buf: vec![0.0; (d * RATE).floor() as usize], i: 0 }).collect();
	let mut out = vec![0f32; dry.len()];
	for n in 0..dry.len() {
		let mut s = 0.0;
		for c in combs.iter_mut() {
			let y = c.buf[c.i] as f64;
			c.lp = y * 0.6 + c.lp * 0.4; // damping
			c.buf[c.i] = (dry[n] as f64 + c.lp * 0.74) as f32;
			c.i = (c.i + 1) % c.buf.len();
			s += y;
		}
		s *= 0.25;
		for a in aps.iter_mut() {
			let y = a.buf[a.i] as f64;
			a.buf[a.i] = (s + y * 0.5) as f32;
			a.i = (a.i + 1) % a.buf.len();
			s = y - s * 0.5;
		}
		out[n] = (dry[n] as f64 + s * wet) as f32;
	}
	out
}

fn to_wav(samples: &[f32], peak: f64) -> Vec<u8> {
	let max = samples.iter().fold(0.0f64, |m, &v| m.max((v as f64).abs()));
	let gain = if max > 0.0 { peak / max } else { 1.0 };
	let fade_len = (RATE * 0.05).floor();
	let data_len = samples.len() as u32 * 2;
	let mut w = Vec::with_capacity(44 + data_len as usize);
	w.extend_from_slice(b"RIFF");
	w.extend_from_slice(&(36 + data_len).to_le_bytes());
	w.extend_from_slice(b"WAVEfmt ");
	w.extend_from_slice(&16u32.to_le_bytes());
	w.extend_from_slice(&1u16.to_le_bytes()); // PCM
	w.extend_from_slice(&1u16.to_le_bytes()); // mono
	w.extend_from_slice(&(RATE as u32).to_le_bytes());
	w.extend_from_slice(&(RATE as u32 * 2).to_le_bytes());
	w.extend_from_slice(&2u16.to_le_bytes());
	w.extend_from_slice(&16u16.to_le_bytes());
	w.extend_from_slice(b"data");
	w.extend_from_slice(&data_len.to_le_bytes());
	for (i, &v) in samples.iter().enumerate() {
		let fade = ((samples.len() - i) as f64 / fade_len).min(1.0);
		let s = js_round(v as f64 * gain * fade * 32767.0) as i16;
		w.extend_from_slice(&s.to_le_bytes());
	}
	w
}

pub fn done_wav() -> Vec<u8> {
	let mut b = vec![0f32; (RATE * 2.6).floor() as usize];
	let notes = [1046.5, 1318.5, 1568.0]; // C6 E6 G6
	for (rep, at0) in [(0, 0.0), (1, 0.75)] {
		for (i, f) in notes.iter().enumerate() {
			ting(&mut b, at0 + i as f64 * 0.14, *f, if rep == 1 { 0.26 } else { 0.3 });
		}
	}
	ting(&mut b, 1.55, 2093.0, 0.22); // C7, the final "ding"
	to_wav(&reverb(&b, 0.3), 0.5)
}

fn file() -> PathBuf {
	std::env::temp_dir().join("opendeck-countdowntimer-done.wav")
}

pub fn write_sounds() -> std::io::Result<()> {
	std::fs::write(file(), done_wav())
}

/// Plays the chime through PipeWire, PulseAudio or ALSA, whichever is installed.
/// Never blocks: the player runs in the background and is reaped on its own thread.
pub fn play() {
	let path = file();
	if !path.exists()
		&& let Err(e) = write_sounds()
	{
		log::error!("sound file: {e}");
		return;
	}
	for bin in ["/usr/bin/pw-play", "/usr/bin/paplay", "/usr/bin/aplay"] {
		if !std::path::Path::new(bin).exists() {
			continue;
		}
		let mut cmd = Command::new(bin);
		if bin.ends_with("aplay") {
			cmd.arg("-q");
		}
		// OpenDeck may run from an AppImage whose library overrides break host binaries.
		for var in ["LD_LIBRARY_PATH", "LD_PRELOAD", "GIO_EXTRA_MODULES", "GSETTINGS_SCHEMA_DIR", "GDK_PIXBUF_MODULE_FILE"] {
			cmd.env_remove(var);
		}
		match cmd.arg(&path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
			Ok(mut child) => {
				std::thread::spawn(move || child.wait());
				return;
			}
			Err(e) => log::warn!("{bin}: {e}"),
		}
	}
}
