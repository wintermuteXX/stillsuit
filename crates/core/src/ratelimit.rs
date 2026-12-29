//! One brake for all requests to a server, so STILLSUIT never asks the MMO more than it allows:
//! - per endpoint, what the server reports in its `X-RateLimit-*` headers (limit, remaining, reset); once an endpoint
//!   is used up, requests to it fail at once with the time it is free again, instead of reaching the server (a 429
//!   answer counts the same);
//! - in all, at most `PACE` requests a minute to the official server (it allows 120); more wait for a free slot.
//!
//! The state is shared by every `Api` in the process (there are several, one per use) and keyed by host.

use std::{
    collections::{HashMap, VecDeque},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::Serialize;

/// Requests a minute to the official server, a margin under its 120.
pub const PACE: usize = 100;
/// The longest STILLSUIT waits for a free slot before giving up.
const MAX_WAIT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct EndpointLimit {
    pub host: String,
    pub endpoint: String,
    pub limit: Option<u64>,
    pub remaining: Option<u64>,
    /// Unix seconds when the limit starts afresh.
    pub reset: Option<i64>,
}

#[derive(Default)]
struct State {
    endpoints: HashMap<(String, String), EndpointLimit>,
    recent: HashMap<String, VecDeque<Instant>>,
}

fn state() -> &'static Mutex<State> {
    static S: OnceLock<Mutex<State>> = OnceLock::new();
    S.get_or_init(Default::default)
}

fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// The official server (and its shards) gets the overall pace; private servers set their own rules.
pub fn is_official(host: &str) -> bool {
    host == "screeps.com" || host.ends_with(".screeps.com")
}

/// `/api/game/market/orders?x=1` → `/api/game/market/orders`.
pub fn endpoint_of(path: &str) -> String {
    path.split('?').next().unwrap_or(path).to_string()
}

fn clock(t: i64) -> String {
    chrono::DateTime::from_timestamp(t, 0).map(|d| d.with_timezone(&chrono::Local).format("%H:%M:%S").to_string()).unwrap_or_else(|| t.to_string())
}

/// Before a request: an error if the endpoint is used up; otherwise waits, if needed, for the overall pace.
pub async fn before(host: &str, endpoint: &str) -> Result<(), String> {
    {
        let st = state().lock().unwrap();
        if let Some(e) = st.endpoints.get(&(host.to_string(), endpoint.to_string())) {
            if let (Some(0), Some(reset)) = (e.remaining, e.reset) {
                if reset > now_secs() {
                    return Err(format!("{endpoint}: the server's limit is used up; allowed again at {}", clock(reset)));
                }
            }
        }
    }
    if !is_official(host) {
        return Ok(());
    }
    let started = Instant::now();
    loop {
        let wait = {
            let mut st = state().lock().unwrap();
            let q = st.recent.entry(host.to_string()).or_default();
            while q.front().is_some_and(|t| t.elapsed() >= Duration::from_secs(60)) {
                q.pop_front();
            }
            if q.len() < PACE {
                q.push_back(Instant::now());
                return Ok(());
            }
            Duration::from_secs(60).saturating_sub(q.front().map(|t| t.elapsed()).unwrap_or_default()) + Duration::from_millis(50)
        };
        if started.elapsed() + wait > MAX_WAIT {
            return Err(format!("more than {PACE} requests a minute to {host}; try again in a minute"));
        }
        tokio::time::sleep(wait).await;
    }
}

/// For requests nobody waits for (e.g. the badges on the world map): waits, however long, until less than half of the
/// pace is in use. One at a time: hold the returned guard until the answer is there.
pub async fn background(host: &str) -> tokio::sync::MutexGuard<'static, ()> {
    static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let turn = TURN.lock().await;
    while is_official(host) && in_last_minute(host) >= PACE / 2 {
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    turn
}

