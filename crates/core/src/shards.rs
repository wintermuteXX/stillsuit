//! The MMO's shards: which ones a player uses (rooms there, or CPU given to them) and a colour for each, so the app
//! can tell them apart. Private servers have one world and no shard names: for them the list is empty.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;

use crate::{session::Session, Result};

/// Colours handed out to shards in turn. No green, red or orange: those mean ok, error and warning in the app.
pub const PALETTE: [&str; 6] = ["#f0b43c", "#5aa9e6", "#b18cf0", "#3fc1b0", "#f07aa8", "#a7b4c2"];

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ShardUse {
    pub name: String,
    /// Rooms the player owns there.
    pub rooms: usize,
    /// Rooms the player reserves there.
    pub reserved: usize,
    /// CPU the player gave this shard (`cpuShard`), if the server says.
    pub cpu: Option<f64>,
    /// Owns or reserves rooms there, or has CPU there.
    pub in_use: bool,
    /// The user's colour, or one from [`PALETTE`].
    pub color: String,
}

/// `#4cc38a`: what may be stored as a shard colour.
pub fn valid_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|ch| ch.is_ascii_hexdigit())
}

/// The room names in a part of the `/api/user/rooms` answer: a list (private servers), or one per shard (MMO and
/// season), of which `shard` picks one and None takes all.
fn names(part: &Value, shard: Option<&str>) -> Vec<String> {
    let list = |v: &Value| -> Vec<String> { v.as_array().into_iter().flatten().filter_map(|r| r.as_str().map(String::from)).collect() };
    match (part, shard) {
        (Value::Object(o), Some(s)) => o.get(s).map(list).unwrap_or_default(),
        (Value::Object(o), None) => o.values().flat_map(list).collect(),
        _ => list(part),
    }
}

/// The player's own rooms in the `/api/user/rooms` answer: private servers say `{rooms: […]}`, the MMO and the season
/// `{shards: {shard3: […]}}`.
pub fn own_rooms(v: &Value, shard: Option<&str>) -> Vec<String> {
    names(if v["shards"].is_object() { &v["shards"] } else { &v["rooms"] }, shard)
}

/// The rooms the player reserves (`reservations`, in either form).
pub fn reserved_rooms(v: &Value, shard: Option<&str>) -> Vec<String> {
    names(&v["reservations"], shard)
}

/// The own rooms of every shard (MMO, season), or of the one world without a shard name. None if the answer has no
/// rooms at all, which is not the same as a player without rooms.
pub fn own_rooms_everywhere(v: &Value) -> Option<Vec<(Option<String>, Vec<String>)>> {
    if let Some(shards) = v["shards"].as_object() {
        return Some(shards.keys().map(|s| (Some(s.clone()), own_rooms(v, Some(s)))).collect());
    }
    v["rooms"].is_array().then(|| vec![(None, own_rooms(v, None))])
}

/// From `/api/auth/me` and `/api/user/rooms`: every shard either names, in name order. Empty when the rooms answer
/// has no shards (a private server).
pub fn parse(me: &Value, rooms: &Value, colors: &BTreeMap<String, String>) -> Vec<ShardUse> {
    let Some(owned) = rooms["shards"].as_object() else { return vec![] };
    let count = |v: &Value, shard: &str| v[shard].as_array().map(Vec::len).unwrap_or(0);
    let mut names: Vec<String> = owned.keys().cloned().collect();
    if let Some(cpu) = me["cpuShard"].as_object() {
        names.extend(cpu.keys().cloned());
    }
    names.sort();
    names.dedup();
    let mut out: Vec<ShardUse> = names
        .into_iter()
        .map(|name| {
            let owned = count(&rooms["shards"], &name);
            let reserved = count(&rooms["reservations"], &name);
            let cpu = me["cpuShard"][&name].as_f64();
            ShardUse { in_use: owned + reserved > 0 || cpu.unwrap_or(0.0) > 0.0, name, rooms: owned, reserved, cpu, color: String::new() }
        })
        .collect();
    assign_colors(&mut out, colors);
    out
}

/// The user's colours first; the shards in use without one get the palette's colours not taken yet, in turn.
fn assign_colors(shards: &mut [ShardUse], colors: &BTreeMap<String, String>) {
    let mut free = PALETTE.iter().filter(|c| !colors.values().any(|u| u.eq_ignore_ascii_case(c))).cycle();
    for s in shards.iter_mut().filter(|s| s.in_use) {
        s.color = match colors.get(&s.name) {
            Some(c) => c.clone(),
            None => free.next().unwrap_or(&PALETTE[0]).to_string(),
        };
    }
    for s in shards.iter_mut().filter(|s| !s.in_use) {
        s.color = colors.get(&s.name).cloned().unwrap_or_else(|| "#8b929c".into());
    }
}

/// The shard to start on: the one with the most rooms, then the most CPU.
pub fn start(shards: &[ShardUse]) -> Option<String> {
    shards
        .iter()
        .filter(|s| s.in_use)
        .max_by(|a, b| (a.rooms + a.reserved).cmp(&(b.rooms + b.reserved)).then(a.cpu.unwrap_or(0.0).total_cmp(&b.cpu.unwrap_or(0.0))).then(b.name.cmp(&a.name)))
        .map(|s| s.name.clone())
}

/// Asks the server (two requests).
pub async fn detect(session: &Session, colors: &BTreeMap<String, String>) -> Result<Vec<ShardUse>> {
    let me = session.get("/api/auth/me").await?;
    let id = me["_id"].as_str().unwrap_or_default().to_string();
    let rooms = session.get(&format!("/api/user/rooms?id={id}")).await?;
    Ok(parse(&me, &rooms, colors))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn shards_in_use_and_colours() {
        let me = json!({"_id":"u","cpuShard":{"shard3":20,"shard1":0}});
        let rooms = json!({"ok":1,"shards":{"shard0":[],"shard1":["E5S5"],"shard2":[],"shard3":["W1N1","W2N1"]},"reservations":{"shard2":["W9N9"]}});
        let s = parse(&me, &rooms, &BTreeMap::new());
        let names: Vec<_> = s.iter().map(|s| (s.name.as_str(), s.in_use)).collect();
        assert_eq!(names, vec![("shard0", false), ("shard1", true), ("shard2", true), ("shard3", true)]);
        assert_eq!(s[3].cpu, Some(20.0));
        assert_eq!((s[1].color.as_str(), s[2].color.as_str(), s[3].color.as_str()), (PALETTE[0], PALETTE[1], PALETTE[2]));
        assert_eq!(start(&s).as_deref(), Some("shard3"));
        // A colour the user picked is kept and not handed out again.
        let mine = BTreeMap::from([("shard3".to_string(), PALETTE[0].to_string())]);
        let s = parse(&me, &rooms, &mine);
        assert_eq!((s[1].color.as_str(), s[2].color.as_str(), s[3].color.as_str()), (PALETTE[1], PALETTE[2], PALETTE[0]));
        // A private server: no shards.
        assert!(parse(&json!({"_id":"u"}), &json!({"ok":1,"rooms":["W1N1"]}), &BTreeMap::new()).is_empty());
        assert!(valid_color("#4cc38a") && !valid_color("blue") && !valid_color("#4cc38"));
    }
}
