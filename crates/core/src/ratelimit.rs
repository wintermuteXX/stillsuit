//! One brake for all requests to a server, so STILLSUIT never asks the MMO more than it allows:
//! - per endpoint, what the server reports in its `X-RateLimit-*` headers (limit, remaining, reset); once an endpoint
//!   is used up, requests to it fail at once with the time it is free again, instead of reaching the server (a 429
//!   answer counts the same);
//! - in all, at most `PACE` requests a minute to the official server (it allows 120); more wait for a free slot.
//!
//! Beside that, every request is counted for the Room View tab's status line ([`usage`]), private servers included.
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
/// How long a sent request is remembered for the status line, and how many of them at most per server.
const REMEMBER: Duration = Duration::from_secs(10 * 60);
const REMEMBER_MAX: usize = 20_000;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct EndpointLimit {
    pub host: String,
    pub endpoint: String,
    pub limit: Option<u64>,
    pub remaining: Option<u64>,
    /// Unix seconds when the limit starts afresh.
    pub reset: Option<i64>,
    /// Of the used up requests, how many somebody else made since STILLSUIT first asked under this limit: another tool
    /// or window with the same login (the bot's own requests never count here).
    pub others: u64,
}

/// What STILLSUIT asked one server in the last minutes, for the status line.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Usage {
    /// Milliseconds since each request, oldest first; at most ten minutes back.
    pub ages: Vec<u32>,
    /// How many of them the server turned down (429).
    pub refused: u32,
    /// Requests per endpoint in the last minute, most first.
    pub endpoints: Vec<(String, u32)>,
    /// The limits the server told, the one closest to its end first.
    pub limits: Vec<EndpointLimit>,
    /// The most STILLSUIT sends a minute (official server only).
    pub pace: Option<u32>,
}

struct Sent {
    at: Instant,
    endpoint: String,
    refused: bool,
}

/// One endpoint's current limit window, to tell our requests from others'.
struct Window {
    reset: i64,
    /// Used up, as the server said it at our first request of this window (that request included).
    first_used: u64,
    most_used: u64,
    /// Our answers since then, without the first.
    ours: u64,
}

#[derive(Default)]
struct State {
    endpoints: HashMap<(String, String), EndpointLimit>,
    recent: HashMap<String, VecDeque<Instant>>,
    /// By host and port, so two local servers stay apart.
    sent: HashMap<String, VecDeque<Sent>>,
    windows: HashMap<(String, String), Window>,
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

/// What the server still allows of an endpoint and when its limit starts afresh; `None` when it told no limit, or that
/// time is over.
pub fn left(host: &str, endpoint: &str) -> Option<(u64, i64)> {
    let st = state().lock().unwrap();
    let e = st.endpoints.get(&(host.to_string(), endpoint.to_string()))?;
    Some((e.remaining?, e.reset.filter(|r| *r > now_secs())?))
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
        others: 0,
    });
    e.limit = limit.or(e.limit);
    e.remaining = if too_many { Some(0) } else { remaining };
    e.reset = reset.or(if too_many { Some(now_secs() + 60) } else { None }).or(e.reset);
    if let (Some(limit), Some(remaining), Some(reset)) = (limit, remaining, reset) {
        let used = limit.saturating_sub(remaining);
        let key = (host.to_string(), endpoint.to_string());
        let others = match st.windows.get_mut(&key) {
            // The same window; its end may be told a second or two apart.
            Some(w) if (w.reset - reset).abs() <= 5 => {
                w.ours += 1;
                w.most_used = w.most_used.max(used);
                // Answers can come out of order: of an earlier one the server counted less than of the first.
                w.first_used = w.first_used.min(used);
                (w.most_used - w.first_used).saturating_sub(w.ours)
            }
            _ => {
                st.windows.insert(key.clone(), Window { reset, first_used: used, most_used: used, ours: 0 });
                0
            }
        };
        if let Some(e) = st.endpoints.get_mut(&key) {
            e.others = others;
        }
    }
}

