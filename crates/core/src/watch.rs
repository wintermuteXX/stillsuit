//! Game events for any bot, from polling the user's own rooms: hostile creeps (attack), nukes, RCL
//! changes, rooms gained and lost, and the course of a fight as a war correspondent tells it (`battle`, see
//! [`crate::battle`]). The first poll only sets the baseline.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::{
    events::{Event, Source},
    session::Session,
    Result,
};

/// Source Keepers are not an attack.
const SOURCE_KEEPER: &str = "3";
const INVADER: &str = "2";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RoomSnapshot {
    pub level: Option<u64>,
    /// Hostile creep id -> owner name.
    pub hostiles: BTreeMap<String, String>,
    /// Hostile creep id -> its live body parts by type.
    pub bodies: BTreeMap<String, BTreeMap<String, u32>>,
    pub nukes: BTreeSet<String>,
    /// Tombstones: id -> whose creep it was ("" for the player's own, else the owner's name).
    pub tombstones: BTreeMap<String, String>,
    /// The player's own creeps in the room.
    pub own_creeps: u32,
}

fn name_of(users: &Value, user: &str) -> String {
    users[user]["username"]
        .as_str()
        .map(String::from)
        .unwrap_or_else(|| if user == INVADER { "Invader".into() } else { user.to_string() })
}

pub fn snapshot_room(objects: &Value, users: &Value, me: &str) -> RoomSnapshot {
    let mut s = RoomSnapshot::default();
    for o in objects.as_array().map(|a| a.as_slice()).unwrap_or_default() {
        let ty = o["type"].as_str().unwrap_or("");
        let user = o["user"].as_str().unwrap_or("");
        match ty {
            "controller" if user == me => s.level = o["level"].as_u64(),
            "creep" | "powerCreep" if user == me => s.own_creeps += 1,
            "creep" | "powerCreep" if !user.is_empty() && user != SOURCE_KEEPER => {
                if let Some(id) = o["_id"].as_str() {
                    s.hostiles.insert(id.to_string(), name_of(users, user));
                    let mut body = BTreeMap::new();
                    for p in o["body"].as_array().map(|a| a.as_slice()).unwrap_or_default() {
                        if p["hits"].as_u64() != Some(0) {
                            if let Some(t) = p["type"].as_str() {
                                *body.entry(t.to_string()).or_insert(0) += 1;
                            }
                        }
                    }
                    s.bodies.insert(id.to_string(), body);
                }
            }
            "tombstone" if !user.is_empty() && user != SOURCE_KEEPER => {
                if let Some(id) = o["_id"].as_str() {
                    s.tombstones.insert(id.to_string(), if user == me { String::new() } else { name_of(users, user) });
                }
            }
            "nuke" => {
                if let Some(id) = o["_id"].as_str() {
                    s.nukes.insert(id.to_string());
                }
            }
            _ => {}
        }
    }
    s
}

/// Events between two polls of the owned rooms.
pub fn diff(before: &BTreeMap<String, RoomSnapshot>, after: &BTreeMap<String, RoomSnapshot>) -> Vec<Event> {
    let mut out = Vec::new();
    for (room, now) in after {
        let Some(old) = before.get(room) else {
            out.push(Event::new(Source::Game, "room-gained", Some(room), format!("room {room} gained")));
            continue;
        };
        let new_hostiles: Vec<&String> = now.hostiles.iter().filter(|(id, _)| !old.hostiles.contains_key(*id)).map(|(_, o)| o).collect();
        if !new_hostiles.is_empty() {
            let owners: BTreeSet<&String> = new_hostiles.iter().copied().collect();
            let owner = owners.into_iter().cloned().collect::<Vec<_>>().join(", ");
            out.push(
                Event::new(Source::Game, "attack", Some(room), format!("{} hostile creeps in {room} ({owner})", new_hostiles.len()))
                    .with("hostiles", new_hostiles.len())
                    .with("owner", owner),
            );
        }
        if now.nukes.iter().any(|n| !old.nukes.contains(n)) {
            out.push(Event::new(Source::Game, "nuke", Some(room), format!("nuke launched at {room}")));
        }
        if let (Some(a), Some(b)) = (old.level, now.level) {
            if a != b {
                out.push(
                    Event::new(Source::Game, "rcl", Some(room), format!("{room} RCL {a} -> {b}"))
                        .with("level", b)
                        .with("old", a),
                );
            }
        }
    }
    for room in before.keys().filter(|r| !after.contains_key(*r)) {
        out.push(Event::new(Source::Game, "room-lost", Some(room), format!("room {room} lost")));
    }
    out
}

