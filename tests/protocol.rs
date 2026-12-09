//! Plays OpenDeck: a local WebSocket server starts the real plugin binary with the
//! usual CLI flags and checks what it sends back for each event of the OpenAction API.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio_tungstenite::{WebSocketStream, accept_async, tungstenite::Message};

type Ws = WebSocketStream<tokio::net::TcpStream>;
const ACTION: &str = "io.github.mspiechowicz.countdowntimer.timer";

async fn recv(ws: &mut Ws) -> Value {
	loop {
		let msg = tokio::time::timeout(Duration::from_secs(5), ws.next()).await.expect("plugin went quiet").unwrap().unwrap();
		if let Message::Text(t) = msg {
			let v: Value = serde_json::from_str(&t).unwrap();
			if std::env::var_os("TRACE").is_some() && v["event"] != "setImage" {
				eprintln!("<- {v}");
			}
			return v;
		}
	}
}

/// The next message with this event and context, skipping everything else.
async fn expect(ws: &mut Ws, event: &str, ctx: &str) -> Value {
	loop {
		let m = recv(ws).await;
		if m["event"] == event && m["context"] == ctx {
			return m;
		}
	}
}

async fn send(ws: &mut Ws, v: Value) {
	ws.send(Message::Text(v.to_string().into())).await.unwrap();
}

fn ev(event: &str, ctx: &str, settings: Value) -> Value {
	json!({ "event": event, "action": ACTION, "context": ctx, "device": "dev",
		"payload": { "settings": settings, "controller": "Keypad", "state": 0, "isInMultiAction": false } })
}

fn to_plugin(ctx: &str, payload: Value) -> Value {
	json!({ "event": "sendToPlugin", "action": ACTION, "context": ctx, "payload": payload })
}

fn now_ms() -> u64 {
	std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64
}

