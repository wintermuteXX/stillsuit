//! What the official server tells about rooms on the world map, read for real. Not run by default:
//!
//! `STILLSUIT_LIVE_MMO=<MMO profile> cargo test -p stillsuit-core --test live worldmap:: -- --ignored --nocapture`
//!
//! Uses one map request of the 60 an hour and one room-objects request. Prints keys and counts only, no names.

use std::collections::BTreeSet;

use serde_json::{json, Value};
use stillsuit_core::{profile::Profiles, rooms, secrets::Keyring, session::Session, worldmap};

fn keys(v: &Value) -> String {
    v.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>().join(",")).unwrap_or_default()
}

#[tokio::test]
#[ignore]
async fn map_stats_and_room_objects() {
    let name = std::env::var("STILLSUIT_LIVE_MMO").expect("set STILLSUIT_LIVE_MMO to an MMO profile");
    let profiles = Profiles::load().unwrap();
    let (name, p) = profiles.resolve(Some(&name)).unwrap();
    let s = Session::open(&name, p, &Keyring).await.unwrap();
    let me = s.me().await.unwrap();
    let mine = s.get(&format!("/api/user/rooms?id={}", me.id)).await.unwrap();
    let (shard, room) = mine["shards"]
        .as_object()
        .unwrap()
        .iter()
        .find_map(|(sh, r)| r.as_array().and_then(|a| a.first()).and_then(|r| r.as_str()).map(|r| (sh.clone(), r.to_string())))
        .expect("a room");
    let (bx, by) = worldmap::block_of(rooms::parse(&room).unwrap());
    let names = worldmap::block_rooms(bx, by);

    let v = s.post("/api/game/map-stats", &json!({ "rooms": names, "statName": "minerals0", "shard": shard })).await.unwrap();
    println!("top keys: {}", keys(&v));
    let stats = v["stats"].as_object().unwrap();
    let mut room_keys = BTreeSet::new();
    let mut mineral_keys = BTreeSet::new();
    let mut types = BTreeSet::new();
    let mut with_mineral = 0;
    for st in stats.values() {
        for k in st.as_object().into_iter().flat_map(|o| o.keys()) {
            room_keys.insert(k.clone());
        }
        if let Some(m) = st.get("minerals0") {
            with_mineral += 1;
            for k in m.as_object().into_iter().flat_map(|o| o.keys()) {
                mineral_keys.insert(k.clone());
            }
            if let Some(t) = m["type"].as_str() {
                types.insert(t.to_string());
            }
        }
    }
    println!("rooms {}, keys per room {room_keys:?}", stats.len());
    println!("with minerals0 {with_mineral}, its keys {mineral_keys:?}, types {types:?}");
    if let Some(st) = stats.values().find(|s| s.get("minerals0").is_some()) {
        println!("one minerals0: {}", st["minerals0"]);
    }
    // The invaders (NPC, user id "2"): their name as the server gives it, and how many rooms they hold here.
    let npc = stats.values().filter(|st| st["own"]["user"] == "2").count();
    println!("rooms of user 2: {npc}, its name {}", v["users"]["2"]["username"]);
    println!("users entry keys: {}", v["users"].as_object().and_then(|o| o.values().next()).map(keys).unwrap_or_default());

    let o = s.get(&format!("/api/game/room-objects?room={room}&shard={shard}")).await.unwrap();
    let objs = o["objects"].as_array().cloned().unwrap_or_default();
    let count = |t: &str| objs.iter().filter(|x| x["type"] == t).count();
    println!("room-objects: {} objects, sources {}, minerals {}, top keys {}", objs.len(), count("source"), count("mineral"), keys(&o));
}
