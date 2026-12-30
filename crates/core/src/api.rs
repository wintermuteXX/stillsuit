//! Screeps HTTP API (the parts the core needs so far). Works for private servers and the MMO.

use std::time::Duration;

use serde_json::Value;

use crate::{ratelimit, Error, Result};

/// The path aimed at a shard (MMO and season; private servers have none): `shard=…` added to its query.
pub fn with_shard(path: &str, shard: Option<&str>) -> String {
    match shard {
        Some(s) => format!("{path}{}shard={s}", if path.contains('?') { '&' } else { '?' }),
        None => path.to_string(),
    }
}

#[derive(Clone)]
pub struct Api {
    base: String,
    http: reqwest::Client,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ServerVersion {
    pub protocol: Option<u64>,
    pub users: Option<u64>,
    /// Feature names the server reports, e.g. `screepsmod-auth`.
    pub features: Vec<String>,
    /// Version of the server's `screeps` package (`packageVersion`, private servers), e.g. `4.3.4`.
    pub package: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShardTick {
    pub shard: Option<String>,
    /// Average milliseconds per tick.
    pub tick_ms: f64,
    pub rooms: Option<u64>,
}

impl Api {
    pub fn new(base: &str) -> Self {
        let http = reqwest::Client::builder()
            .user_agent(concat!("stillsuit/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(5))
            .build()
            .expect("http client");
        Api { base: base.trim_end_matches('/').to_string(), http }
    }

    /// Sends through the shared brake (ratelimit.rs): endpoints the server said are used up, and the overall pace to
    /// the MMO. Every request to a server goes through here.
    async fn braked(req: reqwest::RequestBuilder, url: &str) -> Result<reqwest::Response> {
        let http_err = |e: reqwest::Error| Error::Http { url: url.into(), message: short_error(&e) };
        let (host, server, endpoint) = match reqwest::Url::parse(url) {
            Ok(u) => (u.host_str().unwrap_or_default().to_string(), ratelimit::server_of(&u), ratelimit::endpoint_of(u.path())),
            Err(_) => Default::default(),
        };
        ratelimit::before(&host, &endpoint).await.map_err(Error::Limit)?;
        let sent = req.send().await;
        let too_many = sent.as_ref().is_ok_and(|r| r.status() == reqwest::StatusCode::TOO_MANY_REQUESTS);
        ratelimit::count(&server, &endpoint, too_many);
        let res = sent.map_err(http_err)?;
        let header = |name: &str| res.headers().get(name).and_then(|v| v.to_str().ok()).map(|v| v.trim().to_string());
        ratelimit::after(
            &host,
            &endpoint,
            header("x-ratelimit-limit").and_then(|v| v.parse().ok()),
            header("x-ratelimit-remaining").and_then(|v| v.parse().ok()),
            header("x-ratelimit-reset").and_then(|v| v.parse::<f64>().ok()).map(|v| if v > 1e11 { (v / 1000.0) as i64 } else { v as i64 }),
            too_many,
        );
        if too_many {
            return Err(Error::Limit(format!("{endpoint}: too many requests; the server asks to wait")));
        }
        Ok(res)
    }

    async fn send(&self, req: reqwest::RequestBuilder, url: &str) -> Result<Value> {
        let http_err = |e: reqwest::Error| Error::Http { url: url.into(), message: short_error(&e) };
        let res = Self::braked(req, url).await?;
        let status = res.status();
        let text = res.text().await.map_err(http_err)?;
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(Error::Unauthorized);
        }
        let body: Value = serde_json::from_str(&text).map_err(|_| Error::Http {
            url: url.into(),
            message: format!("{status}, not a Screeps API answer"),
        })?;
        if let Some(e) = body.get("error") {
            // Some servers say it with status 200.
            return Err(match e.as_str().unwrap_or("error") {
                "unauthorized" => Error::Unauthorized,
                m => Error::Api(m.to_string()),
            });
        }
        if !status.is_success() {
            return Err(Error::Http { url: url.into(), message: status.to_string() });
        }
        Ok(body)
    }

    async fn get(&self, path: &str, token: Option<&str>) -> Result<Value> {
        let url = format!("{}{}", self.base, path);
        let mut req = self.http.get(&url);
        if let Some(t) = token {
            req = req.header("X-Token", t).header("X-Username", t);
        }
        self.send(req, &url).await
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    pub async fn get_authed(&self, path: &str, token: &str) -> Result<Value> {
        self.get(path, Some(token)).await
    }

    pub async fn post_authed(&self, path: &str, token: &str, body: &Value) -> Result<Value> {
        let url = format!("{}{}", self.base, path);
        let req = self.http.post(&url).header("X-Token", token).header("X-Username", token).json(body);
        self.send(req, &url).await
    }

    /// Encoded terrain of a room (2500 digits; bit 1 wall, bit 2 swamp). Public on all servers.
    pub async fn room_terrain(&self, room: &str, shard: Option<&str>) -> Result<String> {
        let path = with_shard(&format!("/api/game/room-terrain?room={room}&encoded=1"), shard);
        let v = self.get(&path, None).await?;
        v["terrain"][0]["terrain"].as_str().map(String::from).ok_or_else(|| Error::Api(format!("no terrain for {room}")))
    }

    /// A player's badge as SVG (`/api/user/badge-svg`); `username` must already be URL-safe.
    pub async fn badge_svg(&self, username: &str) -> Result<Vec<u8>> {
        let url = format!("{}/api/user/badge-svg?username={username}", self.base);
        let res = Self::braked(self.http.get(&url), &url).await?;
        if !res.status().is_success() {
            return Err(Error::Http { url, message: res.status().to_string() });
        }
        res.bytes().await.map(|b| b.to_vec()).map_err(|e| Error::Http { url, message: short_error(&e) })
    }

    /// Unauthenticated POST.
    pub async fn post_public(&self, path: &str, body: &Value) -> Result<Value> {
        let url = format!("{}{}", self.base, path);
        let req = self.http.post(&url).json(body);
        self.send(req, &url).await
    }

    /// Unauthenticated GET of any API path.
    pub async fn get_public(&self, path: &str) -> Result<Value> {
        self.get(path, None).await
    }

    /// Map width in rooms (`/api/game/world-size`).
    pub async fn get_world_size(&self) -> Result<u64> {
        let v = self.get("/api/game/world-size", None).await?;
        v["width"].as_u64().ok_or_else(|| Error::Api("no world size".into()))
    }

    pub async fn room_terrain_exists(&self, room: &str) -> bool {
        self.room_terrain(room, None).await.is_ok()
    }

    /// `{objects, users}` of a room. Public on private servers.
    pub async fn room_objects(&self, room: &str) -> Result<Value> {
        self.get(&format!("/api/game/room-objects?room={room}"), None).await
    }

    pub async fn version(&self) -> Result<ServerVersion> {
        Ok(parse_version(&self.get("/api/version", None).await?))
    }

    /// Tick duration per shard, from `/api/game/shards/info` (no login needed).
    pub async fn shard_ticks(&self) -> Result<Vec<ShardTick>> {
        Ok(parse_shard_ticks(&self.get("/api/game/shards/info", None).await?))
    }

    /// Password login (screepsmod-auth). Returns a session token.
    pub async fn signin(&self, username: &str, password: &str) -> Result<String> {
        let url = format!("{}/api/auth/signin", self.base);
        let req = self.http.post(&url).json(&serde_json::json!({ "email": username, "password": password }));
        let body = self.send(req, &url).await.map_err(|e| match e {
            Error::Unauthorized => Error::Api("wrong username or password".into()),
            e => e,
        })?;
        body["token"].as_str().map(String::from).ok_or_else(|| Error::Api("no token in answer".into()))
    }

    /// Checks a token and returns the username it belongs to.
    pub async fn whoami(&self, token: &str) -> Result<String> {
        let body = self.get("/api/auth/me", Some(token)).await?;
        body["username"].as_str().map(String::from).ok_or_else(|| Error::Api("not signed in".into()))
    }
}

fn short_error(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        "timed out".into()
    } else if e.is_connect() {
        "connection refused or host unreachable".into()
    } else {
        e.to_string()
    }
}

pub fn parse_version(v: &Value) -> ServerVersion {
    let features = v["serverData"]["features"]
        .as_array()
        .map(|a| a.iter().filter_map(|f| f["name"].as_str().map(String::from)).collect())
        .unwrap_or_default();
    let package = v["packageVersion"].as_str().map(String::from);
    ServerVersion { protocol: v["protocol"].as_u64(), users: v["users"].as_u64(), features, package }
}

pub fn parse_shard_ticks(v: &Value) -> Vec<ShardTick> {
    v["shards"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| {
                    Some(ShardTick {
                        shard: s["name"].as_str().map(String::from),
                        tick_ms: s["tick"].as_f64()?,
                        rooms: s["rooms"].as_u64(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn version_from_private_server() {
        let v = json!({"ok":1,"protocol":14,"users":1,"serverData":{"features":[
            {"name":"auth","version":1},{"name":"screepsmod-auth","version":"2.10.1"}]}});
        let p = parse_version(&v);
        assert_eq!(p.protocol, Some(14));
        assert_eq!(p.users, Some(1));
        assert_eq!(p.features, vec!["auth", "screepsmod-auth"]);
        assert_eq!(p.package, None);
        let v = json!({"ok":1,"protocol":14,"packageVersion":"4.3.2"});
        assert_eq!(parse_version(&v).package.as_deref(), Some("4.3.2"));
    }

    #[test]
    fn shard_ticks_private_and_mmo() {
        let private = json!({"ok":1,"shards":[{"cpuLimit":0,"lastTicks":[843],"rooms":121,"tick":854.5}]});
        assert_eq!(
            parse_shard_ticks(&private),
            vec![ShardTick { shard: None, tick_ms: 854.5, rooms: Some(121) }]
        );
        let mmo = json!({"ok":1,"shards":[{"name":"shard0","tick":4100.2},{"name":"shard3","tick":3200.0,"rooms":40000}]});
        let t = parse_shard_ticks(&mmo);
        assert_eq!(t.len(), 2);
        assert_eq!(t[1].shard.as_deref(), Some("shard3"));
    }

    #[tokio::test]
    async fn unreachable_server_is_an_error() {
        let api = Api::new("http://127.0.0.1:1");
        assert!(matches!(api.version().await, Err(Error::Http { .. })));
    }

    /// A small HTTP server on a free local port: answers each request by its path, counts the requests per path.
    pub(crate) fn limit_server(answer: fn(&str) -> String) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut first = String::new();
                if reader.read_line(&mut first).is_err() {
                    continue;
                }
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok() && line.trim() != "" {
                    line.clear();
                }
                let path = first.split_whitespace().nth(1).unwrap_or("").to_string();
                log.lock().unwrap().push(path.clone());
                let _ = (&stream).write_all(answer(&path).as_bytes());
            }
        });
        (base, seen)
    }

    pub(crate) fn reply(status: &str, headers: &str) -> String {
        let body = r#"{"ok":1,"protocol":14,"users":1}"#;
        format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
    }

    #[tokio::test]
    async fn the_brake_over_real_http() {
        let (base, seen) = limit_server(|path| {
            let soon = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() + 120;
            match path {
                // Used up by this answer: the limit headers say 0 left until `soon` (unix seconds, as the MMO sends).
                "/api/used-up" => reply("200 OK", &format!("X-RateLimit-Limit: 60\r\nX-RateLimit-Remaining: 0\r\nX-RateLimit-Reset: {soon}\r\n")),
                // The same in milliseconds, as some servers send it.
                "/api/used-up-ms" => reply("200 OK", &format!("X-RateLimit-Limit: 60\r\nX-RateLimit-Remaining: 0\r\nX-RateLimit-Reset: {}\r\n", soon * 1000)),
                // A 429 without any limit headers.
                "/api/too-many" => reply("429 Too Many Requests", ""),
                // Plenty left.
                _ => reply("200 OK", "X-RateLimit-Limit: 60\r\nX-RateLimit-Remaining: 59\r\nX-RateLimit-Reset: 30\r\n"),
            }
        });
        let api = Api::new(&base);
        let count = |p: &str| seen.lock().unwrap().iter().filter(|x| x.as_str() == p).count();

        for p in ["/api/used-up", "/api/used-up-ms"] {
            api.get_public(p).await.expect("the answer that uses it up still arrives");
            let e = api.get_public(p).await.unwrap_err().to_string();
            assert!(e.contains("used up") && e.contains("allowed again at"), "{p}: {e}");
            assert_eq!(count(p), 1, "{p}: the second request must not reach the server");
        }

        let e = api.get_public("/api/too-many").await.unwrap_err().to_string();
        assert!(e.contains("too many requests"), "{e}");
        let e = api.get_public("/api/too-many").await.unwrap_err().to_string();
        assert!(e.contains("used up"), "after a 429 the endpoint waits: {e}");
        assert_eq!(count("/api/too-many"), 1);

        // Other endpoints of the same server go on, also with a query string.
        api.get_public("/api/fine?x=1").await.unwrap();
        api.get_public("/api/fine?x=2").await.unwrap();
        assert_eq!(seen.lock().unwrap().iter().filter(|x| x.starts_with("/api/fine")).count(), 2);
    }
}
