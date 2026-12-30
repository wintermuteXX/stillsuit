//! Screeps websocket: live console and CPU of the signed-in user.
//!
//! Protocol: connect to `/socket/websocket`, send `auth <token>`, wait for `auth ok`, then
//! `subscribe user:<id>/console` and `user:<id>/cpu`. Data frames are `[channel, data]` JSON, on the MMO
//! often as `gz:` + base64 of gzip.

use std::{io::Read, time::Duration};

use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::Value;
use tokio::{sync::mpsc, task::JoinHandle, time::Instant};
use tokio_tungstenite::tungstenite::Message;

use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum SocketEvent {
    Connected,
    /// `console.log` lines from the user's code.
    Log { shard: Option<String>, lines: Vec<String> },
    /// Results of console expressions.
    Result { shard: Option<String>, lines: Vec<String> },
    /// Runtime errors of the user's code.
    Error { shard: Option<String>, message: String },
    Cpu { shard: Option<String>, cpu: f64, memory: u64 },
    Disconnected { reason: String },
}

pub fn socket_url(base: &str) -> String {
    let base = base.trim_end_matches('/');
    let ws = if let Some(rest) = base.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = base.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        base.to_string()
    };
    format!("{ws}/socket/websocket")
}

/// Unpacks `gz:` frames (base64 of gzip, or of raw zlib on some servers).
pub fn unpack(text: &str) -> Option<String> {
    let Some(b64) = text.strip_prefix("gz:") else { return Some(text.to_string()) };
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    let mut out = String::new();
    if flate2::read::GzDecoder::new(&bytes[..]).read_to_string(&mut out).is_ok() {
        return Some(out);
    }
    out.clear();
    flate2::read::ZlibDecoder::new(&bytes[..]).read_to_string(&mut out).ok()?;
    Some(out)
}

