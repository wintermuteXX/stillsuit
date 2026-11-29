//! Fishbowl logic: live room state from websocket diffs, room scores, and the chooser that decides which
//! room to show (minimum dwell time, no flicker, lock, manual pick, boosts from events).

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    time::{Duration, Instant},
};

use serde::Serialize;
use serde_json::{Map, Value};

use crate::{session::Session, Result};

// ---- live room state ----

/// Applies a Screeps diff: objects merge recursively, `null` deletes a key.
pub fn merge_json(target: &mut Value, patch: &Value) {
    match (target, patch) {
        (Value::Object(t), Value::Object(p)) => {
            for (k, v) in p {
                if v.is_null() {
                    t.remove(k);
                } else if let Some(existing) = t.get_mut(k) {
                    merge_json(existing, v);
                } else {
                    t.insert(k.clone(), v.clone());
                }
            }
        }
        (t, p) => *t = p.clone(),
    }
}

/// One room as the websocket describes it: the first frame has everything, later ones only changes.
#[derive(Debug, Default, Clone)]
pub struct RoomState {
    pub room: String,
    pub objects: BTreeMap<String, Value>,
    pub users: Map<String, Value>,
    pub game_time: Option<u64>,
}

impl RoomState {
    pub fn new(room: &str) -> Self {
        RoomState { room: room.into(), ..Default::default() }
    }

    pub fn apply(&mut self, data: &Value) {
        if let Some(objects) = data["objects"].as_object() {
            for (id, v) in objects {
                if v.is_null() {
                    self.objects.remove(id);
                } else if let Some(existing) = self.objects.get_mut(id) {
                    merge_json(existing, v);
                } else {
                    self.objects.insert(id.clone(), v.clone());
                }
            }
        }
        if let Some(users) = data["users"].as_object() {
            for (id, u) in users {
                self.users.insert(id.clone(), u.clone());
            }
        }
        if let Some(t) = data["gameTime"].as_u64() {
            self.game_time = Some(t);
        }
    }

    /// Objects in the shape the renderer wants: a list, each with `_id` and `room`.
    pub fn objects_list(&self) -> Vec<Value> {
        self.objects
            .iter()
            .filter(|(_, o)| o.get("type").is_some())
            .map(|(id, o)| {
                let mut o = o.clone();
                if let Value::Object(m) = &mut o {
                    m.entry("_id").or_insert_with(|| Value::String(id.clone()));
                    m.entry("room").or_insert_with(|| Value::String(self.room.clone()));
                }
                o
            })
            .collect()
    }
}

// ---- scores ----

const STRUCTURES: &[&str] = &[
    "spawn", "extension", "road", "constructedWall", "rampart", "link", "storage", "tower", "observer",
    "powerSpawn", "extractor", "lab", "terminal", "container", "nuker", "factory", "constructionSite",
];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Scored {
    pub room: String,
    pub score: f64,
    pub reasons: Vec<String>,
}

/// What the score of a room needs to remember between scans.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScanMemo {
    pub structures: BTreeSet<String>,
}

