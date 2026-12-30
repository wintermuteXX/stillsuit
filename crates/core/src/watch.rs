//! Game events for any bot, from polling the user's own rooms: hostile creeps (attack), nukes, RCL
//! changes, rooms gained and lost, and the course of a fight as a war correspondent tells it (`battle`, see
//! [`crate::battle`]). The first poll only sets the baseline.

use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

use serde_json::Value;

use crate::{
    events::{Event, Source},
    session::Session,
    Error, Result,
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

/// The rooms of one world: a shard, or a private server (None).
type Worlds = BTreeMap<Option<String>, BTreeMap<String, RoomSnapshot>>;

pub struct RoomWatcher {
    user_id: String,
    last: Option<Worlds>,
    /// Room names repeat from shard to shard, so each has its own fights.
    battles: BTreeMap<Option<String>, crate::battle::Battles>,
}

impl RoomWatcher {
    pub fn new(user_id: &str) -> Self {
        RoomWatcher { user_id: user_id.into(), last: None, battles: Default::default() }
    }

    /// The rooms as the last poll saw them, of all shards; None before the first. A room of the same name on a second
    /// shard is called `shard2/W1N1`.
    pub fn last(&self) -> Option<BTreeMap<String, RoomSnapshot>> {
        let mut out = BTreeMap::new();
        for (shard, rooms) in self.last.as_ref()? {
            for (room, s) in rooms {
                let name = match shard {
                    Some(sh) if out.contains_key(room) => format!("{sh}/{room}"),
                    _ => room.clone(),
                };
                out.insert(name, s.clone());
            }
        }
        Some(out)
    }

    /// How long to wait for the next poll. The official servers allow 120 requests a minute for everything, so the
    /// watch takes at most 30 of them: with more than 15 rooms it looks less often.
    pub fn pause(&self, every: Duration, official: bool) -> Duration {
        let rooms: usize = self.last.iter().flat_map(|w| w.values()).map(BTreeMap::len).sum();
        if official {
            every.max(Duration::from_secs(2 * rooms as u64))
        } else {
            every
        }
    }

    /// Polls the owned rooms, on every shard, and returns what changed since the last poll.
    pub async fn poll(&mut self, session: &Session) -> Result<Vec<Event>> {
        let answer = session.get(&format!("/api/user/rooms?id={}", self.user_id)).await?;
        let owned = crate::shards::own_rooms_everywhere(&answer).ok_or_else(|| Error::Api("no list of your rooms in the answer".into()))?;
        let mut now = Worlds::new();
        for (shard, rooms) in owned {
            let on = session.on_shard(shard.clone());
            let world = now.entry(shard).or_default();
            for room in rooms {
                let v = on.room_objects(&room).await?;
                let seen = snapshot_room(&v["objects"], &v["users"], &self.user_id);
                world.insert(room, seen);
            }
        }
        Ok(self.step(now))
    }

    /// What changed since the last look; the first one only sets the baseline. Events of a shard name it (`shard`).
    fn step(&mut self, now: Worlds) -> Vec<Event> {
        let mut out = Vec::new();
        if let Some(last) = &self.last {
            let none = BTreeMap::new();
            for shard in last.keys().chain(now.keys()).collect::<BTreeSet<_>>() {
                let (before, after) = (last.get(shard).unwrap_or(&none), now.get(shard).unwrap_or(&none));
                let mut events = diff(before, after);
                events.extend(self.battles.entry(shard.clone()).or_default().step(before, after));
                out.extend(events.into_iter().map(|e| match shard {
                    Some(s) => e.with("shard", s),
                    None => e,
                }));
            }
        }
        self.last = Some(now);
        out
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

    #[test]
    fn shards_are_watched_apart() {
        let shard = |s: &str| Some(s.to_string());
        let world = |rooms: &[(&str, RoomSnapshot)]| rooms.iter().map(|(r, s)| (r.to_string(), s.clone())).collect::<BTreeMap<_, _>>();
        let mut w = RoomWatcher::new("me");
        assert!(w.last().is_none());
        let both = |level| Worlds::from([(shard("shard1"), world(&[("W1N1", snap(3, &[], &[]))])), (shard("shard3"), world(&[("W1N1", snap(level, &[], &[]))]))]);
        assert!(w.step(both(5)).is_empty(), "the baseline");
        let ev = w.step(both(6));
        assert_eq!(ev.len(), 1);
        assert_eq!((ev[0].kind.as_str(), ev[0].fields["shard"].as_str()), ("rcl", "shard3"));
        assert_eq!(w.last().unwrap().into_keys().collect::<Vec<_>>(), ["W1N1", "shard3/W1N1"]);
        // The last room of a shard is gone.
        let ev = w.step(Worlds::from([(shard("shard1"), world(&[("W1N1", snap(3, &[], &[]))]))]));
        assert_eq!((ev.len(), ev[0].kind.as_str(), ev[0].fields["shard"].as_str()), (1, "room-lost", "shard3"));
    }

    #[test]
    fn many_rooms_on_the_official_server_are_looked_at_less_often() {
        let mut w = RoomWatcher::new("me");
        let every = Duration::from_secs(30);
        assert_eq!(w.pause(every, true), every);
        w.step(Worlds::from([(Some("shard3".into()), (0..40).map(|i| (format!("W{i}N1"), snap(1, &[], &[]))).collect())]));
        assert_eq!(w.pause(every, true), Duration::from_secs(80));
        assert_eq!(w.pause(every, false), every);
    }
}
