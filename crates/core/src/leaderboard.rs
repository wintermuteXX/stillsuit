//! The official MMO's leaderboards: World (control points put into controllers this season) and Power (power
//! processed this season). Seasons are calendar months. The server has no board for harvested energy.
//!
//! Answers (checked against screeps.com): `leaderboard/seasons` → `{seasons: [{_id: "2026-12", name, date}]}`
//! (newest first); `leaderboard/list?mode&season&offset&limit` (limit at most 20) → `{list: [{user, score, rank}],
//! count, users: {id: {username, badge, gcl}}}` with ranks counted from 0; `leaderboard/find?mode&username&season`
//! → one `{season, score, rank}`, and without `season` → `{list: [...]}` with every season the player was ranked in.
//! A player without a rank gets an error answer.

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

use serde::Serialize;
use serde_json::Value;

use crate::{session::Session, Error, Result};

/// Entries per page: the most the server gives.
pub const PAGE: u64 = 20;

/// How long an answer is reused. The boards are recounted now and then, not every tick.
pub const KEEP: Duration = Duration::from_secs(300);

fn cache() -> &'static Mutex<HashMap<String, (Instant, Value)>> {
    static C: OnceLock<Mutex<HashMap<String, (Instant, Value)>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// GET through the cache; `fresh` asks again unless the last answer is under a minute old.
async fn get(s: &Session, path: &str, fresh: bool) -> Result<Value> {
    let key = format!("{}{path}", s.api.base());
    if let Some((at, v)) = cache().lock().unwrap().get(&key) {
        let age = at.elapsed();
        if age < KEEP && (!fresh || age < Duration::from_secs(60)) {
            return Ok(v.clone());
        }
    }
    let v = s.get(path).await?;
    cache().lock().unwrap().insert(key, (Instant::now(), v.clone()));
    Ok(v)
}

/// `world` or `power`.
pub fn valid_mode(m: &str) -> bool {
    matches!(m, "world" | "power")
}

/// A season id: `YYYY-MM`.
pub fn valid_season(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 7 && b[4] == b'-' && b.iter().enumerate().all(|(i, c)| i == 4 || c.is_ascii_digit())
}