fn in_last_minute(host: &str) -> usize {
    let st = state().lock().unwrap();
    st.recent.get(host).map(|q| q.iter().filter(|t| t.elapsed() < Duration::from_secs(60)).count()).unwrap_or(0)
}

/// After an answer: remember what the server says about the endpoint's limit. `too_many` for a 429.
pub fn after(host: &str, endpoint: &str, limit: Option<u64>, remaining: Option<u64>, reset: Option<i64>, too_many: bool) {
    if limit.is_none() && remaining.is_none() && !too_many {
        return;
    }
    // Some servers send the reset as seconds from now, others as a time; small numbers are taken as "from now".
    let reset = reset.map(|r| if r < 1_000_000_000 { now_secs() + r } else { r });
    let mut st = state().lock().unwrap();
    let e = st.endpoints.entry((host.to_string(), endpoint.to_string())).or_insert_with(|| EndpointLimit {
        host: host.to_string(),
        endpoint: endpoint.to_string(),
        limit: None,
        remaining: None,
        reset: None,
    });
    e.limit = limit.or(e.limit);
    e.remaining = if too_many { Some(0) } else { remaining };
    e.reset = reset.or(if too_many { Some(now_secs() + 60) } else { None }).or(e.reset);
}

/// What is known about the limits, and the requests to each official host in the last minute.
pub fn snapshot() -> (Vec<EndpointLimit>, Vec<(String, usize)>) {
    let st = state().lock().unwrap();
    let mut limits: Vec<EndpointLimit> = st.endpoints.values().cloned().collect();
    limits.sort_by(|a, b| (&a.host, &a.endpoint).cmp(&(&b.host, &b.endpoint)));
    let recent = st
        .recent
        .iter()
        .map(|(h, q)| (h.clone(), q.iter().filter(|t| t.elapsed() < Duration::from_secs(60)).count()))
        .collect();
    (limits, recent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_used_up_endpoint_is_refused_until_reset() {
        let host = "test-limits.example";
        before(host, "/api/x").await.unwrap();
        after(host, "/api/x", Some(60), Some(0), Some(now_secs() + 120), false);
        let e = before(host, "/api/x").await.unwrap_err();
        assert!(e.contains("allowed again at"), "{e}");
        before(host, "/api/other").await.unwrap();
        // Once the reset time has passed, it is allowed again.
        after(host, "/api/x", Some(60), Some(0), Some(now_secs() - 1), false);
        before(host, "/api/x").await.unwrap();
        // A 429 without headers blocks for a minute.
        after(host, "/api/y", None, None, None, true);
        assert!(before(host, "/api/y").await.is_err());
        assert!(snapshot().0.iter().any(|e| e.endpoint == "/api/y" && e.remaining == Some(0)));
    }

    #[test]
    fn hosts_and_endpoints() {
        assert!(is_official("screeps.com"));
        assert!(is_official("www.screeps.com"));
        assert!(!is_official("127.0.0.1"));
        assert!(!is_official("notscreeps.com"));
        assert_eq!(endpoint_of("/api/game/market/orders?resourceType=O&shard=shard3"), "/api/game/market/orders");
    }

    #[tokio::test]
    async fn the_overall_pace_counts_requests() {
        let host = "pace.screeps.com";
        for _ in 0..PACE {
            before(host, "/api/z").await.unwrap();
        }
        assert_eq!(snapshot().1.iter().find(|(h, _)| h == host).map(|x| x.1), Some(PACE));
    }

    #[tokio::test]
    async fn background_requests_leave_half_of_the_pace() {
        let host = "background.screeps.com";
        let waits = |h: &'static str| tokio::time::timeout(Duration::from_millis(100), background(h));
        for _ in 0..PACE / 2 - 1 {
            before(host, "/api/z").await.unwrap();
        }
        assert!(waits(host).await.is_ok(), "room for one more");
        before(host, "/api/z").await.unwrap();
        assert!(waits(host).await.is_err(), "half in use: the background waits");
        before(host, "/api/z").await.expect("what the user waits for goes on");
    }
}
