//! A signed-in connection to one profile's server: token from the keychain, user info, console commands.
//!
//! A private server's login token lasts one minute from the login, however much it is used (the server's `authlib`), so
//! a session with a password signs in again by itself when the server turns its token down.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use serde::Serialize;
use serde_json::Value;

use crate::{
    api::Api,
    profile::{Auth, Kind, Profile},
    secrets::{self, SecretStore},
    Error, Result,
};

pub struct Session {
    pub api: Api,
    pub shard: Option<String>,
    /// Shared with the same login on other shards ([`Session::on_shard`]).
    login: Arc<Login>,
}

/// For a connection that lasts (websocket), a token older than this is not used any more.
const TOKEN_AGE: Duration = Duration::from_secs(40);

struct Login {
    /// Username and password to sign in again; none for a token made by the player (MMO), which lasts.
    password: Option<(String, String)>,
    /// The present token and when it was given. Held while signing in, so many requests at once sign in only once.
    token: tokio::sync::Mutex<(String, Instant)>,
    /// Stays the same for the life of the session, while the token changes.
    id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct UserInfo {
    pub id: String,
    pub username: String,
    /// CPU limit.
    pub cpu: Option<f64>,
    /// The share of it each shard has (MMO).
    pub cpu_shards: std::collections::BTreeMap<String, f64>,
    /// Global control level, from the GCL points.
    pub gcl_level: Option<u32>,
    /// Progress to the next GCL level, 0..1.
    pub gcl_progress: Option<f64>,
    /// All GCL points so far.
    pub gcl_points: Option<f64>,
    /// Points still missing to the next GCL level.
    pub gcl_missing: Option<f64>,
    /// Global power level, from the processed power.
    pub gpl_level: Option<u32>,
    /// Progress to the next GPL level, 0..1.
    pub gpl_progress: Option<f64>,
    pub credits: Option<f64>,
    /// What belongs to the account, not to a room (MMO): `pixel`, `cpuUnlock`, `accessKey`.
    pub resources: std::collections::BTreeMap<String, f64>,
}

/// GCL level from control points (Screeps formula: points for level L = (L-1)^2.4 * 1e6).
pub fn gcl_level(points: f64) -> (u32, f64) {
    const MULTIPLY: f64 = 1_000_000.0;
    const POW: f64 = 2.4;
    let level = ((points / MULTIPLY).powf(1.0 / POW)).floor() as u32 + 1;
    let base = ((level - 1) as f64).powf(POW) * MULTIPLY;
    let next = (level as f64).powf(POW) * MULTIPLY;
    (level, ((points - base) / (next - base)).clamp(0.0, 1.0))
}

/// GPL level from processed power (Screeps formula: points for level L = L^2 * 1000).
pub fn gpl_level(points: f64) -> (u32, f64) {
    let level = (points / 1000.0).sqrt().floor();
    let (base, next) = (level.powi(2) * 1000.0, (level + 1.0).powi(2) * 1000.0);
    (level as u32, ((points - base) / (next - base)).clamp(0.0, 1.0))
}

fn numbers(v: &Value) -> std::collections::BTreeMap<String, f64> {
    v.as_object().map(|o| o.iter().filter_map(|(k, n)| Some((k.clone(), n.as_f64()?))).collect()).unwrap_or_default()
}

pub fn parse_me(v: &Value) -> Option<UserInfo> {
    let points = v["gcl"].as_f64();
    let gcl = points.map(gcl_level);
    let gpl = v["power"].as_f64().map(gpl_level);
    Some(UserInfo {
        id: v["_id"].as_str()?.to_string(),
        username: v["username"].as_str()?.to_string(),
        cpu: v["cpu"].as_f64(),
        cpu_shards: numbers(&v["cpuShard"]),
        gcl_level: gcl.map(|g| g.0),
        gcl_progress: gcl.map(|g| g.1),
        gcl_points: points,
        gcl_missing: points.zip(gcl).map(|(p, g)| (g.0 as f64).powf(2.4) * 1_000_000.0 - p),
        gpl_level: gpl.map(|g| g.0),
        gpl_progress: gpl.map(|g| g.1),
        credits: v["money"].as_f64(),
        resources: numbers(&v["resources"]),
    })
}

impl Session {
    /// Signs in with the profile's stored password or token.
    pub async fn open(name: &str, profile: &Profile, secrets: &dyn SecretStore) -> Result<Session> {
        let api = Api::new(&profile.url);
        let mut password = None;
        let token = match profile.auth {
            Auth::None => {
                return Err(Error::Profile(format!(
                    "profile {name} has no login: log in under Settings → Profiles → {name} (or `stillsuit profile login {name}`)"
                )))
            }
            Auth::Password => {
                let pw = secrets
                    .get(&secrets::profile_key(name, "password"))?
                    .ok_or_else(|| Error::Secret(format!("no password stored; stillsuit profile login {name}")))?;
                let user = profile.username.clone().unwrap_or_default();
                let token = api.signin(&user, &pw).await?;
                password = Some((user, pw));
                token
            }
            Auth::Token => secrets
                .get(&secrets::profile_key(name, "token"))?
                .ok_or_else(|| Error::Secret(format!("no token stored; stillsuit profile login {name}")))?,
        };
        let login = Login { password, id: token.clone(), token: tokio::sync::Mutex::new((token, Instant::now())) };
        let mut session = Session { api, shard: profile.shard.clone(), login: Arc::new(login) };
        // An MMO profile without a start shard: the one with the most rooms.
        if profile.kind == Kind::Mmo && session.shard.is_none() {
            session.shard = crate::shards::start(&crate::shards::detect(&session, &profile.shard_colors).await?);
        }
        Ok(session)
    }

