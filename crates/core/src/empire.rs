//! The Empire tab: a summary of each of the player's rooms (level, energy, storage, threats, warnings), from the
//! server's own-rooms list (`/api/user/rooms`: `{shards: {shard3: [...]}}` on the MMO, `{rooms: [...]}` on private
//! servers), the game time and each room's objects.

use serde::Serialize;
use serde_json::Value;

use crate::{session::Session, Result};

/// Control points from one level to the next (CONTROLLER_LEVELS).
const LEVEL_POINTS: [f64; 8] = [0.0, 200.0, 45_000.0, 135_000.0, 405_000.0, 1_215_000.0, 3_645_000.0, 10_935_000.0];
/// Warn when the controller would downgrade within this many ticks.
pub const DOWNGRADE_WARN: i64 = 5_000;
const INVADER: &str = "2";
const KEEPER: &str = "3";

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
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
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Empire {
    pub game_time: Option<u64>,
    pub rooms: Vec<RoomSummary>,
    /// Rooms that could not be read (name and message).
    pub problems: Vec<(String, String)>,
}

/// The player's rooms from the `/api/user/rooms` answer, for a shard (MMO) or all (private server).
pub fn own_rooms(v: &Value, shard: Option<&str>) -> Vec<String> {
    let list = |a: &Value| a.as_array().map(|a| a.iter().filter_map(|r| r.as_str().map(String::from)).collect::<Vec<_>>()).unwrap_or_default();
    if let Some(shards) = v["shards"].as_object() {
        return match shard {
            Some(s) => list(&shards.get(s).cloned().unwrap_or(Value::Null)),
            None => shards.values().flat_map(list).collect(),
        };
    }
    list(&v["rooms"])
}

fn sum_store(o: &Value) -> u64 {
    o["store"].as_object().map(|s| s.values().filter_map(Value::as_u64).sum()).unwrap_or(0)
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

/// All own rooms of the session's player on its shard.
pub async fn load(session: &Session) -> Result<Empire> {
    let me = session.me().await?.id;
    let shard_q = session.shard.as_deref().map(|s| format!("&shard={s}")).unwrap_or_default();
    let rooms = own_rooms(&session.get(&format!("/api/user/rooms?id={me}")).await?, session.shard.as_deref());
    let game_time = session.get(&format!("/api/game/time?{}", shard_q.trim_start_matches('&'))).await.ok().and_then(|v| v["time"].as_u64());
    let mut out = Empire { game_time, ..Default::default() };
    for room in rooms {
        match session.get(&format!("/api/game/room-objects?room={room}{shard_q}")).await {
            Ok(v) => {
                let objects = v["objects"].as_array().cloned().unwrap_or_default();
                out.rooms.push(summarize(&room, &objects, &me, game_time));
            }
            Err(e) => out.problems.push((room, e.to_string())),
        }
    }
    // Rooms with warnings first, then by level.
    out.rooms.sort_by(|a, b| b.warnings.is_empty().cmp(&a.warnings.is_empty()).reverse().then(b.level.cmp(&a.level)).then(a.room.cmp(&b.room)));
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
