//! Room actions against a real private server, with a throwaway player. Not run by default; never against the MMO:
//!
//! `STILLSUIT_LIVE_PROFILE=<private profile of a new player> cargo test -p stillsuit-core --test live_actions -- --ignored --nocapture`
//!
//! Plays a whole life: places the first spawn, a flag (recoloured, removed), a construction site (removed), spawns a
//! creep and kills it, tries safe mode (already on after the first spawn), destroys the spawn, unclaims, respawns.

use std::time::Duration;

use serde_json::{json, Value};
use stillsuit_core::{
    actions::{self, RoomAction},
    profile::Profiles,
    secrets::Keyring,
    session::Session,
};

async fn session() -> Session {
    let name = std::env::var("STILLSUIT_LIVE_PROFILE").expect("set STILLSUIT_LIVE_PROFILE to a private-server profile");
    let profiles = Profiles::load().unwrap();
    let (name, p) = profiles.resolve(Some(&name)).unwrap();
    assert!(!p.url.contains("screeps.com"), "never against the MMO");
    Session::open(&name, p, &Keyring).await.unwrap()
}

async fn objects(s: &Session, room: &str) -> Vec<Value> {
    s.get(&format!("/api/game/room-objects?room={room}")).await.unwrap()["objects"].as_array().cloned().unwrap_or_default()
}

/// Waits (up to a minute) until `ok` holds for the room's objects.
async fn until(s: &Session, room: &str, what: &str, ok: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    for _ in 0..60 {
        let o = objects(s, room).await;
        if ok(&o) {
            println!("  {what}: yes");
            return o;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    panic!("timed out waiting for: {what}");
}

/// A room nobody owns with a controller, and a plain spot with plain around it.
async fn free_spot(s: &Session) -> (String, u8, u8) {
    for y in 1..9 {
        for x in 1..9 {
            for (h, v) in [("W", "N"), ("E", "N"), ("W", "S"), ("E", "S")] {
                let room = format!("{h}{x}{v}{y}");
                let objs = objects(s, &room).await;
                let Some(c) = objs.iter().find(|o| o["type"] == "controller") else { continue };
                if c["user"].is_string() || objs.iter().any(|o| o["user"].is_string()) {
                    continue;
                }
                let t = s.get(&format!("/api/game/room-terrain?room={room}&encoded=1")).await.unwrap();
                let terrain = t["terrain"][0]["terrain"].as_str().unwrap_or_default().as_bytes().to_vec();
                if terrain.len() != 2500 {
                    continue;
                }
                let free = |x: i32, y: i32| terrain[(y * 50 + x) as usize] == b'0' && !objs.iter().any(|o| o["x"] == x && o["y"] == y);
                for sy in 10..40 {
                    for sx in 10..40 {
                        if (-2..=2).all(|dy| (-2..=2).all(|dx| free(sx + dx, sy + dy))) && free(sx, sy + 4) {
                            return (room, sx as u8, sy as u8);
                        }
                    }
                }
            }
        }
    }
    panic!("no free room found");
}

#[tokio::test]
#[ignore]
async fn a_whole_life() {
    let s = session().await;
    let me = s.me().await.unwrap();
    let mine = |o: &Value| o["user"] == me.id.as_str();
    let run = |a: RoomAction| {
        let s = &s;
        async move { actions::run(s, &a).await }
    };

    let st = actions::world_status(&s).await.unwrap();
    println!("world status: {st}");
    if st != "empty" {
        run(RoomAction::Respawn).await.unwrap();
        assert_eq!(actions::world_status(&s).await.unwrap(), "empty", "respawned first");
    }
    let (room, x, y) = free_spot(&s).await;
    println!("room {room}, spot {x},{y}");

    run(RoomAction::PlaceSpawn { room: room.clone(), x, y, name: "Spawn1".into() }).await.unwrap();
    let objs = until(&s, &room, "spawn placed", |o| o.iter().any(|o| o["type"] == "spawn" && mine(o))).await;
    assert_eq!(actions::world_status(&s).await.unwrap(), "normal");
    let ctrl = objs.iter().find(|o| o["type"] == "controller").unwrap();
    let ctrl_id = ctrl["_id"].as_str().unwrap().to_string();
    assert!(ctrl["safeMode"].as_u64().is_some(), "a first spawn comes with safe mode");

    // Flags: a free name, placed, recoloured, removed (the next free name tells).
    let f = actions::flag_name(&s).await.unwrap();
    run(RoomAction::CreateFlag { room: room.clone(), x: x + 3, y, name: f.clone(), color: 1, secondary: 2 }).await.unwrap();
    assert_ne!(actions::flag_name(&s).await.unwrap(), f, "the name is taken now");
    run(RoomAction::ChangeFlagColor { room: room.clone(), name: f.clone(), color: 5, secondary: 5 }).await.unwrap();
    run(RoomAction::RemoveFlag { room: room.clone(), name: f.clone() }).await.unwrap();
    assert_eq!(actions::flag_name(&s).await.unwrap(), f, "free again");
    println!("  flag placed, recoloured, removed");

    // A construction site, removed again.
    run(RoomAction::CreateConstruction { room: room.clone(), x, y: y + 4, structure: "road".into(), name: None }).await.unwrap();
    let objs = until(&s, &room, "road site", |o| o.iter().any(|o| o["type"] == "constructionSite")).await;
    let site = objs.iter().find(|o| o["type"] == "constructionSite").unwrap()["_id"].as_str().unwrap().to_string();
    run(RoomAction::RemoveConstruction { room: room.clone(), id: site }).await.unwrap();
    until(&s, &room, "site removed", |o| !o.iter().any(|o| o["type"] == "constructionSite")).await;

    // A creep (spawned through the console, which runs in the player's tick: it needs code), killed.
    s.post("/api/user/code", &json!({ "branch": "default", "modules": { "main": "module.exports.loop = function () {};" } })).await.unwrap();
    tokio::time::sleep(Duration::from_secs(3)).await;
    s.console("Game.spawns.Spawn1.spawnCreep([MOVE], 'c1')").await.unwrap();
    let objs = until(&s, &room, "creep spawned", |o| o.iter().any(|o| o["type"] == "creep" && !o["spawning"].as_bool().unwrap_or(false))).await;
    let creep = objs.iter().find(|o| o["type"] == "creep").unwrap()["_id"].as_str().unwrap().to_string();
    run(RoomAction::Suicide { room: room.clone(), id: creep }).await.unwrap();
    until(&s, &room, "creep gone", |o| !o.iter().any(|o| o["type"] == "creep")).await;

    // Safe mode is on already: the server says so.
    let e = run(RoomAction::SafeMode { room: room.clone(), id: ctrl_id.clone() }).await.unwrap_err();
    println!("  safe mode again: {e}");
    assert!(e.to_string().contains("safe mode active already"), "{e}");

    // Destroy the spawn, unclaim, respawn.
    let spawn = objects(&s, &room).await.into_iter().find(|o| o["type"] == "spawn").unwrap()["_id"].as_str().unwrap().to_string();
    run(RoomAction::Destroy { room: room.clone(), id: spawn }).await.unwrap();
    until(&s, &room, "spawn destroyed", |o| !o.iter().any(|o| o["type"] == "spawn")).await;
    run(RoomAction::Unclaim { room: room.clone(), id: ctrl_id }).await.unwrap();
    until(&s, &room, "unclaimed", |o| o.iter().any(|o| o["type"] == "controller" && o["user"].is_null())).await;
    run(RoomAction::Respawn).await.unwrap();
    assert_eq!(actions::world_status(&s).await.unwrap(), "empty");
    println!("  respawned");
}
