//! Answers of a server kept for a while, so that looking again asks nothing (market, rankings, overview).

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use serde_json::Value;

use crate::{session::Session, Result};

/// Even a fresh look reuses an answer younger than this.
const FRESH: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Answers(Mutex<HashMap<String, (Instant, Value)>>);

impl Answers {
    /// GET `path`, or the answer kept under `key` for up to `keep`; `fresh` asks again unless it is under a minute old.
    pub async fn get(&self, s: &Session, key: String, path: &str, keep: Duration, fresh: bool) -> Result<Value> {
        if let Some((at, v)) = self.0.lock().unwrap().get(&key) {
            if still_good(at.elapsed(), keep, fresh) {
                return Ok(v.clone());
            }
        }
        let v = s.get(path).await?;
        self.0.lock().unwrap().insert(key, (Instant::now(), v.clone()));
        Ok(v)
    }

    /// Drops the answers whose key starts with `prefix`.
    pub fn forget(&self, prefix: &str) {
        self.0.lock().unwrap().retain(|k, _| !k.starts_with(prefix));
    }
}

/// Whether an answer of this `age` may be used again.
pub fn still_good(age: Duration, keep: Duration, fresh: bool) -> bool {
    age < keep && (!fresh || age < FRESH)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_for_a_while() {
        let good = |age, fresh| still_good(Duration::from_secs(age), Duration::from_secs(300), fresh);
        assert!(good(299, false) && good(59, true));
        assert!(!good(300, false) && !good(60, true));
    }

    #[test]
    fn forgets_one_server() {
        let a = Answers::default();
        for k in ["one|me|/x", "two|me|/x"] {
            a.0.lock().unwrap().insert(k.into(), (Instant::now(), Value::Null));
        }
        a.forget("one|");
        assert_eq!(a.0.lock().unwrap().keys().collect::<Vec<_>>(), ["two|me|/x"]);
    }
}
