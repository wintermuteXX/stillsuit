//! Players for the world map's search.
//! - [`known`]: who holds rooms on the part of the map read so far, for suggestions while typing.
//! - [`find`]: any player by name, `GET /api/user/find?username=` (upper and lower case do not matter), then
//!   `GET /api/user/rooms?id=` for their rooms on every shard. For a name nobody has, private servers say "user not
//!   found"; the MMO fails with a TypeError of its own (seen 2026-12-31).

use std::collections::BTreeMap;

use serde::Serialize;

use crate::{
    session::{gcl_level, Session},
    shards,
    worldmap::MapBlock,
    Error, Result,
};

/// A player on the part of the map read so far.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct KnownPlayer {
    pub name: String,
    pub owned: Vec<String>,
    pub reserved: Vec<String>,
}

/// The players of these blocks, by name.
pub fn known(blocks: &[MapBlock]) -> Vec<KnownPlayer> {
    let mut all: BTreeMap<&str, (Vec<String>, Vec<String>)> = BTreeMap::new();
    for r in blocks.iter().flat_map(|b| &b.rooms) {
        let Some(owner) = &r.owner else { continue };
        let n = all.entry(owner).or_default();
        if r.level == Some(0) { &mut n.1 } else { &mut n.0 }.push(r.room.clone());
    }
    all.into_iter().map(|(name, (owned, reserved))| KnownPlayer { name: name.into(), owned, reserved }).collect()
}

/// A player's rooms on one shard (none: a server without shards).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PlayerRooms {
    pub shard: Option<String>,
    pub owned: Vec<String>,
    pub reserved: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Player {
    /// As the server writes it.
    pub name: String,
    pub gcl: Option<u32>,
    /// Only the shards with rooms.
    pub places: Vec<PlayerRooms>,
}

fn nobody(e: &Error) -> bool {
    matches!(e, Error::Api(m) if m.contains("not found") || m.starts_with("TypeError"))
}

/// The player of this name; None if there is none.
pub async fn find(s: &Session, name: &str) -> Result<Option<Player>> {
    let name = name.trim();
    if name.is_empty() || name.len() > 100 {
        return Ok(None);
    }
    let v = match s.get(&format!("/api/user/find?username={}", crate::memory::encode(name))).await {
        Ok(v) => v,
        Err(e) if nobody(&e) => return Ok(None),
        Err(e) => return Err(e),
    };
    let user = &v["user"];
    let (Some(id), Some(name)) = (user["_id"].as_str(), user["username"].as_str()) else { return Ok(None) };
    let rooms = s.get(&format!("/api/user/rooms?id={}", crate::memory::encode(id))).await?;
    let mut names: Vec<Option<String>> = ["shards", "reservations"].iter().filter_map(|k| rooms[k].as_object()).flat_map(|o| o.keys().cloned().map(Some)).collect();
    names.sort();
    names.dedup();
    if names.is_empty() {
        names.push(None);
    }
    let places = names
        .into_iter()
        .map(|shard| PlayerRooms { owned: shards::own_rooms(&rooms, shard.as_deref()), reserved: shards::reserved_rooms(&rooms, shard.as_deref()), shard })
        .filter(|p| !p.owned.is_empty() || !p.reserved.is_empty())
        .collect();
    Ok(Some(Player { name: name.into(), gcl: user["gcl"].as_f64().map(|g| gcl_level(g).0), places }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{api::tests::limit_server, session::tests::session};
    use serde_json::json;

    fn answer(body: &str) -> String {
        format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len())
    }

    #[test]
    fn players_of_the_map() {
        let names: Vec<String> = ["W1N1", "W2N1", "W3N1", "W4N1"].map(String::from).into();
        let v = json!({"stats": {
            "W1N1": {"status": "normal", "own": {"user": "b", "level": 8}}, "W2N1": {"status": "normal", "own": {"user": "b", "level": 0}},
            "W3N1": {"status": "normal", "own": {"user": "a", "level": 1}}, "W4N1": {"status": "normal"}},
            "users": {"a": {"username": "Alpha"}, "b": {"username": "Beta"}}});
        let block = MapBlock { at: 0, rooms: crate::worldmap::parse(&v, &names, 0), problem: None };
        let k = |name: &str, owned: &[&str], reserved: &[&str]| KnownPlayer {
            name: name.into(),
            owned: owned.iter().map(|r| r.to_string()).collect(),
            reserved: reserved.iter().map(|r| r.to_string()).collect(),
        };
        assert_eq!(known(&[block]), vec![k("Alpha", &["W3N1"], &[]), k("Beta", &["W1N1"], &["W2N1"])]);
        assert_eq!(known(&[]), vec![]);
    }

    #[tokio::test]
    async fn finds_a_player_on_every_shard() {
        let (base, seen) = limit_server(|path| match path {
            "/api/user/find?username=some%20one" => answer(r#"{"ok":1,"user":{"_id":"u1","username":"Some One","gcl":7000000}}"#),
            "/api/user/rooms?id=u1" => answer(r#"{"ok":1,"shards":{"shard0":[],"shard1":["E5S5"],"shard3":["W1N1","W2N1"]},"reservations":{"shard2":["W9N9"],"shard3":["W3N1"]}}"#),
            "/api/user/find?username=local" => answer(r#"{"ok":1,"user":{"_id":"u2","username":"local"}}"#),
            "/api/user/rooms?id=u2" => answer(r#"{"ok":1,"rooms":["W7N7"]}"#),
            "/api/user/find?username=busy" => answer(r#"{"error":"rate limit"}"#),
            "/api/user/find?username=nobody" => answer(r#"{"error":"user not found"}"#),
            _ => answer(r#"{"error":"TypeError: Cannot read properties of null (reading 'steam')"}"#),
        });
        let s = session(&base, false);
        let place = |shard: Option<&str>, owned: &[&str], reserved: &[&str]| PlayerRooms {
            shard: shard.map(String::from),
            owned: owned.iter().map(|r| r.to_string()).collect(),
            reserved: reserved.iter().map(|r| r.to_string()).collect(),
        };
        let p = find(&s, " some one ").await.unwrap().unwrap();
        assert_eq!((p.name.as_str(), p.gcl), ("Some One", Some(3)));
        assert_eq!(p.places, vec![place(Some("shard1"), &["E5S5"], &[]), place(Some("shard2"), &[], &["W9N9"]), place(Some("shard3"), &["W1N1", "W2N1"], &["W3N1"])]);
        assert_eq!(find(&s, "local").await.unwrap().unwrap().places, vec![place(None, &["W7N7"], &[])]);
        assert_eq!(find(&s, "nobody").await.unwrap(), None);
        assert_eq!(find(&s, "mmo-nobody").await.unwrap(), None);
        assert!(find(&s, "busy").await.is_err(), "another error is no \"nobody\"");
        let asked = seen.lock().unwrap().len();
        assert_eq!(find(&s, "  ").await.unwrap(), None);
        assert_eq!(seen.lock().unwrap().len(), asked, "nothing typed: nothing asked");
    }
}