/// Counts an answered (or failed) request to `server` (host and port).
pub fn count(server: &str, endpoint: &str, refused: bool) {
    let mut st = state().lock().unwrap();
    let q = st.sent.entry(server.to_string()).or_default();
    while q.len() >= REMEMBER_MAX || q.front().is_some_and(|s| s.at.elapsed() >= REMEMBER) {
        q.pop_front();
    }
    q.push_back(Sent { at: Instant::now(), endpoint: endpoint.to_string(), refused });
}

/// Host and port of a server address.
pub fn server_of(url: &reqwest::Url) -> String {
    format!("{}:{}", url.host_str().unwrap_or_default(), url.port_or_known_default().unwrap_or_default())
}

/// What was asked the server at `base` lately. Asks nothing itself.
pub fn usage(base: &str) -> Usage {
    let Ok(url) = reqwest::Url::parse(base) else { return Usage::default() };
    let host = url.host_str().unwrap_or_default();
    let mut out = Usage { pace: is_official(host).then_some(PACE as u32), ..Usage::default() };
    let st = state().lock().unwrap();
    let mut per: HashMap<&str, u32> = HashMap::new();
    for s in st.sent.get(&server_of(&url)).into_iter().flatten() {
        let age = s.at.elapsed();
        if age >= REMEMBER {
            continue;
        }
        out.ages.push(age.as_millis() as u32);
        out.refused += s.refused as u32;
        if age < Duration::from_secs(60) {
            *per.entry(&s.endpoint).or_default() += 1;
        }
    }
    out.endpoints = per.into_iter().map(|(e, n)| (e.to_string(), n)).collect();
    out.endpoints.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let now = now_secs();
    out.limits = st.endpoints.values().filter(|e| e.host == host && e.reset.is_some_and(|r| r > now)).cloned().collect();
    let left = |e: &EndpointLimit| e.remaining.unwrap_or(u64::MAX) as f64 / e.limit.unwrap_or(1).max(1) as f64;
    out.limits.sort_by(|a, b| left(a).total_cmp(&left(b)).then_with(|| a.endpoint.cmp(&b.endpoint)));
    out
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
    fn requests_of_others_show() {
        let host = "others.example";
        let end = now_secs() + 600;
        let said = |remaining, reset| after(host, "/api/m", Some(60), Some(remaining), Some(reset), false);
        let others = || snapshot().0.iter().find(|e| e.host == host).unwrap().others;
        // 20 were used before our first request: not known by whom, so nobody is blamed.
        said(39, end);
        assert_eq!(others(), 0);
        said(38, end);
        said(37, end + 1);
        assert_eq!(others(), 0, "all ours");
        said(30, end);
        assert_eq!(others(), 6, "one of these seven was ours");
        // Two of ours at once, the later answer first.
        said(28, end);
        said(29, end);
        assert_eq!(others(), 6);
        said(59, end + 3600);
        assert_eq!(others(), 0, "a new window");
    }

    #[test]
    fn usage_per_server() {
        for _ in 0..3 {
            count("usage.example:21025", "/api/a", false);
        }
        count("usage.example:21025", "/api/b", true);
        count("usage.example:21035", "/api/a", false);
        after("usage.example", "/api/a", Some(100), Some(80), Some(now_secs() + 60), false);
        after("usage.example", "/api/b", Some(10), Some(1), Some(now_secs() + 60), false);
        let u = usage("http://usage.example:21025/");
        assert_eq!((u.ages.len(), u.refused, u.pace), (4, 1, None));
        assert_eq!(u.endpoints, vec![("/api/a".into(), 3), ("/api/b".into(), 1)]);
        assert_eq!(u.limits[0].endpoint, "/api/b", "the closest to its end first");
        assert_eq!(usage("http://usage.example:21035").ages.len(), 1);
        assert_eq!(usage("https://screeps.com").pace, Some(PACE as u32));
        assert_eq!(usage("not an address"), Usage::default());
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

    #[test]
    fn what_is_left() {
        let (h, e) = ("left.test", "/api/x");
        assert_eq!(left(h, e), None);
        let soon = now_secs() + 100;
        after(h, e, Some(60), Some(9), Some(soon), false);
        assert_eq!(left(h, e), Some((9, soon)));
        after(h, e, Some(60), Some(0), Some(now_secs() - 1), false);
        assert_eq!(left(h, e), None, "over");
    }
}
