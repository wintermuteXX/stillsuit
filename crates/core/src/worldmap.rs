//! The world map: who owns which room, novice and respawn zones, signs; and the terrain pictures.
//! - `POST /api/game/map-stats {rooms, statName: "owner0", shard}` answers per room `status` ("normal", "out of
//!   borders"), `own {user, level}` (level 0: reserved), `novice` / `respawnArea` (unix ms until the zone ends),
//!   `sign {user, text, time}`, `isPowerEnabled`, and `users {id: {username}}`. The MMO allows 60 of these an hour but
//!   400 rooms in one, so the map asks in blocks of 20 × 20 rooms and keeps each block 15 minutes.
//! - Terrain: the official server's map pictures, `https://d3os7yery2usni.cloudfront.net/map/<shard>/<room>.png`
//!   (150 × 150, unchanged since 2018); kept on disk once fetched.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::Serialize;
use serde_json::{json, Value};

use crate::{
    paths,
    rooms::{self, RoomXY},
    session::Session,
    Error, Result,
};

pub const BLOCK: i32 = 20;
pub const KEEP: Duration = Duration::from_secs(15 * 60);
const CDN: &str = "https://d3os7yery2usni.cloudfront.net/map";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MapRoom {
    pub room: String,
    /// False outside the world's borders.
    pub exists: bool,
    pub owner: Option<String>,
    /// Controller level; 0 when reserved.
    pub level: Option<u32>,
    pub novice: bool,
    pub respawn: bool,
    /// Unix ms when the novice or respawn zone ends.
    pub zone_until: Option<i64>,
    pub sign: Option<String>,
    pub sign_by: Option<String>,
    pub power_enabled: bool,
}

/// The block a room lies in (blocks of `BLOCK` rooms, aligned so that each holds whole sectors).
pub fn block_of(p: RoomXY) -> (i32, i32) {
    (p.x.div_euclid(BLOCK), p.y.div_euclid(BLOCK))
}