/// A username as it goes into a query: letters, digits, `_` and `-`.
pub fn valid_username(u: &str) -> bool {
    !u.is_empty() && u.len() <= 50 && u.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn check(mode: &str, season: &str) -> Result<()> {
    if !valid_mode(mode) {
        return Err(Error::Api(format!("unknown leaderboard {mode:?}")));
    }
    if !valid_season(season) {
        return Err(Error::Api(format!("invalid season {season:?}")));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Season {
    pub id: String,
    pub name: String,
}

/// Newest first, as the server sends them.
pub fn parse_seasons(v: &Value) -> Vec<Season> {
    v["seasons"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let id = s["_id"].as_str().filter(|id| valid_season(id))?;
            Some(Season { id: id.to_string(), name: s["name"].as_str().unwrap_or(id).to_string() })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Entry {
    /// Counted from 1.
    pub rank: u64,
    pub username: String,
    pub score: f64,
    /// Global control level, from the player's GCL points.
    pub gcl: Option<u32>,
    /// The badge's first colour, for a dot while the badge loads (or when it cannot).
    pub color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Page {
    /// Players on this board this season.
    pub count: u64,
    pub entries: Vec<Entry>,
}

fn hex_color(v: &Value) -> Option<String> {
    let s = v.as_str()?;
    let ok = s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit());
    ok.then(|| s.to_string())
}

pub fn parse_page(v: &Value) -> Page {
    let users = &v["users"];
    let mut entries: Vec<Entry> = v["list"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let id = e["user"].as_str()?;
            let u = &users[id];
            Some(Entry {
                rank: e["rank"].as_u64()? + 1,
                username: u["username"].as_str().unwrap_or(id).to_string(),
                score: e["score"].as_f64().unwrap_or(0.0),
                gcl: u["gcl"].as_f64().map(|g| crate::session::gcl_level(g).0),
                color: hex_color(&u["badge"]["color1"]),
            })
        })
        .collect();
    entries.sort_by_key(|e| e.rank);
    Page { count: v["count"].as_u64().unwrap_or(0), entries }
}

/// One season's result of one player.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Standing {
    pub season: String,
    /// Counted from 1.
    pub rank: u64,
    pub score: f64,
}

fn parse_standing(v: &Value) -> Option<Standing> {
    Some(Standing {
        season: v["season"].as_str().filter(|s| valid_season(s))?.to_string(),
        rank: v["rank"].as_u64()? + 1,
        score: v["score"].as_f64().unwrap_or(0.0),
    })
}

/// Every season of a player, oldest first.
pub fn parse_history(v: &Value) -> Vec<Standing> {
    let mut out: Vec<Standing> = v["list"].as_array().into_iter().flatten().filter_map(parse_standing).collect();
    out.sort_by(|a, b| a.season.cmp(&b.season));
    out
}

/// The offset of the page that shows `rank` (from 1) near its middle.
pub fn centred_offset(rank: u64, count: u64) -> u64 {
    let last = count.saturating_sub(PAGE);
    rank.saturating_sub(1).saturating_sub(PAGE / 2).min(last)
}

pub async fn seasons(s: &Session) -> Result<Vec<Season>> {
    Ok(parse_seasons(&get(s, "/api/leaderboard/seasons", false).await?))
}

/// One page of a board, `offset` counted from 0.
pub async fn page(s: &Session, mode: &str, season: &str, offset: u64, fresh: bool) -> Result<Page> {
    check(mode, season)?;
    let path = format!("/api/leaderboard/list?limit={PAGE}&mode={mode}&offset={offset}&season={season}");
    Ok(parse_page(&get(s, &path, fresh).await?))
}

/// A player's result in one season; `None` when not ranked there.
pub async fn standing(s: &Session, mode: &str, season: &str, username: &str, fresh: bool) -> Result<Option<Standing>> {
    check(mode, season)?;
    if !valid_username(username) {
        return Err(Error::Api(format!("invalid username {username:?}")));
    }
    let path = format!("/api/leaderboard/find?mode={mode}&season={season}&username={username}");
    match get(s, &path, fresh).await {
        Ok(v) => Ok(parse_standing(&v)),
        // Not ranked: the server answers with an error of its own. A used-up limit or an ended login is another one.
        Err(Error::Api(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

/// A player's results in every season, oldest first.
pub async fn history(s: &Session, mode: &str, username: &str) -> Result<Vec<Standing>> {
    if !valid_mode(mode) || !valid_username(username) {
        return Err(Error::Api("invalid leaderboard query".into()));
    }
    let path = format!("/api/leaderboard/find?mode={mode}&username={username}");
    match get(s, &path, false).await {
        Ok(v) => Ok(parse_history(&v)),
        Err(Error::Api(_)) => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn page_ranks_from_one_with_names_levels_and_colours() {
        let v = json!({
            "list": [
                {"user": "b", "score": 200, "rank": 1},
                {"user": "a", "score": 500, "rank": 0},
            ],
            "count": 1593,
            "users": {
                "a": {"username": "Alpha", "gcl": 29288277226.0_f64, "badge": {"color1": "#0062d0"}},
                "b": {"username": "Beta", "badge": {"type": {"path1": "M0"}, "color1": "red"}},
            }
        });
        let p = parse_page(&v);
        assert_eq!(p.count, 1593);
        assert_eq!(p.entries[0].rank, 1);
        assert_eq!(p.entries[0].username, "Alpha");
        assert_eq!(p.entries[0].color.as_deref(), Some("#0062d0"));
        assert!(p.entries[0].gcl.unwrap() > 20);
        assert_eq!(p.entries[1].rank, 2);
        assert_eq!(p.entries[1].color, None);
        assert_eq!(p.entries[1].gcl, None);
    }

    #[test]
    fn history_sorted_oldest_first() {
        let v = json!({"list": [
            {"season": "2023-02", "score": 2, "rank": 26},
            {"season": "2022-12", "score": 1, "rank": 153},
            {"season": "bad", "score": 1, "rank": 1},
        ]});
        let h = parse_history(&v);
        assert_eq!(h.iter().map(|s| s.season.as_str()).collect::<Vec<_>>(), ["2022-12", "2023-02"]);
        assert_eq!(h[0].rank, 154);
    }

    #[test]
    fn seasons_and_validation() {
        let s = parse_seasons(&json!({"seasons": [{"_id": "2026-12", "name": "December 2026"}, {"_id": "x"}]}));
        assert_eq!(s, vec![Season { id: "2026-12".into(), name: "December 2026".into() }]);
        assert!(valid_season("2026-01") && !valid_season("2026-1") && !valid_season("2026/01"));
        assert!(valid_mode("power") && !valid_mode("energy"));
        assert!(valid_username("Some_Bot-2") && !valid_username("a&b") && !valid_username(""));
    }

    #[test]
    fn centred_offset_keeps_the_rank_in_the_middle() {
        assert_eq!(centred_offset(1, 1593), 0);
        assert_eq!(centred_offset(28, 1593), 17);
        assert_eq!(centred_offset(1593, 1593), 1573);
        assert_eq!(centred_offset(5, 7), 0);
    }

    /// "Not ranked" is what the server says of a player; a used-up limit says nothing about one.
    #[tokio::test]
    async fn a_used_up_limit_is_not_a_missing_rank() {
        use crate::{api::tests::limit_server, profile::{Auth, Kind, Profile}, secrets::{profile_key, MemoryStore, SecretStore}};
        let (url, _) = limit_server(|path| {
            let answer = |status: &str, body: &str| format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            if path.contains("username=busy") { answer("429 Too Many Requests", "{}") } else { answer("200 OK", r#"{"error":"result not found"}"#) }
        });
        let secrets = MemoryStore::default();
        secrets.set(&profile_key("m", "token"), "t").unwrap();
        let p = Profile { kind: Kind::Mmo, url, shard: Some("shard3".into()), auth: Auth::Token, ..Profile::local_default() };
        let s = Session::open("m", &p, &secrets).await.unwrap();
        assert_eq!(standing(&s, "world", "2026-12", "nobody", false).await.unwrap(), None);
        assert!(history(&s, "world", "nobody").await.unwrap().is_empty());
        assert!(matches!(standing(&s, "world", "2026-12", "busy", false).await, Err(Error::Limit(_))), "refused by the server");
        // From now on the endpoint is used up here already.
        assert!(matches!(history(&s, "world", "busy").await, Err(Error::Limit(_))));
    }
}
