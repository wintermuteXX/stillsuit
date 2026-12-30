//! A signed-in connection to one profile's server: token from the keychain, user info, console commands.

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
    pub token: String,
    pub shard: Option<String>,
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

pub fn parse_me(v: &Value) -> Option<UserInfo> {
    let points = v["gcl"].as_f64();
    let gcl = points.map(gcl_level);
    let gpl = v["power"].as_f64().map(gpl_level);
    Some(UserInfo {
        id: v["_id"].as_str()?.to_string(),
        username: v["username"].as_str()?.to_string(),
        cpu: v["cpu"].as_f64(),
        cpu_shards: v["cpuShard"].as_object().map(|o| o.iter().filter_map(|(k, n)| Some((k.clone(), n.as_f64()?))).collect()).unwrap_or_default(),
        gcl_level: gcl.map(|g| g.0),
        gcl_progress: gcl.map(|g| g.1),
        gcl_points: points,
        gcl_missing: points.zip(gcl).map(|(p, g)| (g.0 as f64).powf(2.4) * 1_000_000.0 - p),
        gpl_level: gpl.map(|g| g.0),
        gpl_progress: gpl.map(|g| g.1),
        credits: v["money"].as_f64(),
    })
}

impl Session {
    /// Signs in with the profile's stored password or token.
    pub async fn open(name: &str, profile: &Profile, secrets: &dyn SecretStore) -> Result<Session> {
        let api = Api::new(&profile.url);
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
                api.signin(profile.username.as_deref().unwrap_or_default(), &pw).await?
            }
            Auth::Token => secrets
                .get(&secrets::profile_key(name, "token"))?
                .ok_or_else(|| Error::Secret(format!("no token stored; stillsuit profile login {name}")))?,
        };
        let mut session = Session { api, token, shard: profile.shard.clone() };
        // An MMO profile without a start shard: the one with the most rooms.
        if profile.kind == Kind::Mmo && session.shard.is_none() {
            session.shard = crate::shards::start(&crate::shards::detect(&session, &profile.shard_colors).await?);
        }
        Ok(session)
    }

    /// The same login, aimed at another shard (`None`: the session's own).
    pub fn on_shard(&self, shard: Option<String>) -> Session {
        Session { api: self.api.clone(), token: self.token.clone(), shard: shard.or_else(|| self.shard.clone()) }
    }

    pub async fn get(&self, path: &str) -> Result<Value> {
        self.api.get_authed(path, &self.token).await
    }

    pub async fn post(&self, path: &str, body: &Value) -> Result<Value> {
        self.api.post_authed(path, &self.token, body).await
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
mod tests {
    use super::*;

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
        let v = serde_json::json!({"_id":"abc","username":"x","cpu":100,"gcl":1500000,"cpuShard":{"shard0":20,"shard3":80}});
        let u = parse_me(&v).unwrap();
        assert_eq!(u.gcl_level, Some(2));
        assert_eq!(u.cpu, Some(100.0));
        assert_eq!(u.cpu_shards["shard3"], 80.0);
        // Level 3 starts at 5.278e6 points.
        assert_eq!(u.gcl_missing.map(|m| m.round()), Some(3_778_032.0));
        assert_eq!((u.gpl_level, u.credits), (None, None), "not every server tells");
        assert_eq!(gpl_level(999.0).0, 0);
        assert_eq!(gpl_level(2500.0), (1, 0.5));
        assert!(parse_me(&serde_json::json!({"error":"unauthorized"})).is_none());
    }
}