/// Screeps servers HTML-escape console output (`&#x22;` for `"`, `&lt;` for `<`); this undoes it.
pub fn unescape_html(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let decoded = after.find(';').filter(|&end| end <= 10).and_then(|end| {
            let entity = &after[..end];
            let ch = match entity {
                "lt" => Some('<'),
                "gt" => Some('>'),
                "amp" => Some('&'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some('\u{a0}'),
                _ => {
                    let code = if let Some(hex) = entity.strip_prefix("#x").or_else(|| entity.strip_prefix("#X")) {
                        u32::from_str_radix(hex, 16).ok()
                    } else {
                        entity.strip_prefix('#').and_then(|d| d.parse().ok())
                    };
                    code.and_then(char::from_u32)
                }
            };
            ch.map(|c| (c, end))
        });
        match decoded {
            Some((c, end)) => {
                out.push(c);
                rest = &after[end + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| a.iter().map(|x| unescape_html(&x.as_str().map(String::from).unwrap_or_else(|| x.to_string()))).collect())
        .unwrap_or_default()
}

/// Turns one data frame into events. Non-data frames (`time`, `protocol`, `auth ok`) give none.
pub fn parse_frame(text: &str) -> Vec<SocketEvent> {
    let Some(text) = unpack(text) else { return vec![] };
    let Ok(Value::Array(frame)) = serde_json::from_str::<Value>(&text) else { return vec![] };
    let (Some(channel), Some(data)) = (frame.first().and_then(Value::as_str), frame.get(1)) else { return vec![] };
    let shard = data["shard"].as_str().map(String::from);
    let mut out = Vec::new();
    if channel.ends_with("/console") {
        let log = strings(&data["messages"]["log"]);
        let results = strings(&data["messages"]["results"]);
        if !log.is_empty() {
            out.push(SocketEvent::Log { shard: shard.clone(), lines: log });
        }
        if !results.is_empty() {
            out.push(SocketEvent::Result { shard: shard.clone(), lines: results });
        }
        if let Some(e) = data["error"].as_str() {
            out.push(SocketEvent::Error { shard, message: unescape_html(e) });
        }
    } else if channel.ends_with("/cpu") {
        if let Some(cpu) = data["cpu"].as_f64() {
            out.push(SocketEvent::Cpu { shard, cpu, memory: data["memory"].as_u64().unwrap_or(0) });
        }
    }
    out
}

/// A running subscription. Dropping it closes the connection.
pub struct ConsoleStream {
    pub events: mpsc::Receiver<SocketEvent>,
    task: JoinHandle<()>,
}

impl Drop for ConsoleStream {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Connects, signs in and subscribes to the user's console and CPU channels.
pub async fn connect(base: &str, token: &str, user_id: &str) -> Result<ConsoleStream> {
    let url = socket_url(base);
    let mut ws = open(base, token).await?;
    let ws_err = |e: tokio_tungstenite::tungstenite::Error| Error::Http { url: url.clone(), message: e.to_string() };
    for channel in ["console", "cpu"] {
        ws.send(Message::text(format!("subscribe user:{user_id}/{channel}"))).await.map_err(ws_err)?;
    }

    let (tx, rx) = mpsc::channel(256);
    let task = tokio::spawn(async move {
        let _ = tx.send(SocketEvent::Connected).await;
        if let Some(reason) = pump(&mut ws, None, &tx, QUIET, parse_frame).await {
            let _ = tx.send(SocketEvent::Disconnected { reason }).await;
        }
    });
    Ok(ConsoleStream { events: rx, task })
}

pub(crate) type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// After this long without a word from the server it is asked for a sign of life; after as long again the connection
/// counts as dead. A connection cut without a goodbye (standby, a changed network) looks open otherwise, for good.
pub const QUIET: Duration = Duration::from_secs(30);

/// Runs a connection: hands what `parse` makes of the server's text to `tx` and sends `commands`, until it ends.
/// Returns why it ended, or None when nobody listens (or steers) any more.
pub(crate) async fn pump<T, I: IntoIterator<Item = T>>(
    ws: &mut Ws,
    mut commands: Option<mpsc::Receiver<String>>,
    tx: &mpsc::Sender<T>,
    quiet: Duration,
    parse: impl Fn(&str) -> I,
) -> Option<String> {
    let mut heard = Instant::now();
    let mut asked = false;
    loop {
        let limit = if asked { quiet * 2 } else { quiet };
        let msg = tokio::select! {
            cmd = async { match &mut commands { Some(c) => c.recv().await, None => std::future::pending().await } } => {
                if let Err(e) = ws.send(Message::text(cmd?)).await {
                    return Some(e.to_string());
                }
                continue;
            }
            msg = ws.next() => msg,
            _ = tokio::time::sleep_until(heard + limit) => {
                if asked {
                    return Some(format!("no sign of life from the server for {} s", limit.as_secs()));
                }
                asked = true;
                if let Err(e) = ws.send(Message::Ping(Default::default())).await {
                    return Some(e.to_string());
                }
                continue;
            }
        };
        // Anything counts, also the answer to the ping.
        (heard, asked) = (Instant::now(), false);
        match msg {
            Some(Ok(Message::Text(t))) => {
                for x in parse(&t) {
                    tx.send(x).await.ok()?;
                }
                // Waiting for the receiver is not the server's silence.
                heard = Instant::now();
            }
            Some(Ok(Message::Ping(p))) => {
                let _ = ws.send(Message::Pong(p)).await;
            }
            Some(Ok(Message::Close(c))) => return Some(c.map(|c| c.reason.to_string()).unwrap_or_else(|| "closed".into())),
            Some(Ok(_)) => {}
            Some(Err(e)) => return Some(e.to_string()),
            None => return Some("closed".into()),
        }
    }
}

/// How long a server may take to accept the websocket. Without a limit a server that takes the connection but never
/// answers (the seasonal server, 2026-12-18, while its HTTP API answered) kept the console at "connecting" and the
/// room view on the last room of the profile before, for good.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// Connects and signs in.
pub(crate) async fn open(base: &str, token: &str) -> Result<Ws> {
    open_within(base, token, CONNECT_TIMEOUT).await
}

async fn open_within(base: &str, token: &str, limit: Duration) -> Result<Ws> {
    let url = socket_url(base);
    let (mut ws, _) = tokio::time::timeout(limit, tokio_tungstenite::connect_async(&url))
        .await
        .map_err(|_| Error::Api(format!("websocket: the server did not answer within {} s", limit.as_secs_f32())))?
        .map_err(|e| Error::Http { url: url.clone(), message: e.to_string() })?;
    let ws_err = |e: tokio_tungstenite::tungstenite::Error| Error::Http { url: url.clone(), message: e.to_string() };

    ws.send(Message::text(format!("auth {token}"))).await.map_err(ws_err)?;
    // Wait for the auth answer; the server sends `time`/`protocol` lines first.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let msg = tokio::time::timeout_at(deadline, ws.next())
            .await
            .map_err(|_| Error::Api("websocket: no auth answer".into()))?;
        match msg {
            Some(Ok(Message::Text(t))) if t.starts_with("auth ok") => break,
            Some(Ok(Message::Text(t))) if t.starts_with("auth failed") => {
                return Err(Error::Api("websocket: auth failed".into()))
            }
            Some(Ok(_)) => continue,
            Some(Err(e)) => return Err(ws_err(e)),
            None => return Err(Error::Api("websocket closed during auth".into())),
        }
    }
    Ok(ws)
}

/// Channel name of a room: `room:W1N1` on private servers, `room:shard3/W1N1` on the MMO.
pub fn room_channel(shard: Option<&str>, room: &str) -> String {
    match shard {
        Some(s) => format!("room:{s}/{room}"),
        None => format!("room:{room}"),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum RoomFrame {
    /// Data for a room: the first frame after subscribing has all objects, later ones only changes.
    Data { room: String, data: Value },
    Disconnected { reason: String },
}

/// Parses a room channel frame (after `unpack`).
pub fn parse_room_frame(text: &str) -> Option<(String, Value)> {
    let text = unpack(text)?;
    let Ok(Value::Array(mut frame)) = serde_json::from_str::<Value>(&text) else { return None };
    if frame.len() < 2 {
        return None;
    }
    let channel = frame[0].as_str()?.strip_prefix("room:")?.to_string();
    let room = channel.rsplit('/').next().unwrap_or(&channel).to_string();
    Some((room, frame.swap_remove(1)))
}

/// A websocket that follows one room at a time; [`RoomStream::watch`] switches the room.
pub struct RoomStream {
    pub frames: mpsc::Receiver<RoomFrame>,
    commands: mpsc::Sender<String>,
    shard: Option<String>,
    current: Option<String>,
    task: JoinHandle<()>,
}

impl Drop for RoomStream {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl RoomStream {
    /// Unsubscribes the previous room and subscribes `room`.
    pub async fn watch(&mut self, room: &str) -> Result<()> {
        if let Some(old) = self.current.take() {
            let _ = self.commands.send(format!("unsubscribe {}", room_channel(self.shard.as_deref(), &old))).await;
        }
        self.commands
            .send(format!("subscribe {}", room_channel(self.shard.as_deref(), room)))
            .await
            .map_err(|_| Error::Api("room websocket closed".into()))?;
        self.current = Some(room.to_string());
        Ok(())
    }
}

pub async fn connect_rooms(base: &str, token: &str, shard: Option<&str>) -> Result<RoomStream> {
    let mut ws = open(base, token).await?;
    let (tx, rx) = mpsc::channel(64);
    let (ctx, crx) = mpsc::channel::<String>(16);
    let task = tokio::spawn(async move {
        let frames = |t: &str| parse_room_frame(t).map(|(room, data)| RoomFrame::Data { room, data });
        if let Some(reason) = pump(&mut ws, Some(crx), &tx, QUIET, frames).await {
            let _ = tx.send(RoomFrame::Disconnected { reason }).await;
        }
    });
    Ok(RoomStream { frames: rx, commands: ctx, shard: shard.map(String::from), current: None, task })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn urls() {
        assert_eq!(socket_url("http://127.0.0.1:21025"), "ws://127.0.0.1:21025/socket/websocket");
        assert_eq!(socket_url("https://screeps.com/"), "wss://screeps.com/socket/websocket");
        assert_eq!(socket_url("https://screeps.com/season"), "wss://screeps.com/season/socket/websocket");
    }

    #[test]
    fn console_frame() {
        let f = r#"["user:abc/console",{"messages":{"log":["hello","<b>x</b>"],"results":["42"]},"shard":"shard3"}]"#;
        let ev = parse_frame(f);
        assert_eq!(ev.len(), 2);
        assert_eq!(ev[0], SocketEvent::Log { shard: Some("shard3".into()), lines: vec!["hello".into(), "<b>x</b>".into()] });
        assert_eq!(ev[1], SocketEvent::Result { shard: Some("shard3".into()), lines: vec!["42".into()] });
        let err = parse_frame(r#"["user:abc/console",{"error":"TypeError: x is undefined"}]"#);
        assert!(matches!(&err[0], SocketEvent::Error { message, .. } if message.starts_with("TypeError")));
    }

    #[test]
    fn escaped_console_output() {
        // As the private server sends it since 2026.
        let f = r#"["user:abc/console",{"messages":{"log":["@stillsuit {&#x22;type&#x22;:&#x22;stats&#x22;,&#x22;bucket&#x22;:10000}"]},"error":"Error: x\n    at exports.evalCode (&lt;runtime>:15381:76)"}]"#;
        let ev = parse_frame(f);
        assert_eq!(ev[0], SocketEvent::Log { shard: None, lines: vec![r#"@stillsuit {"type":"stats","bucket":10000}"#.into()] });
        assert!(matches!(&ev[1], SocketEvent::Error { message, .. } if message.contains("(<runtime>:")));
        assert_eq!(unescape_html("a &amp; b &#39;c&#39; &unknown; & &#x1F600;"), "a & b 'c' &unknown; & 😀");
    }

    #[test]
    fn cpu_and_noise() {
        assert_eq!(
            parse_frame(r#"["user:abc/cpu",{"cpu":12.5,"memory":2048}]"#),
            vec![SocketEvent::Cpu { shard: None, cpu: 12.5, memory: 2048 }]
        );
        assert!(parse_frame("time 1795970354620").is_empty());
        assert!(parse_frame("protocol 14").is_empty());
        assert!(parse_frame(r#"["room:W1N1",{"objects":{}}]"#).is_empty());
    }

    #[test]
    fn gzip_frame() {
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(br#"["user:abc/cpu",{"cpu":3,"memory":1}]"#).unwrap();
        let b64 = base64::engine::general_purpose::STANDARD.encode(gz.finish().unwrap());
        assert_eq!(parse_frame(&format!("gz:{b64}")), vec![SocketEvent::Cpu { shard: None, cpu: 3.0, memory: 1 }]);
        assert_eq!(unpack("gz:H4sIAAAAAAAAA6uuBQBDv6ajAgAAAA==").as_deref(), Some("{}"));
    }

    /// A signed-in connection to a server that answers pings (`alive`) or, as after a cut line, nothing any more.
    async fn quiet_server(alive: bool) -> (Ws, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            let (conn, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(conn).await.unwrap();
            ws.next().await;
            ws.send(Message::text("auth ok x")).await.unwrap();
            if alive {
                // Reading answers the pings.
                while ws.next().await.is_some_and(|m| m.is_ok()) {}
            } else {
                tokio::time::sleep(Duration::from_secs(30)).await;
            }
        });
        (open(&format!("http://{addr}"), "t").await.unwrap(), task)
    }

    #[tokio::test]
    async fn a_dead_connection_ends_and_a_quiet_one_stays() {
        let quiet = Duration::from_millis(100);
        let (tx, _rx) = mpsc::channel(4);
        let (mut dead, server) = quiet_server(false).await;
        let why = tokio::time::timeout(Duration::from_secs(5), pump(&mut dead, None, &tx, quiet, parse_frame)).await.expect("ends by itself");
        assert!(why.unwrap().contains("no sign of life"));
        server.abort();
        let (mut calm, server) = quiet_server(true).await;
        let r = tokio::time::timeout(quiet * 10, pump(&mut calm, None, &tx, quiet, parse_frame)).await;
        assert!(r.is_err(), "still open: {r:?}");
        server.abort();
    }

    /// A server that takes the connection and then says nothing (the seasonal server, 2026-12-18) must not keep the
    /// caller waiting for good.
    #[tokio::test]
    async fn silent_server_gives_up() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let hold = tokio::spawn(async move {
            let (_conn, _) = listener.accept().await.unwrap();
            tokio::time::sleep(Duration::from_secs(30)).await;
        });
        let t = Instant::now();
        let Err(err) = open_within(&format!("http://{addr}"), "token", Duration::from_millis(300)).await else { panic!("an error") };
        assert!(t.elapsed() < Duration::from_secs(3), "gave up in time");
        assert!(err.to_string().contains("did not answer"), "{err}");
        hold.abort();
    }

    /// Whether real servers answer the question after silence; one that did not would be left every minute.
    /// Signs nobody in. `STILLSUIT_LIVE_URLS=https://screeps.com,… cargo test -p stillsuit-core --lib servers_answer -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "talks to the servers in STILLSUIT_LIVE_URLS"]
    async fn servers_answer_a_ping() {
        let urls = std::env::var("STILLSUIT_LIVE_URLS").expect("STILLSUIT_LIVE_URLS: servers, separated by commas");
        for base in urls.split(',') {
            let (mut ws, _) = tokio::time::timeout(CONNECT_TIMEOUT, tokio_tungstenite::connect_async(socket_url(base))).await.unwrap().unwrap();
            for _ in 0..3 {
                ws.send(Message::Ping(Default::default())).await.unwrap();
                let pong = async { while !matches!(ws.next().await.unwrap().unwrap(), Message::Pong(_)) {} };
                tokio::time::timeout(Duration::from_secs(10), pong).await.unwrap_or_else(|_| panic!("{base}: no answer to a ping"));
            }
            println!("{base}: answers pings");
        }
    }
}
