//! Fishbowl logic: live room state from websocket diffs, room scores, and the chooser that decides which
//! room to show (minimum dwell time, no flicker, lock, manual pick, boosts from events).

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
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
        // A list's changes come by index: `{"3": {"hits": 40}}` is a creep's fourth body part, null one that is gone.
        (Value::Array(t), Value::Object(p)) if p.keys().all(|k| k.parse::<usize>().is_ok()) => {
            let mut changes: Vec<(usize, &Value)> = p.iter().filter_map(|(k, v)| Some((k.parse().ok()?, v))).collect();
            changes.sort_by_key(|c| c.0);
            for (i, v) in changes.iter().filter(|c| !c.1.is_null()) {
                match t.get_mut(*i) {
                    Some(existing) => merge_json(existing, v),
                    None => t.push((*v).clone()),
                }
            }
            for (i, _) in changes.iter().rev().filter(|c| c.1.is_null()) {
                if *i < t.len() {
                    t.remove(*i);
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
    /// The logged-in player's RoomVisuals of the last tick (one JSON object per line), as the websocket sends them.
    pub visual: String,
}

/// Flags as the server stores them per room and player, as objects for the renderer.
pub fn parse_flags(data: &str) -> Vec<Value> {
    data.split('|')
        .filter(|f| !f.is_empty())
        .filter_map(|f| {
            let p: Vec<&str> = f.split('~').collect();
            if p.len() < 5 {
                return None;
            }
            let num = |s: &str| s.parse::<u64>().ok();
            let name = p[0].replace("$VLINE$", "|").replace("$TILDE$", "~");
            Some(serde_json::json!({ "type": "flag", "name": name, "color": num(p[1])?, "secondaryColor": num(p[2])?, "x": num(p[3])?, "y": num(p[4])? }))
        })
        .collect()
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
        // The player's own flags in this room, as the server keeps them: "name~color~secondary~x~y|…" (names with
        // `|` and `~` escaped). They become objects of type "flag", which the renderer draws. Every tick's frame
        // (the ones with `gameTime`) carries them while there are any; without them there are none (the server
        // leaves the key out when it has nothing, e.g. after the last flag was removed).
        if data.get("flags").is_some() || data.get("gameTime").is_some() {
            self.objects.retain(|_, o| o["type"] != "flag");
            for flag in parse_flags(data["flags"].as_str().unwrap_or_default()) {
                self.objects.insert(format!("flag:{}", flag["name"].as_str().unwrap_or_default()), flag);
            }
        }
        // Every frame carries the whole drawing of its tick (empty when the bot drew nothing).
        if let Some(v) = data.get("visual") {
            self.visual = v.as_str().unwrap_or_default().to_string();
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
#[cfg_attr(feature = "specta", derive(specta::Type))]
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

/// Scores one room from its objects. `me` is the user id (own rooms count more), `before` the previous scan,
/// `w` the weights of the parts (from the fishbowl settings).
pub fn score_room(room: &str, objects: &[Value], me: Option<&str>, before: Option<&ScanMemo>, w: &Weights) -> (Scored, ScanMemo) {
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
    if owners.len() >= 2 && w.combat > 0.0 {
        let fighters = creeps.min(30);
        score += (30.0 + fighters as f64 * 2.0) * w.combat;
        reasons.push(format!("combat ({} players)", owners.len()));
    } else if hostiles > 0 && own && w.hostiles > 0.0 {
        score += 25.0 * w.hostiles;
        reasons.push(format!("{hostiles} hostile creeps"));
    }
    if creeps > 0 && w.creeps > 0.0 {
        score += creeps.min(40) as f64 * w.creeps;
        reasons.push(format!("{creeps} creeps"));
    }
    if own && w.own > 0.0 {
        score += 10.0 * w.own;
        reasons.push("own room".into());
    }
    if let Some(b) = before {
        let new = structures.difference(&b.structures).count();
        if new > 0 && w.structures > 0.0 {
            score += (new.min(5) * 5) as f64 * w.structures;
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
    Ok(parse_own_rooms(&v, session.shard.as_deref()))
}

/// Private servers answer `{rooms: [...], reservations: [...]}`, the MMO `{shards: {shard3: [...]},
/// reservations: {shard3: [...]}}`.
pub fn parse_own_rooms(v: &Value, shard: Option<&str>) -> Vec<String> {
    let list = |x: &Value| -> Vec<String> {
        x.as_array().map(|a| a.iter().filter_map(|r| r.as_str().map(String::from)).collect()).unwrap_or_default()
    };
    let mut rooms = list(&v["rooms"]);
    if v["reservations"].is_array() {
        rooms.extend(list(&v["reservations"]));
    }
    if let Some(sh) = shard {
        rooms.extend(list(&v["shards"][sh]));
        rooms.extend(list(&v["reservations"][sh]));
    }
    rooms.sort();
    rooms.dedup();
    rooms
}

// ---- chooser ----

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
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
    /// Off: the chooser does not change rooms by itself (the user moves around).
    pub autopilot: bool,
    pinned: BTreeSet<String>,
    excluded: BTreeSet<String>,
    events_weight: f64,
    /// Tour preset: every candidate counts the same, so the rotation visits them in turn.
    tour: bool,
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
            autopilot: true,
            pinned: BTreeSet::new(),
            excluded: BTreeSet::new(),
            events_weight: 1.0,
            tour: false,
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

    /// Takes over times, lists and weights from the settings.
    pub fn apply(&mut self, cfg: &FishbowlConfig) {
        self.min_dwell = Duration::from_secs(cfg.min_dwell.max(3));
        self.max_dwell = Duration::from_secs(cfg.max_dwell.max(cfg.min_dwell.max(3)));
        self.boost_for = Duration::from_secs(cfg.boost_for.max(10));
        self.pinned = cfg.pinned.iter().cloned().collect();
        self.excluded = cfg.excluded.iter().cloned().collect();
        self.events_weight = cfg.weights().events;
        self.tour = cfg.preset == Preset::Tour;
    }

    pub fn is_excluded(&self, room: &str) -> bool {
        self.excluded.contains(room)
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

    /// Score with boosts; rooms seen in the last two minutes lose a third, so rotation moves on. Excluded rooms
    /// score nothing; pinned rooms at least [`PINNED_FLOOR`].
    pub fn effective(&self, room: &str, now: Instant) -> f64 {
        if self.excluded.contains(room) {
            return 0.0;
        }
        let scored = if self.tour {
            if self.scores.contains_key(room) || self.pinned.contains(room) { PINNED_FLOOR } else { 0.0 }
        } else {
            self.scores.get(room).map(|s| s.score).unwrap_or(0.0)
        };
        let mut base = scored + self.boost_of(room, now) * self.events_weight;
        if self.pinned.contains(room) {
            base = base.max(PINNED_FLOOR);
        }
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
        rooms.extend(self.pinned.iter());
        let mut out: Vec<_> = rooms
            .into_iter()
            .filter(|r| !self.excluded.contains(*r))
            .map(|r| {
                let mut reasons = self.scores.get(r).map(|s| s.reasons.clone()).unwrap_or_default();
                if self.pinned.contains(r) {
                    reasons.insert(0, "pinned".into());
                }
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
        if (self.locked || !self.autopilot) && self.current.is_some() {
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


// ---- settings ----

/// Pinned rooms score at least this much, so they stay in the rotation.
pub const PINNED_FLOOR: f64 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "lowercase")]
pub enum Preset {
    /// All parts count the same.
    #[default]
    Balanced,
    /// Fights and hostiles first.
    Combat,
    /// Own rooms in turn.
    Empire,
    /// Construction, new structures, RCL changes.
    Growth,
    /// Every candidate in turn.
    Tour,
    /// The weights from the file.
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default, deny_unknown_fields)]
pub struct Weights {
    pub combat: f64,
    pub hostiles: f64,
    pub creeps: f64,
    pub own: f64,
    pub structures: f64,
    /// Multiplies event boosts.
    pub events: f64,
}

impl Default for Weights {
    fn default() -> Self {
        Weights { combat: 1.0, hostiles: 1.0, creeps: 1.0, own: 1.0, structures: 1.0, events: 1.0 }
    }
}

impl Preset {
    pub fn weights(self) -> Option<Weights> {
        let w = |combat, hostiles, creeps, own, structures, events| Weights { combat, hostiles, creeps, own, structures, events };
        match self {
            Preset::Balanced => Some(Weights::default()),
            Preset::Combat => Some(w(2.0, 2.0, 0.5, 0.3, 0.3, 1.5)),
            Preset::Empire => Some(w(1.0, 1.5, 0.3, 3.0, 1.0, 1.0)),
            Preset::Growth => Some(w(0.5, 1.0, 0.3, 1.0, 3.0, 1.0)),
            Preset::Tour => Some(w(0.0, 0.0, 0.0, 0.0, 0.0, 1.0)),
            Preset::Custom => None,
        }
    }
}

/// A console rule: a line matching `pattern` boosts the room in its named group `room`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct BoostRule {
    pub name: String,
    pub pattern: String,
    #[serde(default = "default_rule_boost")]
    pub boost: f64,
}

fn default_rule_boost() -> f64 {
    150.0
}

/// Fishbowl settings of one profile (`<config>/fishbowl/<profile>.toml`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default, deny_unknown_fields)]
pub struct FishbowlConfig {
    pub preset: Preset,
    /// Used with `preset = "custom"`.
    pub custom: Weights,
    pub pinned: Vec<String>,
    pub excluded: Vec<String>,
    pub bookmarks: Vec<String>,
    /// Seconds.
    pub min_dwell: u64,
    pub max_dwell: u64,
    pub boost_for: u64,
    /// Boost per event kind (attack, nuke, rcl, room-lost, room-gained, focus, …).
    pub boosts: BTreeMap<String, f64>,
    #[serde(rename = "rule")]
    pub rules: Vec<BoostRule>,
    /// Where the bot keeps an object's memory, per kind (`creep`, `spawn`, `structure`, …): templates like
    /// `creeps.{name}`, several separated by commas, "-" for none. Missing kinds: what the bot declares, else the
    /// game's place (see `memory::templates`).
    pub memory_paths: BTreeMap<String, String>,
}

impl Default for FishbowlConfig {
    fn default() -> Self {
        let boosts = [("nuke", 300.0), ("focus", 250.0), ("attack", 200.0), ("room-lost", 150.0), ("room-gained", 80.0), ("rcl", 60.0)]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
        FishbowlConfig {
            preset: Preset::Balanced,
            custom: Weights::default(),
            pinned: vec![],
            excluded: vec![],
            bookmarks: vec![],
            min_dwell: 12,
            max_dwell: 45,
            boost_for: 120,
            boosts,
            rules: vec![],
            memory_paths: BTreeMap::new(),
        }
    }
}

impl FishbowlConfig {
    pub fn weights(&self) -> Weights {
        self.preset.weights().unwrap_or(self.custom)
    }

    pub fn path(profile: &str) -> std::path::PathBuf {
        crate::paths::config_dir().join("fishbowl").join(format!("{profile}.toml"))
    }

    pub fn load(profile: &str) -> Result<Self> {
        let path = Self::path(profile);
        match std::fs::read_to_string(&path) {
            Ok(t) => {
                let c: FishbowlConfig = toml::from_str(&t).map_err(|e| crate::Error::Config { path: path.clone(), message: e.to_string() })?;
                c.validate().map_err(|e| crate::Error::Config { path, message: e.to_string() })?;
                Ok(c)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(crate::Error::io(path, e)),
        }
    }

    pub fn save(&self, profile: &str) -> Result<()> {
        self.validate()?;
        let path = Self::path(profile);
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| crate::Error::io(d, e))?;
        }
        std::fs::write(&path, toml::to_string_pretty(self).expect("toml")).map_err(|e| crate::Error::io(path, e))
    }

    pub fn validate(&self) -> Result<()> {
        for r in self.pinned.iter().chain(&self.excluded).chain(&self.bookmarks) {
            if !crate::profile::valid_room_name(r) {
                return Err(crate::Error::Profile(format!("not a room name: {r:?}")));
            }
        }
        for r in &self.rules {
            let re = regex::Regex::new(&r.pattern).map_err(|e| crate::Error::Profile(format!("rule {:?}: {e}", r.name)))?;
            if !re.capture_names().flatten().any(|n| n == "room") {
                return Err(crate::Error::Profile(format!("rule {:?}: the pattern needs a group (?P<room>…)", r.name)));
            }
        }
        Ok(())
    }
}

/// Turns events into boosts: by kind (from the settings) and by console rules with a `room` group.
pub struct BoostMatcher {
    kinds: BTreeMap<String, f64>,
    rules: Vec<(regex::Regex, f64, String)>,
}

impl BoostMatcher {
    pub fn new(cfg: &FishbowlConfig) -> Self {
        BoostMatcher {
            kinds: cfg.boosts.clone(),
            rules: cfg.rules.iter().filter_map(|r| Some((regex::Regex::new(&r.pattern).ok()?, r.boost, r.name.clone()))).collect(),
        }
    }

    /// (room, amount, reason) for every boost the event gives.
    pub fn matches(&self, ev: &crate::events::Event) -> Vec<(String, f64, String)> {
        let mut out = Vec::new();
        if let (Some(room), Some(amount)) = (&ev.room, self.kinds.get(&ev.kind)) {
            let amount = ev.fields.get("weight").and_then(|w| w.parse::<f64>().ok()).unwrap_or(*amount);
            out.push((room.clone(), amount, ev.kind.clone()));
        }
        if ev.kind == "log" {
            for (re, amount, name) in &self.rules {
                if let Some(room) = re.captures(&ev.text).and_then(|c| c.name("room")) {
                    if crate::profile::valid_room_name(room.as_str()) {
                        out.push((room.as_str().to_string(), *amount, name.clone()));
                    }
                }
            }
        }
        out
    }
}

/// Rooms a bot declares with `@stillsuit {"type":"rooms","remote":[…],"operations":[…]}`.
pub fn declared_rooms(ev: &crate::events::Event) -> Vec<String> {
    if ev.kind != "rooms" {
        return vec![];
    }
    let mut out: Vec<String> = ["remote", "operations", "rooms"]
        .iter()
        .filter_map(|k| ev.fields.get(*k))
        .filter_map(|v| serde_json::from_str::<Vec<String>>(v).ok())
        .flatten()
        .filter(|r| crate::profile::valid_room_name(r))
        .collect();
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_hit_changes_single_body_parts() {
        let mut room = RoomState::new("E18S29");
        let part = |ty: &str| serde_json::json!({ "type": ty, "hits": 100 });
        room.apply(&serde_json::json!({ "objects": { "c": { "type": "creep", "body": [part("carry"), part("work"), part("move")], "hits": 300 } } }));
        room.apply(&serde_json::json!({ "objects": { "c": { "body": { "0": { "hits": 0 }, "1": { "hits": 40 } }, "hits": 140 } } }));
        assert_eq!(
            room.objects["c"]["body"],
            serde_json::json!([{ "type": "carry", "hits": 0 }, { "type": "work", "hits": 40 }, { "type": "move", "hits": 100 }])
        );
        // No change, a new item, items gone, and a whole new list.
        let mut list = serde_json::json!([1, 2, 3]);
        merge_json(&mut list, &serde_json::json!({}));
        merge_json(&mut list, &serde_json::json!({ "3": 4, "0": 9 }));
        assert_eq!(list, serde_json::json!([9, 2, 3, 4]));
        merge_json(&mut list, &serde_json::json!({ "2": null, "3": null }));
        assert_eq!(list, serde_json::json!([9, 2]));
        merge_json(&mut list, &serde_json::json!([5]));
        assert_eq!(list, serde_json::json!([5]));
    }

    #[test]
    fn flags_become_objects() {
        let f = parse_flags("Flag1~1~2~25~30|a$VLINE$b~10~10~1~1|broken~1");
        assert_eq!(f.len(), 2);
        assert_eq!(f[0], serde_json::json!({"type": "flag", "name": "Flag1", "color": 1, "secondaryColor": 2, "x": 25, "y": 30}));
        assert_eq!(f[1]["name"], "a|b");
        let mut st = RoomState::new("W1N1");
        st.apply(&serde_json::json!({"flags": "Flag1~1~1~2~3"}));
        assert_eq!(st.objects_list().iter().filter(|o| o["type"] == "flag").count(), 1);
        st.apply(&serde_json::json!({"objects": {}}));
        assert_eq!(st.objects_list().len(), 1, "a frame that is not a tick keeps them");
        st.apply(&serde_json::json!({"objects": {}, "gameTime": 5, "flags": "Flag1~1~1~2~3"}));
        assert_eq!(st.objects_list().len(), 1);
        st.apply(&serde_json::json!({"flags": ""}));
        assert!(st.objects_list().is_empty(), "an empty string removes them");
        st.apply(&serde_json::json!({"flags": "Flag1~1~1~2~3"}));
        st.apply(&serde_json::json!({"objects": {}, "gameTime": 6}));
        assert!(st.objects_list().is_empty(), "a tick without flags: the last one was removed");
    }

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
    fn visuals_are_replaced_each_frame() {
        let mut s = RoomState::new("W1N1");
        s.apply(&json!({"visual": "{\"t\":\"c\",\"x\":1,\"y\":2}\n"}));
        assert_eq!(s.visual, "{\"t\":\"c\",\"x\":1,\"y\":2}\n");
        s.apply(&json!({"objects": {}}));
        assert!(!s.visual.is_empty(), "a frame without the field keeps the drawing");
        s.apply(&json!({"visual": ""}));
        assert!(s.visual.is_empty(), "an empty field clears it");
    }

    #[test]
    fn scores() {
        let quiet = vec![json!({"type":"source","_id":"s"})];
        let (s, _) = score_room("W1N1", &quiet, Some("me"), None, &Weights::default());
        assert_eq!(s.score, 0.0);

        let own = vec![
            json!({"type":"controller","user":"me","_id":"c"}),
            json!({"type":"creep","user":"me","_id":"a"}),
            json!({"type":"extension","user":"me","_id":"e1"}),
        ];
        let (s1, memo) = score_room("W2N2", &own, Some("me"), None, &Weights::default());
        assert_eq!(s1.reasons, vec!["1 creeps", "own room"]);
        let mut grown = own.clone();
        grown.push(json!({"type":"extension","user":"me","_id":"e2"}));
        let (s2, _) = score_room("W2N2", &grown, Some("me"), Some(&memo), &Weights::default());
        assert!(s2.score > s1.score);
        assert!(s2.reasons.contains(&"1 new structures".to_string()));

        let fight = vec![
            json!({"type":"creep","user":"a","_id":"1"}),
            json!({"type":"creep","user":"b","_id":"2"}),
            json!({"type":"creep","user":"3","_id":"k"}),
        ];
        let (s3, _) = score_room("W3N3", &fight, Some("me"), None, &Weights::default());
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

#[cfg(test)]
mod settings_tests {
    use super::*;
    use crate::events::{from_console_line, Event, Source};

    #[test]
    fn presets_change_the_order() {
        let fight = vec![
            serde_json::json!({"type":"creep","user":"a","_id":"1"}),
            serde_json::json!({"type":"creep","user":"b","_id":"2"}),
        ];
        let own = vec![
            serde_json::json!({"type":"controller","user":"me","_id":"c"}),
            serde_json::json!({"type":"creep","user":"me","_id":"x"}),
        ];
        let combat = Preset::Combat.weights().unwrap();
        let empire = Preset::Empire.weights().unwrap();
        let s = |o: &[serde_json::Value], w: &Weights| score_room("R", o, Some("me"), None, w).0.score;
        assert!(s(&fight, &combat) > s(&own, &combat));
        assert!(s(&own, &empire) > 30.0 && s(&own, &empire) > s(&own, &combat));
    }

    #[test]
    fn pinned_excluded_autopilot_tour() {
        let mut cfg = FishbowlConfig { pinned: vec!["W9N9".into()], excluded: vec!["A".into()], ..Default::default() };
        let mut c = Chooser::default();
        c.apply(&cfg);
        let t0 = Instant::now();
        c.set_scores(vec![Scored { room: "A".into(), score: 500.0, reasons: vec![] }, Scored { room: "B".into(), score: 5.0, reasons: vec![] }]);
        let rank: Vec<_> = c.ranking(t0).into_iter().map(|r| r.0).collect();
        assert_eq!(rank, vec!["W9N9", "B"], "excluded A is gone, pinned W9N9 floats at the floor");
        assert_eq!(c.next(t0).unwrap().room, "W9N9");
        c.autopilot = false;
        assert!(c.next(t0 + Duration::from_secs(600)).is_none(), "autopilot off: no change");
        c.autopilot = true;
        cfg.preset = Preset::Tour;
        cfg.excluded.clear();
        c.apply(&cfg);
        assert_eq!(c.effective("A", t0), PINNED_FLOOR);
        assert_eq!(c.effective("B", t0), PINNED_FLOOR, "tour: every candidate the same");
    }

    #[test]
    fn boosts_from_kinds_rules_and_weight() {
        let cfg = FishbowlConfig {
            rules: vec![BoostRule { name: "raid".into(), pattern: r"Launching attack on (?P<room>[WE]\d+[NS]\d+)".into(), boost: 120.0 }],
            ..Default::default()
        };
        cfg.validate().unwrap();
        let m = BoostMatcher::new(&cfg);
        let attack = Event::new(Source::Game, "attack", Some("W1N1"), "x");
        assert_eq!(m.matches(&attack), vec![("W1N1".into(), 200.0, "attack".into())]);
        let log = from_console_line("log", "tick 5: Launching attack on W7N3 with 4 creeps");
        assert_eq!(m.matches(&log), vec![("W7N3".into(), 120.0, "raid".into())]);
        let focus = from_console_line("log", r#"@stillsuit {"type":"focus","room":"W2N2","weight":40}"#);
        assert_eq!(m.matches(&focus), vec![("W2N2".into(), 40.0, "focus".into())]);
        assert!(m.matches(&from_console_line("log", "nothing")).is_empty());
    }

    #[test]
    fn rules_need_a_room_group() {
        let bad = FishbowlConfig { rules: vec![BoostRule { name: "x".into(), pattern: "attack".into(), boost: 1.0 }], ..Default::default() };
        assert!(bad.validate().unwrap_err().to_string().contains("(?P<room>"));
        let bad = FishbowlConfig { pinned: vec!["nowhere".into()], ..Default::default() };
        assert!(bad.validate().is_err());
    }

    #[test]
    fn own_rooms_both_formats() {
        let private = serde_json::json!({"ok":1,"rooms":["W1N4"],"reservations":["W2N4"]});
        assert_eq!(parse_own_rooms(&private, None), vec!["W1N4", "W2N4"]);
        let mmo = serde_json::json!({"ok":1,"shards":{"shard0":[],"shard3":["W6N8","W6N9"]},"reservations":{"shard3":["W7N8"]}});
        assert_eq!(parse_own_rooms(&mmo, Some("shard3")), vec!["W6N8", "W6N9", "W7N8"]);
        assert!(parse_own_rooms(&mmo, Some("shard1")).is_empty());
    }

    #[test]
    fn declared_rooms_from_protocol() {
        let e = from_console_line("log", r#"@stillsuit {"type":"rooms","remote":["W1N2","W1N3"],"operations":["W5N5","bad"]}"#);
        assert_eq!(declared_rooms(&e), vec!["W1N2", "W1N3", "W5N5"]);
    }

    #[test]
    fn config_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let c = FishbowlConfig { preset: Preset::Custom, pinned: vec!["W1N1".into()], ..Default::default() };
        let text = toml::to_string_pretty(&c).unwrap();
        let back: FishbowlConfig = toml::from_str(&text).unwrap();
        assert_eq!(back, c);
        assert_eq!(toml::from_str::<FishbowlConfig>("preset = \"combat\"").unwrap().min_dwell, 12, "missing keys take defaults");
        let _ = dir;
    }
}
