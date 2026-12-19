//! The world map, live: what stands and moves in the rooms in view, from the websocket channel `roomMap2`.
//!
//! The official client's own map uses this channel when zoomed in. It is small: no objects, only which tiles hold
//! what, per room and tick. A frame is `["roomMap2:<shard>/<room>", {key: [[x, y], …], …}]`, and it holds the whole
//! room each time (not changes), so a room's picture is simply replaced. The keys:
//! `w` walls (constructed), `r` roads, `pb` power banks, `p` portals, `s` sources, `c` controllers, `m` minerals,
//! `k` keeper lairs; every other key is a user id with the tiles of that user's creeps and structures (`2` is the
//! Invader, `3` the Source Keeper on private servers).
//!
//! How many of these channels a server serves on one connection is not documented. Measured 2026-12-19 with the live
//! test (`tests/live_livemap.rs`): shard3 answered all of 441 rooms, the seasonal server all of 150, a local server
//! all of 64; no limit was hit. [`MAX_ROOMS`] still caps what the map asks for, to stay a polite client.
//!
//! Closer still, a few rooms also follow their full channel `room:<shard>/<room>` on the same connection (the one the
//! room view uses): all objects with their type, owner, hits, body parts and store, the first frame whole and later
//! ones as changes. [`slim`] keeps of each object what the map draws, so the UI gets a fraction of it.

use std::collections::{BTreeMap, BTreeSet};

use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::Value;
use tokio::{sync::mpsc, task::JoinHandle};
use tokio_tungstenite::tungstenite::Message;

use crate::{socket, Error, Result};

/// The most rooms followed at once.
pub const MAX_ROOMS: usize = 256;
/// The most rooms followed in full at once.
pub const MAX_DETAIL: usize = 36;

/// Channel name of a room's map: `roomMap2:W1N1` on private servers, `roomMap2:shard3/W1N1` on the MMO.
pub fn map_channel(shard: Option<&str>, room: &str) -> String {
    match shard {
        Some(s) => format!("roomMap2:{s}/{room}"),
        None => format!("roomMap2:{room}"),
    }
}