/// The rooms of a block, row by row.
pub fn block_rooms(bx: i32, by: i32) -> Vec<String> {
    let mut out = Vec::with_capacity((BLOCK * BLOCK) as usize);
    for y in by * BLOCK..(by + 1) * BLOCK {
        for x in bx * BLOCK..(bx + 1) * BLOCK {
            out.push(rooms::name(RoomXY { x, y }));
        }
    }
    out
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// The rooms of a `map-stats` answer; `now` in unix ms decides whether a zone still holds.
pub fn parse(v: &Value, rooms: &[String], now: i64) -> Vec<MapRoom> {
    let user = |id: Option<&str>| id.and_then(|u| v["users"][u]["username"].as_str()).map(String::from);
    rooms
        .iter()
        .map(|r| {
            let st = &v["stats"][r];
            let until = |k: &str| st[k].as_f64().map(|t| t as i64).filter(|t| *t > now);
            let novice = until("novice");
            let respawn = until("respawnArea");
            let text = st["sign"]["text"].as_str().filter(|t| !t.is_empty()).map(String::from);
            MapRoom {
                room: r.clone(),
                exists: st.is_object() && st["status"].as_str() != Some("out of borders"),
                owner: user(st["own"]["user"].as_str()),
                level: st["own"]["level"].as_u64().map(|l| l as u32),
                novice: novice.is_some(),
                respawn: respawn.is_some(),
                zone_until: novice.or(respawn),
                sign_by: text.as_ref().and_then(|_| user(st["sign"]["user"].as_str())),
                sign: text,
                power_enabled: st["isPowerEnabled"].as_bool().unwrap_or(false),
            }
        })
        .collect()
}

type Blocks = Mutex<HashMap<String, (Instant, Vec<MapRoom>)>>;

fn cache() -> &'static Blocks {
    static C: OnceLock<Blocks> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// One block of the map; `fresh` asks again unless the last answer is under 2 minutes old.
pub async fn block(s: &Session, bx: i32, by: i32, fresh: bool) -> Result<Vec<MapRoom>> {
    if !(-10..10).contains(&bx) || !(-10..10).contains(&by) {
        return Err(Error::Profile(format!("no such map block {bx},{by}")));
    }
    let key = format!("{}|{}|{bx}|{by}", s.api.base(), s.shard.as_deref().unwrap_or(""));
    if let Some((at, rooms)) = cache().lock().unwrap().get(&key) {
        let age = at.elapsed();
        if age < KEEP && (!fresh || age < Duration::from_secs(120)) {
            return Ok(rooms.clone());
        }
    }
    let names = block_rooms(bx, by);
    let mut body = json!({ "rooms": names, "statName": "owner0" });
    if let Some(sh) = &s.shard {
        body["shard"] = json!(sh);
    }
    let v = s.post("/api/game/map-stats", &body).await?;
    let out = parse(&v, &names, now_ms());
    cache().lock().unwrap().insert(key, (Instant::now(), out.clone()));
    Ok(out)
}

/// A shard name that may go into a path or URL.
pub fn valid_shard(s: &str) -> bool {
    !s.is_empty() && s.len() <= 20 && s.chars().all(|c| c.is_ascii_alphanumeric())
}

fn terrain_file(shard: &str, room: &str) -> PathBuf {
    paths::data_dir().join("map").join(shard).join(format!("{room}.png"))
}

/// The official map picture of a room (MMO), from the disk cache or fetched once.
pub async fn terrain_png(shard: &str, room: &str) -> Result<Vec<u8>> {
    if !valid_shard(shard) || !crate::profile::valid_room_name(room) {
        return Err(Error::Profile(format!("no map picture for {shard}/{room}")));
    }
    let file = terrain_file(shard, room);
    if let Ok(b) = std::fs::read(&file) {
        return Ok(b);
    }
    let url = format!("{CDN}/{shard}/{room}.png");
    let res = reqwest::Client::new().get(&url).timeout(Duration::from_secs(20)).send().await.map_err(|e| Error::Http { url: url.clone(), message: e.to_string() })?;
    if !res.status().is_success() {
        return Err(Error::Http { url, message: res.status().to_string() });
    }
    let bytes = res.bytes().await.map_err(|e| Error::Http { url: url.clone(), message: e.to_string() })?.to_vec();
    if !bytes.starts_with(b"\x89PNG") {
        return Err(Error::Http { url, message: "not a PNG".into() });
    }
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(&file, &bytes);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks() {
        let p = rooms::parse("W1N1").unwrap();
        assert_eq!(block_of(p), (-1, -1));
        assert_eq!(block_of(rooms::parse("E0S0").unwrap()), (0, 0));
        assert_eq!(block_of(rooms::parse("E19S19").unwrap()), (0, 0));
        assert_eq!(block_of(rooms::parse("E20S0").unwrap()), (1, 0));
        let b = block_rooms(-1, -1);
        assert_eq!(b.len(), 400);
        assert_eq!(b.first().unwrap(), "W19N19");
        assert_eq!(b.last().unwrap(), "W0N0");
    }

    #[test]
    fn parses_map_stats() {
        let v = json!({"ok": 1,
            "stats": {
                "W1N1": {"status": "normal", "own": {"user": "u1", "level": 8}, "sign": {"user": "u2", "text": "hi", "time": 1}, "isPowerEnabled": true},
                "W2N1": {"status": "normal", "own": {"user": "u2", "level": 0}, "novice": 2_000, "respawnArea": 10},
                "W3N1": {"status": "out of borders"}
            },
            "users": {"u1": {"username": "Alpha"}, "u2": {"username": "Beta"}}});
        let names: Vec<String> = ["W1N1", "W2N1", "W3N1", "W4N1"].iter().map(|s| s.to_string()).collect();
        let r = parse(&v, &names, 1_000);
        assert_eq!(r[0].owner.as_deref(), Some("Alpha"));
        assert_eq!(r[0].level, Some(8));
        assert_eq!((r[0].sign.as_deref(), r[0].sign_by.as_deref()), (Some("hi"), Some("Beta")));
        assert!(r[0].power_enabled);
        assert_eq!(r[1].level, Some(0), "reserved");
        assert!(r[1].novice && !r[1].respawn, "the respawn zone ended at 10");
        assert_eq!(r[1].zone_until, Some(2_000));
        assert!(!r[2].exists, "out of borders");
        assert!(!r[3].exists, "missing from the answer");
    }

    #[test]
    fn shard_names() {
        assert!(valid_shard("shard3") && !valid_shard("../x") && !valid_shard(""));
    }
}
