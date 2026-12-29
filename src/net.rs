use std::net::TcpStream;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};
use serde_json::{json, Value};
use tungstenite::{stream::MaybeTlsStream, Message, WebSocket};

type Ws = WebSocket<MaybeTlsStream<TcpStream>>;

pub fn run(url: String, key: String, room: String, out: Receiver<Value>, inc: Sender<Result<Value, String>>) {
    loop {
        match session(&url, &key, &room, &out, &inc) {
            Ok(()) => return, // app closed
            Err(e) => {
                if inc.send(Err(e)).is_err() { return; }
                std::thread::sleep(Duration::from_secs(3));
            }
        }
    }
}

fn send(ws: &mut Ws, v: Value) -> Result<(), String> {
    ws.send(Message::text(v.to_string())).map_err(|e| e.to_string())
}

fn session(url: &str, key: &str, room: &str, out: &Receiver<Value>, inc: &Sender<Result<Value, String>>) -> Result<(), String> {
    let host = url.trim().trim_start_matches("https://").trim_end_matches('/');
    let full = format!("wss://{host}/realtime/v1/websocket?apikey={key}&vsn=1.0.0");
    let (mut ws, _) = tungstenite::connect(full).map_err(|e| e.to_string())?;
    // short read timeout so one thread can both read and write
    if let MaybeTlsStream::NativeTls(s) = ws.get_ref() {
        s.get_ref().set_read_timeout(Some(Duration::from_millis(100))).map_err(|e| e.to_string())?;
    }
    let topic = format!("realtime:duckroom-{room}");
    send(&mut ws, json!({"topic": topic, "event": "phx_join", "ref": "1", "join_ref": "1",
        "payload": {"config": {"broadcast": {"self": false}, "private": false}}}))?;

    let mut beat = Instant::now();
    loop {
        loop {
            match out.try_recv() {
                Ok(p) => send(&mut ws, json!({"topic": topic, "event": "broadcast", "ref": "2", "join_ref": "1",
                    "payload": {"type": "broadcast", "event": "duck", "payload": p}}))?,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Ok(()),
            }
        }
        if beat.elapsed() > Duration::from_secs(25) {
            send(&mut ws, json!({"topic": "phoenix", "event": "heartbeat", "payload": {}, "ref": "3"}))?;
            beat = Instant::now();
        }
        match ws.read() {
            Ok(Message::Text(t)) => {
                let v: Value = serde_json::from_str(t.as_str()).unwrap_or_default();
                if v["event"] == "broadcast" {
                    if inc.send(Ok(v["payload"]["payload"].clone())).is_err() { return Ok(()); }
                } else if v["event"] == "phx_reply" && v["payload"]["status"] == "error" {
                    return Err(format!("Supabase refused: {}", v["payload"]["response"]));
                }
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
}