    /// The same login, aimed at another shard (`None`: the session's own).
    pub fn on_shard(&self, shard: Option<String>) -> Session {
        Session { api: self.api.clone(), shard: shard.or_else(|| self.shard.clone()), login: self.login.clone() }
    }

    /// Tells one login from another (for answers kept per player); not a token to use.
    pub fn id(&self) -> &str {
        &self.login.id
    }

    /// A token to open a websocket with: a new one if the present one may be about to end.
    pub async fn token(&self) -> Result<String> {
        let (token, at) = self.login.token.lock().await.clone();
        if self.login.password.is_none() || at.elapsed() < TOKEN_AGE {
            return Ok(token);
        }
        self.renew(&token).await
    }

    /// Signs in again after the server turned `old` down, unless another request did so already.
    async fn renew(&self, old: &str) -> Result<String> {
        let mut now = self.login.token.lock().await;
        if now.0 == old {
            let Some((user, password)) = &self.login.password else {
                return Err(Error::Unauthorized);
            };
            *now = (self.api.signin(user, password).await?, Instant::now());
        }
        Ok(now.0.clone())
    }

    pub async fn get(&self, path: &str) -> Result<Value> {
        let token = self.login.token.lock().await.0.clone();
        match self.api.get_authed(path, &token).await {
            Err(Error::Unauthorized) if self.login.password.is_some() => self.api.get_authed(path, &self.renew(&token).await?).await,
            r => r,
        }
    }

    pub async fn post(&self, path: &str, body: &Value) -> Result<Value> {
        let token = self.login.token.lock().await.0.clone();
        match self.api.post_authed(path, &token, body).await {
            // Turned down before the server did anything: safe to send again.
            Err(Error::Unauthorized) if self.login.password.is_some() => self.api.post_authed(path, &self.renew(&token).await?, body).await,
            r => r,
        }
    }

    /// A room's objects and the users they belong to, on the session's shard.
    pub async fn room_objects(&self, room: &str) -> Result<Value> {
        self.get(&crate::api::with_shard(&format!("/api/game/room-objects?room={room}"), self.shard.as_deref())).await
    }

    pub async fn me(&self) -> Result<UserInfo> {
        parse_me(&self.get("/api/auth/me").await?).ok_or_else(|| Error::Api("unexpected /api/auth/me answer".into()))
    }

    /// Runs an expression in the game console; the result arrives on the console websocket channel.
    pub async fn console(&self, expression: &str) -> Result<()> {
        let mut body = serde_json::json!({ "expression": expression });
        if let Some(s) = &self.shard {
            body["shard"] = Value::String(s.clone());
        }
        self.post("/api/user/console", &body).await.map(|_| ())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicU32, Ordering},
        Mutex,
    };