/// Scores one room from its objects. `me` is the user id (own rooms count more), `before` the previous scan.
pub fn score_room(room: &str, objects: &[Value], me: Option<&str>, before: Option<&ScanMemo>) -> (Scored, ScanMemo) {
    let mut creeps = 0usize;
    let mut owners = BTreeSet::new();
    let mut hostiles = 0usize;
    let mut own = false;
    let mut structures = BTreeSet::new();
    for o in objects {
        let ty = o["type"].as_str().unwrap_or("");
        let user = o["user"].as_str();
        match ty {
            "creep" | "powerCreep" => {
                creeps += 1;
                if let Some(u) = user.filter(|u| *u != "3") {
                    owners.insert(u.to_string());
                    if me.is_some_and(|m| m != u) {
                        hostiles += 1;
                    }
                }
            }
            "controller" if user.is_some() && user == me => own = true,
            t if STRUCTURES.contains(&t) => {
                if let Some(id) = o["_id"].as_str() {
                    structures.insert(id.to_string());
                }
            }
            _ => {}
        }
    }
    let mut score = 0.0;
    let mut reasons = Vec::new();
    // Combat: creeps of two or more players (Source Keepers excluded) in one room.
    if owners.len() >= 2 {
        let fighters = creeps.min(30);
        score += 30.0 + fighters as f64 * 2.0;
        reasons.push(format!("combat ({} players)", owners.len()));
    } else if hostiles > 0 && own {
        score += 25.0;
        reasons.push(format!("{hostiles} hostile creeps"));
    }
    if creeps > 0 {
        score += creeps.min(40) as f64;
        reasons.push(format!("{creeps} creeps"));
    }
    if own {
        score += 10.0;
        reasons.push("own room".into());
    }
    if let Some(b) = before {
        let new = structures.difference(&b.structures).count();
        if new > 0 {
            score += (new.min(5) * 5) as f64;
            reasons.push(format!("{new} new structures"));
        }
    }
    (Scored { room: room.into(), score, reasons }, ScanMemo { structures })
}

/// All rooms a private server has, found through `room-terrain` in all four quadrants.
pub async fn discover_rooms(session_or_api: &crate::api::Api, size: u64) -> Vec<String> {
    let size = size.clamp(1, 60);
    let mut names = Vec::new();
    for (we, ns) in [("W", "N"), ("E", "N"), ("W", "S"), ("E", "S")] {
        for x in 0..size {
            for y in 0..size {
                names.push(format!("{we}{x}{ns}{y}"));
            }
        }
    }
    let mut found = Vec::new();
    // In batches, so a large map does not open hundreds of connections at once.
    for chunk in names.chunks(32) {
        let checks = chunk.iter().map(|r| async move {
            session_or_api.room_terrain_exists(r).await.then(|| r.clone())
        });
        found.extend(futures_util::future::join_all(checks).await.into_iter().flatten());
    }
    found
}

/// Owned and reserved rooms of the signed-in user.
pub async fn own_rooms(session: &Session, user_id: &str) -> Result<Vec<String>> {
    let v = session.get(&format!("/api/user/rooms?id={user_id}")).await?;
    let mut rooms: Vec<String> = ["rooms", "reservations"]
        .iter()
        .flat_map(|k| v[*k].as_array().cloned().unwrap_or_default())
        .filter_map(|r| r.as_str().map(String::from))
        .collect();
    rooms.sort();
    rooms.dedup();
    Ok(rooms)
}

// ---- chooser ----

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Decision {
    pub room: String,
    pub reason: String,
}

pub struct Chooser {
    pub min_dwell: Duration,
    pub max_dwell: Duration,
    /// How long a boost from an event lasts (it fades out linearly).
    pub boost_for: Duration,
    current: Option<(String, Instant)>,
    pub locked: bool,
    scores: BTreeMap<String, Scored>,
    boosts: HashMap<String, (f64, Instant, String)>,
    visited: HashMap<String, Instant>,
}

impl Default for Chooser {
    fn default() -> Self {
        Chooser {
            min_dwell: Duration::from_secs(12),
            max_dwell: Duration::from_secs(45),
            boost_for: Duration::from_secs(120),
            current: None,
            locked: false,
            scores: BTreeMap::new(),
            boosts: HashMap::new(),
            visited: HashMap::new(),
        }
    }
}

impl Chooser {
    pub fn current(&self) -> Option<&str> {
        self.current.as_ref().map(|(r, _)| r.as_str())
    }

    pub fn set_scores(&mut self, scores: Vec<Scored>) {
        self.scores = scores.into_iter().map(|s| (s.room.clone(), s)).collect();
    }

    /// Something happened in `room` (an attack, a bot's focus event): show it soon.
    pub fn boost(&mut self, room: &str, amount: f64, why: &str, now: Instant) {
        self.boosts.insert(room.to_string(), (amount, now, why.to_string()));
    }

