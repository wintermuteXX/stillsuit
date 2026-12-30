//! The account's power creeps and global power level (GPL), read only.
//! - `GET /api/game/power-creeps/list`: `{list: [{_id, name, className, level, powers: {"<id>": {level}}, shard, room,
//!   x, y, ageTime, hits, hitsMax, spawnCooldownTime, deleteTime, ...}]}`; `shard` is null while not spawned.
//!   `spawnCooldownTime` and `deleteTime` are unix milliseconds.
//! - The GPL comes from `power` of `/api/auth/me`: level = floor(sqrt(power / 1000)).
//! - Creating a power creep takes one level and each of its levels one more.

use serde::Serialize;
use serde_json::Value;

use crate::{session::Session, Result};

pub const POWER_LEVEL_MULTIPLY: f64 = 1000.0;

/// Names of the powers by their id (`PWR_*` in the game's constants).
pub fn power_name(id: u32) -> &'static str {
    match id {
        1 => "Generate ops",
        2 => "Operate spawn",
        3 => "Operate tower",
        4 => "Operate storage",
        5 => "Operate lab",
        6 => "Operate extension",
        7 => "Operate observer",
        8 => "Operate terminal",
        9 => "Disrupt spawn",
        10 => "Disrupt tower",
        11 => "Disrupt source",
        12 => "Shield",
        13 => "Regen source",
        14 => "Regen mineral",
        15 => "Disrupt terminal",
        16 => "Operate power",
        17 => "Fortify",
        18 => "Operate controller",
        19 => "Operate factory",
        _ => "Unknown power",
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Power {
    pub id: u32,
    pub name: String,
    pub level: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PowerCreep {
    pub id: String,
    pub name: String,
    pub class: String,
    pub level: u32,
    pub powers: Vec<Power>,
    /// Where it is while spawned.
    pub shard: Option<String>,
    pub room: Option<String>,
    /// The game tick it dies at, while spawned (time to live = this minus the shard's tick).
    pub age_time: Option<i64>,
    pub hits: Option<u64>,
    pub hits_max: Option<u64>,
    /// Unix milliseconds until which it cannot be spawned again.
    pub spawn_cooldown: Option<i64>,
    /// Unix milliseconds when it is deleted, if a delete is pending.
    pub delete_time: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PowerView {
    /// Power processed in all, the GPL points.
    pub power: f64,
    pub level: u32,
    /// Progress to the next level, 0..1.
    pub progress: f64,
    /// Levels taken by power creeps (one for each creep and one for each of its levels).
    pub used: u32,
    pub creeps: Vec<PowerCreep>,
    /// The game tick of each shard a power creep is spawned on (for its time to live).
    pub game_times: std::collections::BTreeMap<String, i64>,
}

/// GPL level and progress to the next one from the power points.
pub fn gpl(power: f64) -> (u32, f64) {
    let level = (power.max(0.0) / POWER_LEVEL_MULTIPLY).sqrt().floor() as u32;
    let this = POWER_LEVEL_MULTIPLY * (level as f64).powi(2);
    let next = POWER_LEVEL_MULTIPLY * ((level + 1) as f64).powi(2);
    (level, ((power - this) / (next - this)).clamp(0.0, 1.0))
}

fn int(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_f64().map(|f| f as i64))
}

pub fn parse_list(v: &Value) -> Vec<PowerCreep> {
    let mut out: Vec<PowerCreep> = v["list"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|c| {
            let mut powers: Vec<Power> = c["powers"]
                .as_object()
                .map(|m| {
                    m.iter()
                        .filter_map(|(k, p)| {
                            let id = k.parse().ok()?;
                            Some(Power { id, name: power_name(id).into(), level: int(&p["level"]).unwrap_or(0) as u32 })
                        })
                        .collect()
                })
                .unwrap_or_default();
            powers.sort_by_key(|p| p.id);
            let text = |k: &str| c[k].as_str().filter(|s| !s.is_empty()).map(String::from);
            PowerCreep {
                id: text("_id").unwrap_or_default(),
                name: text("name").unwrap_or_default(),
                class: text("className").unwrap_or_else(|| "operator".into()),
                level: int(&c["level"]).unwrap_or(0) as u32,
                powers,
                shard: text("shard"),
                room: text("room"),
                age_time: int(&c["ageTime"]),
                hits: int(&c["hits"]).map(|h| h as u64),
                hits_max: int(&c["hitsMax"]).map(|h| h as u64),
                spawn_cooldown: int(&c["spawnCooldownTime"]),
                delete_time: int(&c["deleteTime"]),
            }
        })
        .collect();
    out.sort_by(|a, b| b.level.cmp(&a.level).then_with(|| a.name.cmp(&b.name)));
    out
}

pub fn view(power: f64, creeps: Vec<PowerCreep>) -> PowerView {
    let (level, progress) = gpl(power);
    let used = creeps.iter().map(|c| c.level + 1).sum();
    PowerView { power, level, progress, used, creeps, game_times: Default::default() }
}

/// The GPL and the power creeps of the session's player.
pub async fn load(s: &Session) -> Result<PowerView> {
    let me = s.get("/api/auth/me").await?;
    let list = s.get("/api/game/power-creeps/list").await?;
    let mut v = view(me["power"].as_f64().unwrap_or(0.0), parse_list(&list));
    let shards: std::collections::BTreeSet<String> = v.creeps.iter().filter_map(|c| c.shard.clone()).collect();
    for shard in shards.into_iter().filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric())) {
        if let Ok(t) = s.get(&crate::api::with_shard("/api/game/time", Some(&shard))).await {
            if let Some(t) = t["time"].as_i64() {
                v.game_times.insert(shard, t);
            }
        }
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn gpl_levels() {
        assert_eq!(gpl(0.0), (0, 0.0));
        assert_eq!(gpl(1000.0).0, 1);
        assert_eq!(gpl(3999.0).0, 1);
        assert_eq!(gpl(4000.0), (2, 0.0));
        let (l, p) = gpl(436_738.0);
        assert_eq!(l, 20);
        assert!((p - (436_738.0 - 400_000.0) / 41_000.0).abs() < 1e-9);
    }

    #[test]
    fn parses_the_list() {
        let v = json!({"ok": 1, "list": [
            {"_id": "a1", "className": "operator", "level": 2, "name": "Opal", "powers": {"19": {"level": 1}, "1": {"level": 1}},
             "shard": null, "spawnCooldownTime": 1771204292120_i64, "deleteTime": null, "hitsMax": 3000},
            {"_id": "b2", "className": "operator", "level": 5, "name": "Basalt", "powers": {"1": {"level": 3}, "6": {"level": 2}},
             "shard": "shard3", "room": "W7N7", "x": 20, "y": 21, "ageTime": 58_317_000, "hits": 6000, "hitsMax": 6000}
        ]});
        let l = parse_list(&v);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].name, "Basalt", "highest level first");
        assert_eq!(l[0].shard.as_deref(), Some("shard3"));
        assert_eq!(l[0].age_time, Some(58_317_000));
        assert_eq!(l[1].powers.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Generate ops", "Operate factory"]);
        assert_eq!(l[1].shard, None);
        assert_eq!(l[1].spawn_cooldown, Some(1771204292120));
        let v = view(436_738.0, l);
        assert_eq!((v.level, v.used), (20, 3 + 6));
        assert!(parse_list(&json!({"ok": 1})).is_empty());
    }
}
