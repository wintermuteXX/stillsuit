//! The Empire tab: a summary of each of the player's rooms (level, energy, storage, threats, warnings), from the
//! server's own-rooms list (`/api/user/rooms`: `{shards: {shard3: [...]}}` on the MMO, `{rooms: [...]}` on private
//! servers), the game time and each room's objects.

use serde::Serialize;
use serde_json::Value;

use crate::{paths, session::Session, Result};

/// Control points from one level to the next (CONTROLLER_LEVELS).
/// Points a controller needs for the next level, by level.
const LEVEL_POINTS: [f64; 8] = [0.0, 200.0, 45_000.0, 135_000.0, 405_000.0, 1_215_000.0, 3_645_000.0, 10_935_000.0];
/// Warn when the controller would downgrade within this many ticks.
pub const DOWNGRADE_WARN: i64 = 5_000;
const INVADER: &str = "2";
const KEEPER: &str = "3";

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RoomSummary {
    pub room: String,
    pub level: u32,
    /// Progress to the next level, 0..1 (none at level 8).
    pub progress: Option<f64>,
    pub downgrade_in: Option<i64>,
    pub safe_mode_for: Option<i64>,
    pub energy: u64,
    pub energy_capacity: u64,
    pub storage_energy: Option<u64>,
    pub storage_used: Option<u64>,
    pub storage_capacity: Option<u64>,
    pub terminal_used: Option<u64>,
    pub spawns: u32,
    pub spawning: Vec<String>,
    pub towers: u32,
    pub own_creeps: u32,
    pub hostile_creeps: u32,
    pub invaders: u32,
    pub construction_sites: u32,
    pub warnings: Vec<String>,
    /// For the sketch: the room's terrain (2500 digits; bit 1 wall, bit 2 swamp), empty if unknown.
    pub terrain: String,
    /// For the sketch: what stands where, `[type, x, y]` (structures, sources, mineral, controller).
    pub features: Vec<(String, u8, u8)>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Empire {
    /// The shard (MMO); none on private servers.
    pub shard: Option<String>,
    pub game_time: Option<u64>,
    pub rooms: Vec<RoomSummary>,
    /// Rooms that could not be read (name and message).
    pub problems: Vec<(String, String)>,
}

pub use crate::shards::own_rooms;

fn sum_store(o: &Value) -> u64 {
    o["store"].as_object().map(|s| s.values().filter_map(Value::as_u64).sum()).unwrap_or(0)
}

impl RoomSummary {
    /// Points in the current level; none at level 8, where the game keeps no progress.
    pub fn points(&self) -> Option<f64> {
        Some(self.progress? * LEVEL_POINTS.get(self.level as usize)?)
    }
}

/// Points spent on a controller between two looks at it (level and points then and now), also across a level-up;
/// none when the level fell or jumped, as nobody can tell then.
pub fn upgraded(before: (u32, f64), now: (u32, f64)) -> Option<f64> {
    match now.0.checked_sub(before.0)? {
        0 => Some((now.1 - before.1).max(0.0)),
        1 => Some((LEVEL_POINTS.get(before.0 as usize)? - before.1).max(0.0) + now.1),
        _ => None,
    }
}

fn capacity(o: &Value) -> Option<u64> {
    o["storeCapacity"].as_u64().or_else(|| o["storeCapacityResource"].as_object().map(|c| c.values().filter_map(Value::as_u64).sum()))
}

/// A room's summary from its objects; `me` is the player's id, `time` the game time.
pub fn summarize(room: &str, objects: &[Value], me: &str, time: Option<u64>) -> RoomSummary {
    let mut s = RoomSummary { room: room.into(), ..Default::default() };
    let t = time.map(|t| t as i64);
    for o in objects {
        let mine = o["user"].as_str() == Some(me);
        let kind = o["type"].as_str().unwrap_or("");
        if !matches!(kind, "creep" | "powerCreep" | "tombstone" | "ruin" | "resource" | "energy" | "flag" | "constructionSite") {
            if let (Some(x), Some(y)) = (o["x"].as_u64(), o["y"].as_u64()) {
                // Others' structures are marked so the sketch can tell them apart.
                let tag = if o["user"].is_string() && !mine && !matches!(kind, "controller") { format!("{kind}!") } else { kind.to_string() };
                s.features.push((tag, x as u8, y as u8));
            }
        }
        match o["type"].as_str().unwrap_or("") {
            "controller" => {
                s.level = o["level"].as_u64().unwrap_or(0) as u32;
                if (1..8).contains(&s.level) {
                    let need = LEVEL_POINTS[s.level as usize];
                    s.progress = o["progress"].as_f64().map(|p| (p / need).clamp(0.0, 1.0));
                }
                if let (Some(d), Some(t)) = (o["downgradeTime"].as_i64(), t) {
                    s.downgrade_in = Some(d - t);
                }
                if let (Some(m), Some(t)) = (o["safeMode"].as_i64(), t) {
                    if m > t {
                        s.safe_mode_for = Some(m - t);
                    }
                }
            }
            "spawn" if mine => {
                s.spawns += 1;
                s.energy += o["store"]["energy"].as_u64().unwrap_or(0);
                s.energy_capacity += o["storeCapacityResource"]["energy"].as_u64().unwrap_or(300);
                if let Some(n) = o["spawning"]["name"].as_str() {
                    s.spawning.push(n.to_string());
                }
            }
            "extension" if mine && o["off"].as_bool() != Some(true) => {
                s.energy += o["store"]["energy"].as_u64().unwrap_or(0);
                s.energy_capacity += o["storeCapacityResource"]["energy"].as_u64().unwrap_or(0);
            }
            "storage" if mine => {
                s.storage_energy = Some(o["store"]["energy"].as_u64().unwrap_or(0));
                s.storage_used = Some(sum_store(o));
                s.storage_capacity = capacity(o);
            }
            "terminal" if mine => s.terminal_used = Some(sum_store(o)),
            "tower" if mine => s.towers += 1,
            "constructionSite" if mine => s.construction_sites += 1,
            "creep" | "powerCreep" => match o["user"].as_str() {
                Some(u) if u == me => s.own_creeps += 1,
                Some(INVADER) => {
                    s.invaders += 1;
                    s.hostile_creeps += 1;
                }
                Some(KEEPER) | None => {}
                Some(_) => s.hostile_creeps += 1,
            },
            _ => {}
        }
    }
    if s.hostile_creeps > 0 {
        let players = s.hostile_creeps - s.invaders;
        let count = |n: u32, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
        s.warnings.push(match (players, s.invaders) {
            (0, i) => count(i, "invader"),
            (p, 0) => count(p, "hostile creep"),
            (p, i) => format!("{}, {}", count(p, "hostile creep"), count(i, "invader")),
        });
    }
    if let Some(d) = s.downgrade_in {
        if d < DOWNGRADE_WARN {
            s.warnings.push(format!("downgrade in {d} ticks"));
        }
    }
    if s.level > 0 && s.spawns == 0 {
        s.warnings.push("no spawn".into());
    }
    s
}

/// A room's terrain, from a cache on disk (terrain never changes; the MMO allows few terrain requests).
async fn terrain(session: &Session, room: &str) -> String {
    let host: String = session.api.base().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let file = paths::data_dir().join("cache").join("terrain").join(format!("{host}-{}-{room}.txt", session.shard.as_deref().unwrap_or("")));
    if let Ok(t) = std::fs::read_to_string(&file) {
        if t.len() == 2500 {
            return t;
        }
    }
    match session.api.room_terrain(room, session.shard.as_deref()).await {
        Ok(t) if t.len() == 2500 => {
            if let Some(dir) = file.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&file, &t);
            t
        }
        _ => String::new(),
    }
}