    fn boost_of(&self, room: &str, now: Instant) -> f64 {
        self.boosts
            .get(room)
            .map(|(a, at, _)| {
                let age = now.duration_since(*at).as_secs_f64();
                (a * (1.0 - age / self.boost_for.as_secs_f64())).max(0.0)
            })
            .unwrap_or(0.0)
    }

    /// Score with boosts; rooms seen in the last two minutes lose a third, so rotation moves on.
    pub fn effective(&self, room: &str, now: Instant) -> f64 {
        let base = self.scores.get(room).map(|s| s.score).unwrap_or(0.0) + self.boost_of(room, now);
        let recent = self.visited.get(room).is_some_and(|t| now.duration_since(*t) < Duration::from_secs(120));
        let is_current = self.current() == Some(room);
        if recent && !is_current {
            base * 0.66
        } else {
            base
        }
    }

    /// Ranked candidates for display.
    pub fn ranking(&self, now: Instant) -> Vec<(String, f64, Vec<String>)> {
        let mut rooms: BTreeSet<&String> = self.scores.keys().collect();
        rooms.extend(self.boosts.keys());
        let mut out: Vec<_> = rooms
            .into_iter()
            .map(|r| {
                let mut reasons = self.scores.get(r).map(|s| s.reasons.clone()).unwrap_or_default();
                if self.boost_of(r, now) > 0.0 {
                    reasons.insert(0, self.boosts[r].2.clone());
                }
                (r.clone(), self.effective(r, now), reasons)
            })
            .collect();
        out.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        out
    }

    fn switch(&mut self, room: &str, reason: String, now: Instant) -> Decision {
        if let Some((old, _)) = &self.current {
            self.visited.insert(old.clone(), now);
        }
        self.current = Some((room.to_string(), now));
        Decision { room: room.into(), reason }
    }

    /// Manual pick: switch now. Rotation goes on after the minimum dwell unless locked.
    pub fn pick(&mut self, room: &str, now: Instant) -> Decision {
        self.switch(room, "picked".into(), now)
    }

