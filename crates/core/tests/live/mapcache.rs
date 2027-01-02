//! Reads one map block from the official server and again from the disk, then resets the cache.
//! STILLSUIT_DATA_DIR must be an empty folder of its own: `reset` deletes in it.
//!   STILLSUIT_DATA_DIR=$(mktemp -d) STILLSUIT_LIVE_PROFILE=<profile> cargo test -p stillsuit-core --test live mapcache:: -- --ignored --nocapture
//! Uses one map request of the 60 an hour.

use stillsuit_core::{profile::Profiles, secrets::Keyring, session::Session, worldmap};

#[tokio::test]
#[ignore]
async fn block_from_disk() {
    let dir = std::path::PathBuf::from(std::env::var_os("STILLSUIT_DATA_DIR").expect("a data folder of its own"));
    assert!(std::fs::read_dir(&dir).unwrap().next().is_none(), "not empty: {}", dir.display());
    let name = std::env::var("STILLSUIT_LIVE_PROFILE").unwrap();
    let profiles = Profiles::load().unwrap();
    let (name, p) = profiles.resolve(Some(&name)).unwrap();
    let s = Session::open(&name, p, &Keyring).await.unwrap();
    let first = worldmap::block(&s, 0, 0, false).await.unwrap();
    println!("{} rooms, {} owned", first.rooms.len(), first.rooms.iter().filter(|r| r.owner.is_some()).count());
    let asked = || stillsuit_core::ratelimit::usage(&p.url).endpoints.iter().filter(|e| e.0.ends_with("map-stats")).map(|e| e.1).sum::<u32>();
    assert_eq!(asked(), 1);
    let folder = dir.join("map-blocks");
    assert!(folder.is_dir());
    assert_eq!(worldmap::block(&s, 0, 0, false).await.unwrap(), first);
    assert_eq!(asked(), 1, "the second one from the cache");
    worldmap::reset(&p.url, s.shard.as_deref()).await.unwrap();
    let files = std::fs::read_dir(&folder).unwrap().flatten().flat_map(|d| std::fs::read_dir(d.path()).unwrap()).count();
    assert_eq!(files, 0, "gone after the reset");
}