/// All own rooms of the session's player on its shard.
pub async fn load(session: &Session) -> Result<Empire> {
    let me = session.me().await?.id;
    let rooms = own_rooms(&session.get(&format!("/api/user/rooms?id={me}")).await?, session.shard.as_deref());
    let game_time = session.get(&crate::api::with_shard("/api/game/time", session.shard.as_deref())).await.ok().and_then(|v| v["time"].as_u64());
    let mut out = Empire { shard: session.shard.clone(), game_time, ..Default::default() };
    for room in rooms {
        match session.room_objects(&room).await {
            Ok(v) => {
                let objects = v["objects"].as_array().cloned().unwrap_or_default();
                let mut summary = summarize(&room, &objects, &me, game_time);
                summary.terrain = terrain(session, &room).await;
                out.rooms.push(summary);
            }
            Err(e) => out.problems.push((room, e.to_string())),
        }
    }
    // Rooms with warnings first, then by level.
    out.rooms.sort_by(|a, b| b.warnings.is_empty().cmp(&a.warnings.is_empty()).reverse().then(b.level.cmp(&a.level)).then(a.room.cmp(&b.room)));
    Ok(out)
}

/// The rooms of every shard where the player owns some (MMO), or of the one world (private server).
pub async fn load_all(session: &Session) -> Result<Vec<Empire>> {
    let shards = crate::shards::detect(session, &Default::default()).await?;
    if shards.is_empty() {
        return Ok(vec![load(session).await?]);
    }
    let mut out = Vec::new();
    for s in shards.iter().filter(|s| s.rooms > 0) {
        out.push(load(&session.on_shard(Some(s.name.clone()))).await?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn own_rooms_from_both_answers() {
        let mmo = json!({"shards": {"shard3": ["W5N8", "W6N8"], "shard2": ["W1N1"]}});
        assert_eq!(own_rooms(&mmo, Some("shard3")), vec!["W5N8", "W6N8"]);
        assert_eq!(own_rooms(&mmo, None).len(), 3);
        assert_eq!(own_rooms(&json!({"rooms": ["W1N4"]}), None), vec!["W1N4"]);
    }

    #[test]
    fn upgraded_between_two_looks() {
        assert_eq!(upgraded((3, 100.0), (3, 350.0)), Some(250.0));
        assert_eq!(upgraded((2, 44_000.0), (3, 500.0)), Some(1500.0), "across a level-up");
        assert_eq!(upgraded((3, 100.0), (2, 100.0)), None, "downgraded");
        assert_eq!(upgraded((1, 0.0), (4, 5.0)), None);
        let s = RoomSummary { level: 5, progress: Some(0.5), ..Default::default() };
        assert_eq!(s.points(), Some(607_500.0));
        assert_eq!(RoomSummary { level: 8, ..Default::default() }.points(), None);
    }

    #[test]
    fn summary_of_a_room() {
        let objects = vec![
            json!({"type":"controller","user":"me","level":5,"progress":607500,"downgradeTime":1000,"safeMode":1500}),
            json!({"type":"spawn","user":"me","store":{"energy":300},"storeCapacityResource":{"energy":300},"spawning":{"name":"Harvester7"}}),
            json!({"type":"extension","user":"me","store":{"energy":50},"storeCapacityResource":{"energy":50}}),
            json!({"type":"extension","user":"me","off":true,"store":{"energy":50},"storeCapacityResource":{"energy":50}}),
            json!({"type":"storage","user":"me","store":{"energy":100000,"O":5000},"storeCapacity":1000000}),
            json!({"type":"tower","user":"me"}),
            json!({"type":"creep","user":"me"}),
            json!({"type":"creep","user":"2"}),
            json!({"type":"creep","user":"enemy"}),
            json!({"type":"creep","user":"3"}),
        ];
        let s = summarize("W1N4", &objects, "me", Some(900));
        assert_eq!(s.level, 5);
        assert_eq!(s.progress, Some(0.5));
        assert_eq!(s.downgrade_in, Some(100));
        assert_eq!(s.safe_mode_for, Some(600));
        assert_eq!((s.energy, s.energy_capacity), (350, 350), "a disabled extension does not count");
        assert_eq!(s.storage_used, Some(105_000));
        assert_eq!(s.spawning, vec!["Harvester7"]);
        assert_eq!((s.own_creeps, s.hostile_creeps, s.invaders), (1, 2, 1), "source keepers are not hostile here");
        assert_eq!(s.warnings, vec!["1 hostile creep, 1 invader", "downgrade in 100 ticks"]);
        assert!(s.features.is_empty(), "the test objects have no positions");
        let with_pos = summarize("W1N4", &[json!({"type":"spawn","user":"me","x":25,"y":20}), json!({"type":"tower","user":"enemy","x":1,"y":2}), json!({"type":"creep","user":"me","x":3,"y":3})], "me", None);
        assert_eq!(with_pos.features, vec![("spawn".to_string(), 25, 20), ("tower!".to_string(), 1, 2)]);
    }

    /// `STILLSUIT_ROOM_OBJECTS=<saved room-objects answer> STILLSUIT_ME=<user id> STILLSUIT_TIME=<game time>`
    #[test]
    #[ignore]
    fn saved_room() {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(std::env::var("STILLSUIT_ROOM_OBJECTS").unwrap()).unwrap()).unwrap();
        let time = std::env::var("STILLSUIT_TIME").ok().and_then(|t| t.parse().ok());
        let s = summarize("room", v["objects"].as_array().unwrap(), &std::env::var("STILLSUIT_ME").unwrap(), time);
        println!("{}", serde_json::to_string_pretty(&s).unwrap());
    }
}
