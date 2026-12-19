//! The live world map's channel (`roomMap2`), read for real. Not run by default:
//!
//! `STILLSUIT_LIVE_PROFILE=<profile> cargo test -p stillsuit-core --test live_livemap -- --ignored --nocapture`
//!
//! Follows up to 64 rooms around the player's first room for 15 s and prints which keys came and how many rooms
//! answered: on the MMO that tells how many of these channels one connection is served. Prints no names.

use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

use stillsuit_core::{livemap, profile::Profiles, rooms, secrets::Keyring, session::Session};

#[tokio::test]
#[ignore]
async fn follows_rooms() {
    let name = std::env::var("STILLSUIT_LIVE_PROFILE").expect("set STILLSUIT_LIVE_PROFILE to a profile");
    let profiles = Profiles::load().unwrap();
    let (name, p) = profiles.resolve(Some(&name)).unwrap();
    let s = Session::open(&name, p, &Keyring).await.unwrap();
    let me = s.me().await.unwrap();
    let mine = s.get(&format!("/api/user/rooms?id={}", me.id)).await.unwrap();
    let first = mine["shards"]
        .as_object()
        .and_then(|o| o.iter().find_map(|(sh, r)| r.as_array()?.first()?.as_str().map(|r| (sh.clone(), r.to_string()))));
    let (shard, home) = match first {
        Some((sh, r)) => (if sh.is_empty() || p.shard.is_none() { None } else { Some(sh) }, r),
        None => (s.shard.clone(), "W5N5".to_string()),
    };
    let c = rooms::parse(&home).unwrap();
    let mut list = Vec::new();
    for dy in -4..=4 {
        for dx in -4..=4 {
            list.push(rooms::name(rooms::RoomXY { x: c.x + dx, y: c.y + dy }));
        }
    }
    list.truncate(livemap::MAX_ROOMS);

    let (mut ctl, mut rx) = livemap::connect(&p.url, &s.token, shard.as_deref()).await.unwrap();
    ctl.follow(&list).await.unwrap();
    let mut answered = BTreeSet::new();
    let mut frames = 0;
    let mut keys: BTreeMap<String, usize> = BTreeMap::new();
    let end = tokio::time::Instant::now() + Duration::from_secs(15);
    while let Ok(Some(f)) = tokio::time::timeout_at(end, rx.recv()).await {
        match f {
            livemap::MapFrame::Data { room, map } => {
                frames += 1;
                answered.insert(room);
                for (k, cells) in map.layers {
                    let k = if k.len() > 3 { "<user id>".to_string() } else { k };
                    *keys.entry(k).or_default() += cells.len();
                }
            }
            livemap::MapFrame::Disconnected { reason } => panic!("closed: {reason}"),
        }
    }
    println!("asked {} rooms, {} answered, {frames} frames in 15 s", list.len(), answered.len());
    println!("tiles per key: {keys:?}");
    assert!(!answered.is_empty(), "no room answered");
}
