//! Acting in a room by hand, as the official client does: flags, construction sites, safe mode, unclaiming,
//! destroying a structure, killing a creep, placing the first spawn, respawning.
//!
//! Endpoints and bodies as the server code takes them (`backend/lib/game/api/game.js`, `user.js`;
//! `common/lib/system.js` for the intents): `create-flag {room, x, y, name, color, secondaryColor}` (colours 1–10; a
//! flag of the same name elsewhere is moved), `change-flag-color {room, name, color, secondaryColor}`,
//! `remove-flag {room, name}`, `create-construction {room, x, y, structureType, name?}` (1–48),
//! `add-object-intent {_id, room, name, intent}`: on the room (`_id: "room"`) `removeConstructionSite` and
//! `destroyStructure` with `[{roomName, id}]`; on an object `suicide` (creep), `activateSafeMode` and `unclaim`
//! (controller) with `{}`. `place-spawn {room, x, y, name}` (only without any objects), `user/respawn {}`. On the
//! MMO every body also names the shard. Intents act in the next tick.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{profile::valid_room_name, session::Session, Error, Result};

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RoomAction {
    CreateFlag { room: String, x: u8, y: u8, name: String, color: u8, secondary: u8 },
    ChangeFlagColor { room: String, name: String, color: u8, secondary: u8 },
    RemoveFlag { room: String, name: String },
    CreateConstruction { room: String, x: u8, y: u8, structure: String, name: Option<String> },
    RemoveConstruction { room: String, id: String },
    Destroy { room: String, id: String },
    Suicide { room: String, id: String },
    SafeMode { room: String, id: String },
    Unclaim { room: String, id: String },
    PlaceSpawn { room: String, x: u8, y: u8, name: String },
    Respawn,
}

/// What can be built (the game's CONSTRUCTION_COST keys).
pub const STRUCTURES: [&str; 16] = [
    "spawn", "extension", "road", "constructedWall", "rampart", "link", "storage", "tower", "observer", "powerSpawn",
    "extractor", "lab", "terminal", "container", "nuker", "factory",
];

fn bad(what: String) -> Error {
    Error::Profile(what)
}

fn room(r: &str) -> Result<String> {
    if valid_room_name(r) {
        Ok(r.to_string())
    } else {
        Err(bad(format!("not a room: {r:?}")))
    }
}

fn object_id(id: &str) -> Result<String> {
    if !id.is_empty() && id.len() <= 40 && id.chars().all(|c| c.is_ascii_hexdigit()) {
        Ok(id.to_string())
    } else {
        Err(bad(format!("not an object id: {id:?}")))
    }
}

/// Flag and spawn names: what the server takes (flags up to 60, spawns up to 50 characters), no control characters.
fn name(n: &str, max: usize) -> Result<String> {
    let n = n.trim();
    if n.is_empty() || n.chars().count() > max || n.chars().any(char::is_control) {
        return Err(bad(format!("not a usable name: {n:?}")));
    }
    Ok(n.to_string())
}

fn color(c: u8) -> Result<u8> {
    if (1..=10).contains(&c) {
        Ok(c)
    } else {
        Err(bad(format!("flag colour {c} is not 1–10")))
    }
}

/// The request for an action: path and body (without the shard).
pub fn request(a: &RoomAction) -> Result<(&'static str, Value)> {
    let inner = |x: u8, y: u8| if (1..=48).contains(&x) && (1..=48).contains(&y) { Ok(()) } else { Err(bad(format!("{x}, {y} is not inside the room"))) };
    let intent = |r: &str, id: &str, what: &str| -> Result<(&'static str, Value)> {
        Ok(("/api/game/add-object-intent", json!({ "_id": object_id(id)?, "room": room(r)?, "name": what, "intent": {} })))
    };
    let room_intent = |r: &str, id: &str, what: &str| -> Result<(&'static str, Value)> {
        let r = room(r)?;
        Ok(("/api/game/add-object-intent", json!({ "_id": "room", "room": r, "name": what, "intent": [{ "roomName": r, "id": object_id(id)? }] })))
    };
    Ok(match a {
        RoomAction::CreateFlag { room: r, x, y, name: n, color: c, secondary } => {
            if *x > 49 || *y > 49 {
                return Err(bad(format!("{x}, {y} is not in the room")));
            }
            ("/api/game/create-flag", json!({ "room": room(r)?, "x": x, "y": y, "name": name(n, 60)?, "color": color(*c)?, "secondaryColor": color(*secondary)? }))
        }
        RoomAction::ChangeFlagColor { room: r, name: n, color: c, secondary } => {
            ("/api/game/change-flag-color", json!({ "room": room(r)?, "name": name(n, 60)?, "color": color(*c)?, "secondaryColor": color(*secondary)? }))
        }
        RoomAction::RemoveFlag { room: r, name: n } => ("/api/game/remove-flag", json!({ "room": room(r)?, "name": name(n, 60)? })),
        RoomAction::CreateConstruction { room: r, x, y, structure, name: n } => {
            inner(*x, *y)?;
            if !STRUCTURES.contains(&structure.as_str()) {
                return Err(bad(format!("cannot build {structure:?}")));
            }
            let mut body = json!({ "room": room(r)?, "x": x, "y": y, "structureType": structure });
            match (structure.as_str(), n) {
                ("spawn", Some(n)) => body["name"] = json!(name(n, 50)?),
                ("spawn", None) => return Err(bad("a spawn needs a name".into())),
                _ => {}
            }
            ("/api/game/create-construction", body)
        }
        RoomAction::RemoveConstruction { room: r, id } => room_intent(r, id, "removeConstructionSite")?,
        RoomAction::Destroy { room: r, id } => room_intent(r, id, "destroyStructure")?,
        RoomAction::Suicide { room: r, id } => intent(r, id, "suicide")?,
        RoomAction::SafeMode { room: r, id } => intent(r, id, "activateSafeMode")?,
        RoomAction::Unclaim { room: r, id } => intent(r, id, "unclaim")?,
        RoomAction::PlaceSpawn { room: r, x, y, name: n } => {
            inner(*x, *y)?;
            ("/api/game/place-spawn", json!({ "room": room(r)?, "x": x, "y": y, "name": name(n, 50)? }))
        }
        RoomAction::Respawn => ("/api/user/respawn", json!({})),
    })
}