    /// A server that takes only the newest token it gave: `t1`, `t2`, … Returns its address, the number of the token
    /// it takes (raise it to end a login) and what it was asked.
    pub(crate) fn login_server() -> (String, Arc<AtomicU32>, Arc<Mutex<Vec<String>>>) {
        use std::io::{BufRead, BufReader, Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (valid, seen) = (Arc::new(AtomicU32::new(0)), Arc::new(Mutex::new(Vec::new())));
        let (v, log) = (valid.clone(), seen.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let (mut path, mut token, mut length) = (String::new(), String::new(), 0);
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok_and(|n| n > 0) && line.trim() != "" {
                    if path.is_empty() {
                        path = line.split_whitespace().nth(1).unwrap_or("").to_string();
                    } else if let Some((k, val)) = line.split_once(':') {
                        match k.to_ascii_lowercase().as_str() {
                            "x-token" => token = val.trim().to_string(),
                            "content-length" => length = val.trim().parse().unwrap(),
                            _ => {}
                        }
                    }
                    line.clear();
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                log.lock().unwrap().push(path.clone());
                let (status, body) = if path == "/api/auth/signin" {
                    ("200 OK", format!(r#"{{"ok":1,"token":"t{}"}}"#, v.fetch_add(1, Ordering::SeqCst) + 1))
                } else if token == format!("t{}", v.load(Ordering::SeqCst)) {
                    ("200 OK", r#"{"ok":1}"#.to_string())
                } else {
                    ("401 Unauthorized", r#"{"error":"unauthorized"}"#.to_string())
                };
                let _ = write!(&stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        (base, valid, seen)
    }

    pub(crate) fn session(base: &str, password: bool) -> Session {
        let login = Login { password: password.then(|| ("me".into(), "pw".into())), token: tokio::sync::Mutex::new(("t0".into(), Instant::now())), id: "t0".into() };
        Session { api: Api::new(base), shard: None, login: Arc::new(login) }
    }

    #[tokio::test]
    async fn an_ended_login_is_renewed() {
        let (base, valid, seen) = login_server();
        let signins = || seen.lock().unwrap().iter().filter(|p| *p == "/api/auth/signin").count();
        let s = session(&base, true);
        s.get("/api/a").await.unwrap();
        assert_eq!(signins(), 0, "still good");
        valid.fetch_add(1, Ordering::SeqCst);
        s.get("/api/a").await.unwrap();
        assert_eq!(signins(), 1);
        // The same login on another shard has the new token too.
        s.on_shard(Some("shard1".into())).post("/api/b", &serde_json::json!({})).await.unwrap();
        assert_eq!(signins(), 1);
        // Many at once sign in once.
        valid.fetch_add(1, Ordering::SeqCst);
        let all = futures_util::future::join_all((0..10).map(|_| s.get("/api/a"))).await;
        assert!(all.iter().all(|r| r.is_ok()), "{all:?}");
        assert_eq!(signins(), 2);
        assert_eq!(s.id(), "t0", "the same session");
        valid.fetch_add(1, Ordering::SeqCst);
        s.post("/api/b", &serde_json::json!({})).await.unwrap();
        assert_eq!(signins(), 3);
        assert_eq!(s.token().await.unwrap(), format!("t{}", valid.load(Ordering::SeqCst)));
    }

    #[tokio::test]
    async fn a_players_own_token_is_not_renewed() {
        let (base, valid, seen) = login_server();
        let s = session(&base, false);
        valid.fetch_add(1, Ordering::SeqCst);
        assert!(matches!(s.get("/api/a").await, Err(Error::Unauthorized)));
        assert_eq!(*seen.lock().unwrap(), ["/api/a"], "asked once, no login tried");
    }

    #[test]
    fn gcl_levels() {
        assert_eq!(gcl_level(0.0).0, 1);
        assert_eq!(gcl_level(999_999.0).0, 1);
        assert_eq!(gcl_level(1_000_000.0).0, 2);
        // level 3 starts at 2^2.4 * 1e6 ≈ 5.278e6
        assert_eq!(gcl_level(5_278_032.0).0, 3);
        let (l, p) = gcl_level(3_000_000.0);
        assert_eq!(l, 2);
        assert!(p > 0.4 && p < 0.5, "{p}");
    }

    #[test]
    fn me_answer() {
        let v = serde_json::json!({"_id":"abc","username":"x","cpu":100,"gcl":1500000,"cpuShard":{"shard0":20,"shard3":80},"resources":{"pixel":1200,"accessKey":3,"cpuUnlock":null}});
        let u = parse_me(&v).unwrap();
        assert_eq!(u.gcl_level, Some(2));
        assert_eq!(u.cpu, Some(100.0));
        assert_eq!(u.cpu_shards["shard3"], 80.0);
        assert_eq!((u.resources["pixel"], u.resources["accessKey"], u.resources.get("cpuUnlock")), (1200.0, 3.0, None));
        // Level 3 starts at 5.278e6 points.
        assert_eq!(u.gcl_missing.map(|m| m.round()), Some(3_778_032.0));
        assert_eq!((u.gpl_level, u.credits), (None, None), "not every server tells");
        assert_eq!(gpl_level(999.0).0, 0);
        assert_eq!(gpl_level(2500.0), (1, 0.5));
        assert!(parse_me(&serde_json::json!({"error":"unauthorized"})).is_none());
    }
}