/// One room's map at one tick: the tiles under each key (see the module's notes).
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RoomMap {
    pub layers: BTreeMap<String, Vec<(u8, u8)>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MapFrame {
    Data { room: String, map: RoomMap },
    /// A frame of a room's full channel: all objects at first, then changes (`null`: gone).
    Room { room: String, data: Value },
    Disconnected { reason: String },
}

/// Parses a `roomMap2` frame (packed or not); other frames give none.
pub fn parse_map_frame(text: &str) -> Option<(String, RoomMap)> {
    let text = socket::unpack(text)?;
    let Ok(Value::Array(frame)) = serde_json::from_str::<Value>(&text) else { return None };
    let channel = frame.first()?.as_str()?.strip_prefix("roomMap2:")?;
    let room = channel.rsplit('/').next().unwrap_or(channel).to_string();
    let mut map = RoomMap::default();
    for (key, cells) in frame.get(1)?.as_object()? {
        let cells: Vec<(u8, u8)> = cells
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|c| {
                        let x = c.get(0)?.as_u64()?;
                        let y = c.get(1)?.as_u64()?;
                        (x < 50 && y < 50).then_some((x as u8, y as u8))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if !cells.is_empty() {
            map.layers.insert(key.clone(), cells);
        }
    }
    Some((room, map))
}

/// The commands that move a connection from following `from` to following `to` (at most `max` of them).
pub fn diff(shard: Option<&str>, from: &BTreeSet<String>, to: &[String], max: usize) -> (BTreeSet<String>, Vec<String>) {
    diff_by(map_channel, shard, from, to, max)
}

fn diff_by(channel: fn(Option<&str>, &str) -> String, shard: Option<&str>, from: &BTreeSet<String>, to: &[String], max: usize) -> (BTreeSet<String>, Vec<String>) {
    let to: BTreeSet<String> = to.iter().take(max).cloned().collect();
    let mut cmds: Vec<String> = from.difference(&to).map(|r| format!("unsubscribe {}", channel(shard, r))).collect();
    cmds.extend(to.difference(from).map(|r| format!("subscribe {}", channel(shard, r))));
    (to, cmds)
}

/// What the map draws of a room object: its type and place, owner, hits, and per type what tells it apart (a creep's
/// body, a store's fill, a controller's level, a source's energy). None for objects without a place.
pub fn slim(o: &Value) -> Option<Value> {
    let mut out = serde_json::Map::new();
    let x = o["x"].as_u64().filter(|&x| x < 50)?;
    let y = o["y"].as_u64().filter(|&y| y < 50)?;
    out.insert("type".into(), o["type"].clone());
    out.insert("x".into(), x.into());
    out.insert("y".into(), y.into());
    for k in ["user", "hits", "hitsMax", "level", "energy", "energyCapacity", "mineralType", "structureType", "depositType", "progress", "progressTotal", "spawning", "name"] {
        if let Some(v) = o.get(k).filter(|v| !v.is_null()) {
            out.insert(k.into(), v.clone());
        }
    }
    if let Some(body) = o["body"].as_array() {
        // Part types only, the dead ones (hits 0) marked by a leading "-".
        let parts: Vec<Value> = body
            .iter()
            .filter_map(|p| {
                let t = p["type"].as_str()?;
                Some(Value::from(if p["hits"].as_u64() == Some(0) { format!("-{t}") } else { t.to_string() }))
            })
            .collect();
        out.insert("body".into(), parts.into());
    }
    if let Some(store) = o["store"].as_object() {
        let used: f64 = store.values().filter_map(Value::as_f64).sum();
        out.insert("stored".into(), used.into());
        let cap = o["storeCapacity"].as_f64().or_else(|| o["storeCapacityResource"].as_object().map(|c| c.values().filter_map(Value::as_f64).sum()));
        if let Some(cap) = cap {
            out.insert("capacity".into(), cap.into());
        }
    }
    Some(Value::Object(out))
}

/// Steers a live map connection; dropping it closes the connection.
pub struct MapControl {
    commands: mpsc::Sender<String>,
    shard: Option<String>,
    rooms: BTreeSet<String>,
    detail: BTreeSet<String>,
    task: JoinHandle<()>,
}

impl Drop for MapControl {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl MapControl {
    /// Follows exactly these rooms (the first [`MAX_ROOMS`]): subscribes the new ones, unsubscribes the rest.
    pub async fn follow(&mut self, rooms: &[String]) -> Result<()> {
        self.follow_up_to(rooms, MAX_ROOMS).await
    }

    /// Follows the first `max` of these rooms (the live test measures the server's limit with it).
    pub async fn follow_up_to(&mut self, rooms: &[String], max: usize) -> Result<()> {
        let (next, cmds) = diff(self.shard.as_deref(), &self.rooms, rooms, max);
        for c in cmds {
            self.commands.send(c).await.map_err(|_| Error::Api("map websocket closed".into()))?;
        }
        self.rooms = next;
        Ok(())
    }

    /// Follows these rooms in full too (the first `max`; [`MAX_DETAIL`] for the map); the others not.
    pub async fn detail(&mut self, rooms: &[String], max: usize) -> Result<()> {
        let (next, cmds) = diff_by(socket::room_channel, self.shard.as_deref(), &self.detail, rooms, max);
        for c in cmds {
            self.commands.send(c).await.map_err(|_| Error::Api("map websocket closed".into()))?;
        }
        self.detail = next;
        Ok(())
    }
}

/// Connects and signs in; follows no room until [`MapControl::follow`].
pub async fn connect(base: &str, token: &str, shard: Option<&str>) -> Result<(MapControl, mpsc::Receiver<MapFrame>)> {
    let mut ws = socket::open(base, token).await?;
    let (tx, rx) = mpsc::channel(256);
    let (ctx, mut crx) = mpsc::channel::<String>(256);
    let task = tokio::spawn(async move {
        let reason = loop {
            tokio::select! {
                cmd = crx.recv() => match cmd {
                    Some(c) => if let Err(e) = ws.send(Message::text(c)).await { break e.to_string() },
                    None => return,
                },
                msg = ws.next() => match msg {
                    Some(Ok(Message::Text(t))) => {
                        let frame = match parse_map_frame(&t) {
                            Some((room, map)) => Some(MapFrame::Data { room, map }),
                            None => socket::parse_room_frame(&t).map(|(room, data)| MapFrame::Room { room, data }),
                        };
                        if let Some(f) = frame {
                            if tx.send(f).await.is_err() {
                                return;
                            }
                        }
                    }
                    Some(Ok(Message::Ping(p))) => { let _ = ws.send(Message::Pong(p)).await; }
                    Some(Ok(Message::Close(c))) => break c.map(|c| c.reason.to_string()).unwrap_or_else(|| "closed".into()),
                    Some(Ok(_)) => {}
                    Some(Err(e)) => break e.to_string(),
                    None => break "closed".into(),
                },
            }
        };
        let _ = tx.send(MapFrame::Disconnected { reason }).await;
    });
    Ok((MapControl { commands: ctx, shard: shard.map(String::from), rooms: BTreeSet::new(), detail: BTreeSet::new(), task }, rx))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels() {
        assert_eq!(map_channel(Some("shard3"), "W1N1"), "roomMap2:shard3/W1N1");
        assert_eq!(map_channel(None, "W1N1"), "roomMap2:W1N1");
    }

    #[test]
    fn frame() {
        let f = r#"["roomMap2:shard3/E2S7",{"w":[[1,2]],"r":[[3,4],[5,6]],"s":[],"5a1b":[[10,11]],"bad":[[60,1],["x",2]]}]"#;
        let (room, map) = parse_map_frame(f).unwrap();
        assert_eq!(room, "E2S7");
        assert_eq!(map.layers["w"], vec![(1, 2)]);
        assert_eq!(map.layers["r"], vec![(3, 4), (5, 6)]);
        assert_eq!(map.layers["5a1b"], vec![(10, 11)]);
        assert!(!map.layers.contains_key("s"), "empty layers are left out");
        assert!(!map.layers.contains_key("bad"), "cells off the room are left out");
        assert_eq!(parse_map_frame(r#"["roomMap2:W1N1",{}]"#).unwrap().0, "W1N1");
        assert!(parse_map_frame(r#"["room:W1N1",{"objects":{}}]"#).is_none());
        assert!(parse_map_frame("time 1795970354620").is_none());
    }

    #[test]
    fn slims_objects() {
        let creep = serde_json::json!({"_id":"a","type":"creep","x":3,"y":4,"user":"u1","hits":900,"hitsMax":1000,
            "body":[{"type":"move","hits":100},{"type":"attack","hits":0,"boost":"UH"}],"store":{"energy":20,"H":5},"storeCapacity":50,
            "memory":{"big":"thing"},"actionLog":{"attack":null}});
        let s = slim(&creep).unwrap();
        assert_eq!(s["body"], serde_json::json!(["move", "-attack"]));
        assert_eq!(s["stored"], 25.0);
        assert_eq!(s["capacity"], 50.0);
        assert_eq!(s["user"], "u1");
        assert!(s.get("memory").is_none() && s.get("_id").is_none() && s.get("actionLog").is_none());
        let ext = serde_json::json!({"type":"extension","x":1,"y":1,"store":{"energy":30},"storeCapacityResource":{"energy":50}});
        assert_eq!(slim(&ext).unwrap()["capacity"], 50.0);
        assert!(slim(&serde_json::json!({"type":"creep"})).is_none(), "no place, nothing to draw");
    }

    #[test]
    fn follows_by_difference() {
        let from: BTreeSet<String> = ["A".into(), "B".into()].into();
        let (now, cmds) = diff(None, &from, &["B".into(), "C".into()], MAX_ROOMS);
        assert_eq!(now, ["B".to_string(), "C".to_string()].into());
        assert_eq!(cmds, vec!["unsubscribe roomMap2:A", "subscribe roomMap2:C"]);
        let many: Vec<String> = (0..300).map(|i| format!("R{i}")).collect();
        let (now, cmds) = diff(Some("s"), &BTreeSet::new(), &many, MAX_ROOMS);
        assert_eq!(now.len(), MAX_ROOMS);
        assert_eq!(cmds.len(), MAX_ROOMS);
    }
}