/// Sends an action. The server answers `{ok: 1}` (or an error, e.g. "flags limit exceeded", "too many", "invalid
/// location"); intents then act in the next tick.
pub async fn run(s: &Session, a: &RoomAction) -> Result<Value> {
    let (path, mut body) = request(a)?;
    if let (Some(sh), false) = (&s.shard, matches!(a, RoomAction::Respawn)) {
        body["shard"] = json!(sh);
    }
    s.post(path, &body).await
}

/// The player's state in the world: "normal" (has rooms), "lost" (lost them all), "empty" (no spawn yet: may place
/// one).
pub async fn world_status(s: &Session) -> Result<String> {
    let v = s.get("/api/user/world-status").await?;
    Ok(v["status"].as_str().unwrap_or("normal").to_string())
}

/// A free flag name ("Flag1", "Flag2", …) from the server.
pub async fn flag_name(s: &Session) -> Result<String> {
    let mut body = json!({});
    if let Some(sh) = &s.shard {
        body["shard"] = json!(sh);
    }
    let v = s.post("/api/game/gen-unique-flag-name", &body).await?;
    v["name"].as_str().map(String::from).ok_or_else(|| Error::Api("no flag name in the answer".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests() {
        let (p, b) = request(&RoomAction::CreateFlag { room: "W1N1".into(), x: 25, y: 30, name: "Flag1".into(), color: 1, secondary: 10 }).unwrap();
        assert_eq!(p, "/api/game/create-flag");
        assert_eq!(b, json!({"room": "W1N1", "x": 25, "y": 30, "name": "Flag1", "color": 1, "secondaryColor": 10}));
        let (_, b) = request(&RoomAction::RemoveConstruction { room: "W1N1".into(), id: "5f3a".into() }).unwrap();
        assert_eq!(b, json!({"_id": "room", "room": "W1N1", "name": "removeConstructionSite", "intent": [{"roomName": "W1N1", "id": "5f3a"}]}));
        let (_, b) = request(&RoomAction::Unclaim { room: "W1N1".into(), id: "ab12".into() }).unwrap();
        assert_eq!(b, json!({"_id": "ab12", "room": "W1N1", "name": "unclaim", "intent": {}}));
        let (p, b) = request(&RoomAction::CreateConstruction { room: "E3S4".into(), x: 10, y: 11, structure: "spawn".into(), name: Some("Spawn2".into()) }).unwrap();
        assert_eq!(p, "/api/game/create-construction");
        assert_eq!(b["name"], "Spawn2");
        assert_eq!(request(&RoomAction::Respawn).unwrap().0, "/api/user/respawn");
    }

    #[test]
    fn refuses_bad_values() {
        assert!(request(&RoomAction::CreateFlag { room: "W1N1".into(), x: 50, y: 1, name: "a".into(), color: 1, secondary: 1 }).is_err());
        assert!(request(&RoomAction::CreateFlag { room: "W1N1".into(), x: 1, y: 1, name: "a".into(), color: 0, secondary: 1 }).is_err());
        assert!(request(&RoomAction::CreateFlag { room: "W1N1".into(), x: 1, y: 1, name: " ".into(), color: 1, secondary: 1 }).is_err());
        assert!(request(&RoomAction::CreateConstruction { room: "W1N1".into(), x: 0, y: 5, structure: "road".into(), name: None }).is_err(), "edge");
        assert!(request(&RoomAction::CreateConstruction { room: "W1N1".into(), x: 5, y: 5, structure: "invaderCore".into(), name: None }).is_err());
        assert!(request(&RoomAction::CreateConstruction { room: "W1N1".into(), x: 5, y: 5, structure: "spawn".into(), name: None }).is_err());
        assert!(request(&RoomAction::Suicide { room: "W1N1".into(), id: "x\"y".into() }).is_err());
        assert!(request(&RoomAction::RemoveFlag { room: "W1N1/../x".into(), name: "a".into() }).is_err());
        let a: RoomAction = serde_json::from_value(json!({"kind": "safe_mode", "room": "W1N1", "id": "ab"})).unwrap();
        assert_eq!(a, RoomAction::SafeMode { room: "W1N1".into(), id: "ab".into() });
    }
}
