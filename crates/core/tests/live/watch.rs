//! The room watch on a real server: the rooms of every shard, twice. Not run by default:
//!   STILLSUIT_LIVE_PROFILE=<profile> cargo test -p stillsuit-core --test live watch:: -- --ignored --nocapture
//! Only reads: one request per poll and room.

use stillsuit_core::{profile::Profiles, secrets::Keyring, session::Session, watch::RoomWatcher};

#[tokio::test]
#[ignore]
async fn sees_the_rooms() {
    let profiles = Profiles::load().unwrap();
    let (name, p) = profiles.resolve(Some(&std::env::var("STILLSUIT_LIVE_PROFILE").unwrap())).unwrap();
    let s = Session::open(&name, p, &Keyring).await.unwrap();
    let mut w = RoomWatcher::new(&s.me().await.unwrap().id);
    assert!(w.poll(&s).await.unwrap().is_empty(), "the first look only sets the baseline");
    for (room, r) in w.last().unwrap() {
        println!("{room}: level {:?}, {} own creeps, {} hostile", r.level, r.own_creeps, r.hostiles.len());
    }
    assert!(!w.last().unwrap().is_empty(), "no rooms seen");
    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    println!("changes: {:?}", w.poll(&s).await.unwrap());
}
