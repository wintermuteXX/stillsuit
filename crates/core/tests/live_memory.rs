//! Memory and segments against a real private server. Not run by default; needs a profile with a login whose player
//! may be written to (never the MMO):
//!
//! `STILLSUIT_LIVE_PROFILE=memtest cargo test -p stillsuit-core --test live_memory -- --ignored --nocapture`
//!
//! A write takes effect in the player's next tick; on a private server without code or rooms for the player the
//! backend may apply it at once. Either way the test waits for it.

use std::time::Duration;

use serde_json::{json, Value};
use stillsuit_core::{memory, profile::Profiles, secrets::Keyring, session::Session};

async fn session() -> Session {
    let name = std::env::var("STILLSUIT_LIVE_PROFILE").expect("set STILLSUIT_LIVE_PROFILE to a private-server profile");
    let profiles = Profiles::load().unwrap();
    let (name, p) = profiles.resolve(Some(&name)).unwrap();
    assert!(!p.url.contains("screeps.com"), "never against the MMO");
    Session::open(&name, p, &Keyring).await.unwrap()
}

/// Reads `path` until it is `want` (a write lands in the next tick), at most ~30 s.
async fn settles(s: &Session, path: &str, want: &Value) -> Value {
    let mut got = Value::Null;
    for _ in 0..30 {
        got = memory::read(s, path).await.unwrap();
        if &got == want {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    got
}

#[tokio::test]
#[ignore]
async fn memory_write_read_delete() {
    let s = session().await;
    let stamp = chrono::Utc::now().timestamp_millis();
    let value = json!({ "n": stamp, "text": "Grüße <b>&</b> \"quotes\"", "list": [1, 2.5, null, true], "deep": { "a": { "b": 1 } } });

    memory::write(&s, "stillsuitTest.value", Some(&value)).await.unwrap();
    assert_eq!(settles(&s, "stillsuitTest.value", &value).await, value, "written value read back");
    assert_eq!(memory::read(&s, "stillsuitTest.value.deep.a.b").await.unwrap(), json!(1), "a nested path");

    // Changing one key leaves its siblings alone.
    memory::write(&s, "stillsuitTest.value.n", Some(&json!(7))).await.unwrap();
    let mut changed = value.clone();
    changed["n"] = json!(7);
    assert_eq!(settles(&s, "stillsuitTest.value", &changed).await, changed);

    // Deleting a path.
    memory::write(&s, "stillsuitTest.value.text", None).await.unwrap();
    changed.as_object_mut().unwrap().remove("text");
    assert_eq!(settles(&s, "stillsuitTest.value", &changed).await, changed, "deleted key gone");
    memory::write(&s, "stillsuitTest", None).await.unwrap();
    assert_eq!(settles(&s, "stillsuitTest", &Value::Null).await, Value::Null, "whole branch deleted");

    // Under a key that holds a number nothing can be written: refused with a message instead of lost silently.
    memory::write(&s, "stillsuitTest", Some(&json!(5))).await.unwrap();
    assert_eq!(settles(&s, "stillsuitTest", &json!(5)).await, json!(5));
    let e = memory::write(&s, "stillsuitTest.x", Some(&json!(1))).await.unwrap_err().to_string();
    assert!(e.contains("not an object"), "{e}");
    memory::write(&s, "stillsuitTest", None).await.unwrap();
    assert_eq!(settles(&s, "stillsuitTest", &Value::Null).await, Value::Null);

    // A missing path reads as nothing, not as an error.
    assert_eq!(memory::read(&s, "stillsuitTest.nothing.here").await.unwrap(), Value::Null);
    // Paths STILLSUIT refuses never reach the server.
    assert!(memory::write(&s, "", Some(&json!(1))).await.is_err());
    assert!(memory::write(&s, "a..b", Some(&json!(1))).await.is_err());
}

#[tokio::test]
#[ignore]
async fn memory_segments() {
    let s = session().await;
    let text = format!("stillsuit test {} · ünïcödé · {{\"json\":true}}", chrono::Utc::now().timestamp_millis());
    memory::segment_write(&s, 98, &text).await.unwrap();
    let mut got = None;
    for _ in 0..30 {
        got = memory::segment_read(&s, 98).await.unwrap();
        if got.as_deref() == Some(text.as_str()) {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    assert_eq!(got.as_deref(), Some(text.as_str()));

    // The largest segment the API takes, and one byte more refused before sending.
    let full = "x".repeat(memory::SEGMENT_MAX);
    memory::segment_write(&s, 99, &full).await.unwrap();
    assert!(memory::segment_write(&s, 99, &format!("{full}x")).await.is_err());
    assert!(memory::segment_read(&s, 100).await.is_err());

    memory::segment_write(&s, 98, "").await.unwrap();
    memory::segment_write(&s, 99, "").await.unwrap();
}
