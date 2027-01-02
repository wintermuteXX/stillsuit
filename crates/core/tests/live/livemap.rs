//! The live world map's channel (`roomMap2`), read for real. Not run by default:
//!
//! `STILLSUIT_LIVE_PROFILE=<profile> cargo test -p stillsuit-core --test live livemap:: -- --ignored --nocapture`
//!
//! Follows the rooms around the player's first room (`STILLSUIT_LIVE_ROOMS` of them, 64 by default, at most 441) for
//! 15 s and prints which keys came and how many rooms answered: on the MMO that tells how many of these channels one
//! connection is served. Prints no names. With `STILLSUIT_LIVE_DETAIL=1` it follows the rooms' full channels
//! (`room:`) instead and prints the bytes they bring.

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
    let want: usize = std::env::var("STILLSUIT_LIVE_ROOMS").ok().and_then(|n| n.parse().ok()).unwrap_or(livemap::MAX_ROOMS);
    // Nearest first, so a small count stays around the home room.
    for r in 0..=10i32 {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs().max(dy.abs()) != r {
                    continue;
                }
                list.push(rooms::name(rooms::RoomXY { x: c.x + dx, y: c.y + dy }));
            }
        }
    }
    list.truncate(want);

    let (mut ctl, mut rx) = livemap::connect(&p.url, &s.token().await.unwrap(), shard.as_deref()).await.unwrap();
    let detail = std::env::var("STILLSUIT_LIVE_DETAIL").is_ok();
    if detail {
        ctl.detail(&list, want).await.unwrap();
    } else {
        ctl.follow_up_to(&list, want).await.unwrap();
    }
    let mut bytes = 0usize;
    let mut per_room: BTreeMap<String, usize> = BTreeMap::new();
    let secs: u64 = std::env::var("STILLSUIT_LIVE_SECS").ok().and_then(|n| n.parse().ok()).unwrap_or(15);
    let mut answered = BTreeSet::new();
    let mut frames = 0;
    let mut keys: BTreeMap<String, usize> = BTreeMap::new();
    let end = tokio::time::Instant::now() + Duration::from_secs(secs);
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
            livemap::MapFrame::Room { room, data } => {
                frames += 1;
                bytes += data.to_string().len();
                *per_room.entry(room.clone()).or_default() += 1;
                answered.insert(room);
                for (_, o) in data["objects"].as_object().into_iter().flatten() {
                    if let Some(t) = o["type"].as_str() {
                        *keys.entry(t.to_string()).or_default() += 1;
                    }
                }
            }
            livemap::MapFrame::Disconnected { reason } => panic!("closed: {reason}"),
        }
    }
    println!("asked {} rooms, {} answered, {frames} frames in {secs} s", list.len(), answered.len());
    let mut counts: Vec<usize> = per_room.values().copied().collect();
    counts.sort();
    if !counts.is_empty() {
        println!("frames per room: min {} median {} max {}", counts[0], counts[counts.len() / 2], counts[counts.len() - 1]);
    }
    println!("tiles per key (or objects per type): {keys:?}; {} KB of room frames", bytes / 1024);
    assert!(!answered.is_empty(), "no room answered");
}
