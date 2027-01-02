//! A private server ends a login after a minute; the session must go on by itself. Asks `auth/me`: some other
//! requests need no login there, and so say nothing about it. Not run by default:
//!   STILLSUIT_LIVE_PROFILE=<profile of a private server with a password> cargo test -p stillsuit-core --test live login:: -- --ignored --nocapture
//! Takes one to two and a half minutes and only reads.

use stillsuit_core::{profile::Profiles, secrets::Keyring, session::Session};

#[tokio::test]
#[ignore]
async fn goes_on_when_the_login_ends() {
    let profiles = Profiles::load().unwrap();
    let (name, p) = profiles.resolve(Some(&std::env::var("STILLSUIT_LIVE_PROFILE").unwrap())).unwrap();
    let s = Session::open(&name, p, &Keyring).await.unwrap();
    let first = s.token().await.unwrap();
    s.get("/api/auth/me").await.unwrap();
    // The server clears ended logins only now and then: up to two and a half minutes.
    let start = std::time::Instant::now();
    while s.api.get_authed("/api/auth/me", &first).await.is_ok() {
        assert!(start.elapsed().as_secs() < 150, "the first token is still good");
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    }
    println!("the first token was turned down after {} s", start.elapsed().as_secs());
    s.get("/api/auth/me").await.unwrap();
    assert_ne!(s.token().await.unwrap(), first);
    println!("the session goes on with a new one");
}