#[tokio::test]
async fn talks_openaction() {
	let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let port = listener.local_addr().unwrap().port().to_string();
	let info = json!({ "application": { "platform": "linux", "version": "test" }, "plugin": { "uuid": "x", "version": "0" }, "devices": [] });
	let mut child = tokio::process::Command::new(env!("CARGO_BIN_EXE_countdowntimer"))
		.args(["-port", &port, "-pluginUUID", "io.github.mspiechowicz.countdowntimer", "-registerEvent", "registerPlugin", "-info"])
		.arg(info.to_string())
		.kill_on_drop(true)
		.spawn()
		.unwrap();
	let (stream, _) = tokio::time::timeout(Duration::from_secs(5), listener.accept()).await.unwrap().unwrap();
	let mut ws = accept_async(stream).await.unwrap();
	assert_eq!(recv(&mut ws).await["event"], "registerPlugin");

	// A new key: empty title, defaults saved, first frame.
	send(&mut ws, ev("willAppear", "a", json!({ "sound": false }))).await;
	assert_eq!(expect(&mut ws, "setTitle", "a").await["payload"]["title"], "");
	let saved = expect(&mut ws, "setSettings", "a").await["payload"].clone();
	assert_eq!(saved, json!({ "style": "ring", "label": "", "duration": 1800, "sound": false,
		"state": { "mode": "ready", "remaining": 1800, "endAt": 0 } }));
	assert!(expect(&mut ws, "setImage", "a").await["payload"]["image"].as_str().unwrap().starts_with("data:image/svg+xml;base64,"));

	// The settings panel gets the state; a new config is saved and shows at once.
	send(&mut ws, json!({ "event": "propertyInspectorDidAppear", "action": ACTION, "context": "a", "device": "dev" })).await;
	let pi = expect(&mut ws, "sendToPropertyInspector", "a").await;
	assert_eq!((pi["payload"]["type"].clone(), pi["payload"]["settings"]["duration"].clone()), (json!("state"), json!(1800)));
	send(&mut ws, to_plugin("a", json!({ "type": "config", "style": "border", "label": " Tea ", "duration": 2, "sound": false }))).await;
	let s = expect(&mut ws, "setSettings", "a").await["payload"].clone();
	assert_eq!((s["style"].as_str(), s["label"].as_str(), s["state"]["remaining"].as_i64()), (Some("border"), Some("Tea"), Some(2)));

	// Short press starts it; it runs out after 2 s.
	send(&mut ws, ev("keyDown", "a", json!({}))).await;
	send(&mut ws, ev("keyUp", "a", json!({}))).await;
	let s = expect(&mut ws, "setSettings", "a").await["payload"].clone();
	assert_eq!(s["state"]["mode"], "running");
	let end = s["state"]["endAt"].as_u64().unwrap();
	assert!(end.abs_diff(now_ms() + 2000) < 500, "endAt {end}");
	assert_eq!(expect(&mut ws, "setSettings", "a").await["payload"]["state"]["mode"], "done");

	// Holding resets it, and the key-up after the hold does not start it again.
	send(&mut ws, ev("keyDown", "a", json!({}))).await;
	assert_eq!(expect(&mut ws, "setSettings", "a").await["payload"]["state"], json!({ "mode": "ready", "remaining": 2, "endAt": 0 }));
	send(&mut ws, ev("keyUp", "a", json!({}))).await;

	// A hidden key keeps counting and still saves "done"; it gets no frames meanwhile.
	send(&mut ws, ev("keyDown", "a", json!({}))).await;
	send(&mut ws, ev("keyUp", "a", json!({}))).await;
	assert_eq!(expect(&mut ws, "setSettings", "a").await["payload"]["state"]["mode"], "running");
	send(&mut ws, ev("willDisappear", "a", json!({}))).await;
	// Frames already on the way may still arrive in the first moments.
	let quiet_from = tokio::time::Instant::now() + Duration::from_millis(300);
	loop {
		let m = recv(&mut ws).await;
		if m["event"] == "setImage" {
			assert!(tokio::time::Instant::now() < quiet_from, "frame for a hidden key");
			continue;
		}
		if m["event"] == "setSettings" {
			assert_eq!(m["payload"]["state"]["mode"], "done");
			break;
		}
	}
	// Back on the page: same timer, still done.
	send(&mut ws, ev("willAppear", "a", json!({}))).await;
	assert_eq!(expect(&mut ws, "setSettings", "a").await["payload"]["state"]["mode"], "done");

	// After an OpenDeck restart: a countdown that ended meanwhile shows done, one still
	// running carries on.
	let past = json!({ "duration": 60, "sound": false, "state": { "mode": "running", "remaining": 60, "endAt": now_ms() - 1000 } });
	send(&mut ws, ev("willAppear", "b", past)).await;
	assert_eq!(expect(&mut ws, "setSettings", "b").await["payload"]["state"]["mode"], "done");
	let end = now_ms() + 30_000;
	send(&mut ws, ev("willAppear", "c", json!({ "duration": 60, "state": { "mode": "running", "remaining": 60, "endAt": end } }))).await;
	let s = expect(&mut ws, "setSettings", "c").await["payload"]["state"].clone();
	assert_eq!((s["mode"].as_str(), s["endAt"].as_u64()), (Some("running"), Some(end)));

	// "Apply look to all keys" and the reset button.
	send(&mut ws, to_plugin("b", json!({ "type": "styleAll", "style": "hourglass" }))).await;
	let mut styled = std::collections::BTreeSet::new();
	while styled.len() < 3 {
		let m = recv(&mut ws).await;
		if m["event"] == "setSettings" {
			assert_eq!(m["payload"]["style"], "hourglass");
			styled.insert(m["context"].as_str().unwrap().to_string());
		}
	}
	send(&mut ws, to_plugin("c", json!({ "type": "reset" }))).await;
	assert_eq!(expect(&mut ws, "setSettings", "c").await["payload"]["state"], json!({ "mode": "ready", "remaining": 60, "endAt": 0 }));

	drop(ws);
	let status = tokio::time::timeout(Duration::from_secs(3), child.wait()).await.expect("plugin did not exit").unwrap();
	assert!(status.success());
}