pub struct RoomWatcher {
    user_id: String,
    last: Option<BTreeMap<String, RoomSnapshot>>,
    battles: crate::battle::Battles,
}

impl RoomWatcher {
    pub fn new(user_id: &str) -> Self {
        RoomWatcher { user_id: user_id.into(), last: None, battles: Default::default() }
    }

    /// The rooms as the last poll saw them.
    pub fn last(&self) -> Option<&BTreeMap<String, RoomSnapshot>> {
        self.last.as_ref()
    }

    /// Polls owned rooms and returns what changed since the last poll.
    pub async fn poll(&mut self, session: &Session) -> Result<Vec<Event>> {
        let rooms = session.get(&format!("/api/user/rooms?id={}", self.user_id)).await?;
        let mut now = BTreeMap::new();
        for room in rooms["rooms"].as_array().map(|a| a.as_slice()).unwrap_or_default() {
            let Some(room) = room.as_str() else { continue };
            let mut path = format!("/api/game/room-objects?room={room}");
            if let Some(s) = &session.shard {
                path += &format!("&shard={s}");
            }
            let v = session.get(&path).await?;
            now.insert(room.to_string(), snapshot_room(&v["objects"], &v["users"], &self.user_id));
        }
        let mut events = self.last.as_ref().map(|before| diff(before, &now)).unwrap_or_default();
        if let Some(before) = &self.last {
            events.extend(self.battles.step(before, &now));
        }
        self.last = Some(now);
        Ok(events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn snap(level: u64, hostiles: &[(&str, &str)], nukes: &[&str]) -> RoomSnapshot {
        RoomSnapshot {
            level: Some(level),
            hostiles: hostiles.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
            nukes: nukes.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn snapshot_ignores_own_and_keepers() {
        let objects = json!([
            {"type":"controller","user":"me","level":4,"_id":"c"},
            {"type":"creep","user":"me","_id":"a"},
            {"type":"creep","user":"3","_id":"k"},
            {"type":"creep","user":"2","_id":"i"},
            {"type":"creep","user":"u9","_id":"h","body":[{"type":"attack","hits":100},{"type":"attack","hits":0},{"type":"move","hits":100}]},
            {"type":"tombstone","user":"me","_id":"t1"},
            {"type":"tombstone","user":"u9","_id":"t2"},
            {"type":"nuke","_id":"n"}
        ]);
        let users = json!({"u9":{"username":"Enemy"}});
        let s = snapshot_room(&objects, &users, "me");
        assert_eq!(s.level, Some(4));
        assert_eq!(s.hostiles.len(), 2);
        assert_eq!(s.hostiles["i"], "Invader");
        assert_eq!(s.hostiles["h"], "Enemy");
        assert!(s.nukes.contains("n"));
        assert_eq!(s.own_creeps, 1);
        assert_eq!(s.bodies["h"]["attack"], 1, "the dead part does not count");
        assert_eq!(s.tombstones["t1"], "");
        assert_eq!(s.tombstones["t2"], "Enemy");
    }

    #[test]
    fn diff_events() {
        let before: BTreeMap<_, _> = [("W1N1".to_string(), snap(3, &[("x", "Enemy")], &[])), ("W2N2".to_string(), snap(1, &[], &[]))].into();
        let after: BTreeMap<_, _> = [
            ("W1N1".to_string(), snap(4, &[("x", "Enemy"), ("y", "Enemy"), ("z", "Invader")], &["n1"])),
            ("W3N3".to_string(), snap(1, &[], &[])),
        ]
        .into();
        let ev = diff(&before, &after);
        let kinds: Vec<_> = ev.iter().map(|e| e.kind.as_str()).collect();
        assert_eq!(kinds, vec!["attack", "nuke", "rcl", "room-gained", "room-lost"]);
        assert_eq!(ev[0].fields["hostiles"], "2", "x was already there");
        assert_eq!(ev[0].fields["owner"], "Enemy, Invader");
        assert_eq!(ev[2].fields["level"], "4");
        assert_eq!(ev[4].room.as_deref(), Some("W2N2"));
    }

    #[test]
    fn no_change_no_events() {
        let a: BTreeMap<_, _> = [("W1N1".to_string(), snap(3, &[("x", "E")], &["n"]))].into();
        assert!(diff(&a, &a.clone()).is_empty());
    }
}
