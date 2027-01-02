//! Tests against real servers, one program so that they build fast. All are ignored by default. Each file's first lines
//! tell what it needs; always name the one to run:
//!
//! `STILLSUIT_LIVE_PROFILE=<profile> cargo test -p stillsuit-core --test live watch:: -- --ignored --nocapture`
//!
//! The tests that write to a server also need `STILLSUIT_LIVE_WRITE=1`, so that a run without a name never does.

mod actions;
mod livemap;
mod login;
mod mapcache;
mod memory;
mod official;
mod piper;
mod watch;
mod worldmap;

use stillsuit_core::{profile::Profiles, secrets::Keyring, session::Session};

/// A session to write with: only when asked for, and only on a private server.
async fn private_session() -> Session {
    assert!(std::env::var("STILLSUIT_LIVE_WRITE").is_ok_and(|v| v == "1"), "this test writes: set STILLSUIT_LIVE_WRITE=1");
    let name = std::env::var("STILLSUIT_LIVE_PROFILE").expect("set STILLSUIT_LIVE_PROFILE to a private-server profile");
    let profiles = Profiles::load().unwrap();
    let (name, p) = profiles.resolve(Some(&name)).unwrap();
    assert!(!p.url.contains("screeps.com"), "never against the MMO");
    Session::open(&name, p, &Keyring).await.unwrap()
}