    /// The next room to show, if it is time to change.
    pub fn next(&mut self, now: Instant) -> Option<Decision> {
        if self.locked && self.current.is_some() {
            return None;
        }
        let ranking = self.ranking(now);
        let Some((cur, since)) = self.current.clone() else {
            let (room, _, reasons) = ranking.first()?.clone();
            return Some(self.switch(&room, reasons.first().cloned().unwrap_or_else(|| "start".into()), now));
        };
        let shown = now.duration_since(since);
        if shown < self.min_dwell {
            return None;
        }
        let cur_score = self.effective(&cur, now);
        let (best, best_score, reasons) = ranking.into_iter().find(|(r, s, _)| *r != cur && *s > 0.0)?;
        let why = reasons.first().cloned().unwrap_or_default();
        if best_score > cur_score * 1.25 + 5.0 {
            Some(self.switch(&best, format!("more going on: {why}"), now))
        } else if shown >= self.max_dwell {
            Some(self.switch(&best, format!("rotation: {why}"), now))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn diffs_merge_deeply_and_delete() {
        let mut s = RoomState::new("W1N1");
        s.apply(&json!({"objects": {
            "a": {"type":"creep","x":1,"y":1,"store":{"energy":50,"K":1},"user":"u"},
            "b": {"type":"source","x":5,"y":5,"energy":3000}
        }, "users": {"u": {"username":"me"}}}));
        s.apply(&json!({"gameTime": 10, "objects": {
            "a": {"x":2,"store":{"energy":null,"H":5}},
            "b": null,
            "c": {"type":"tombstone","x":3,"y":3}
        }}));
        assert_eq!(s.game_time, Some(10));
        assert_eq!(s.objects["a"]["x"], 2);
        assert_eq!(s.objects["a"]["y"], 1);
        assert_eq!(s.objects["a"]["store"], json!({"K":1,"H":5}));
        assert!(!s.objects.contains_key("b"));
        let list = s.objects_list();
        assert_eq!(list.len(), 2);
        assert!(list.iter().all(|o| o["room"] == "W1N1" && o["_id"].is_string()));
        assert_eq!(s.users["u"]["username"], "me");
    }

    #[test]
    fn scores() {
        let quiet = vec![json!({"type":"source","_id":"s"})];
        let (s, _) = score_room("W1N1", &quiet, Some("me"), None);
        assert_eq!(s.score, 0.0);

        let own = vec![
            json!({"type":"controller","user":"me","_id":"c"}),
            json!({"type":"creep","user":"me","_id":"a"}),
            json!({"type":"extension","user":"me","_id":"e1"}),
        ];
        let (s1, memo) = score_room("W2N2", &own, Some("me"), None);
        assert_eq!(s1.reasons, vec!["1 creeps", "own room"]);
        let mut grown = own.clone();
        grown.push(json!({"type":"extension","user":"me","_id":"e2"}));
        let (s2, _) = score_room("W2N2", &grown, Some("me"), Some(&memo));
        assert!(s2.score > s1.score);
        assert!(s2.reasons.contains(&"1 new structures".to_string()));

        let fight = vec![
            json!({"type":"creep","user":"a","_id":"1"}),
            json!({"type":"creep","user":"b","_id":"2"}),
            json!({"type":"creep","user":"3","_id":"k"}),
        ];
        let (s3, _) = score_room("W3N3", &fight, Some("me"), None);
        assert!(s3.score > s2.score, "combat beats a quiet own room");
        assert_eq!(s3.reasons[0], "combat (2 players)");
    }

    fn scored(room: &str, score: f64) -> Scored {
        Scored { room: room.into(), score, reasons: vec![format!("r{score}")] }
    }

    #[test]
    fn chooser_dwell_hysteresis_rotation() {
        let mut c = Chooser::default();
        let t0 = Instant::now();
        c.set_scores(vec![scored("A", 50.0), scored("B", 45.0), scored("C", 10.0)]);
        assert_eq!(c.next(t0).unwrap().room, "A");
        // Slightly better B does not take over (no flicker), not even after the minimum dwell.
        c.set_scores(vec![scored("A", 50.0), scored("B", 55.0), scored("C", 10.0)]);
        assert!(c.next(t0 + Duration::from_secs(20)).is_none());
        // Much better B does, but only after the minimum dwell.
        c.set_scores(vec![scored("A", 50.0), scored("B", 90.0), scored("C", 10.0)]);
        assert!(c.next(t0 + Duration::from_secs(5)).is_none());
        let d = c.next(t0 + Duration::from_secs(20)).unwrap();
        assert_eq!(d.room, "B");
        assert!(d.reason.starts_with("more going on"));
        // After the maximum dwell it rotates; A was just shown, so its score is lowered, but still beats C.
        let d = c.next(t0 + Duration::from_secs(70)).unwrap();
        assert_eq!(d.room, "A");
        assert!(d.reason.starts_with("rotation"));
    }

    #[test]
    fn chooser_lock_pick_boost() {
        let mut c = Chooser::default();
        let t0 = Instant::now();
        c.set_scores(vec![scored("A", 50.0), scored("B", 10.0)]);
        c.next(t0);
        c.locked = true;
        c.set_scores(vec![scored("A", 1.0), scored("B", 100.0)]);
        assert!(c.next(t0 + Duration::from_secs(100)).is_none(), "locked");
        c.locked = false;
        assert_eq!(c.pick("Z", t0 + Duration::from_secs(100)).room, "Z");
        assert_eq!(c.current(), Some("Z"));
        // A boost from an attack event brings an unscored room up front, and fades.
        let t1 = t0 + Duration::from_secs(200);
        c.boost("W9N9", 500.0, "attack", t1);
        let rank = c.ranking(t1);
        assert_eq!(rank[0].0, "W9N9");
        assert_eq!(rank[0].2[0], "attack");
        assert_eq!(c.next(t1).unwrap().room, "W9N9");
        assert!(c.effective("W9N9", t1 + Duration::from_secs(60)) < 300.0);
        assert_eq!(c.effective("W9N9", t1 + Duration::from_secs(130)), 0.0);
    }
}
