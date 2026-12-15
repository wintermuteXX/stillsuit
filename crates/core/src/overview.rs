//! The statistics the official server keeps per room (the client's Overview), read only.
//! `GET /api/user/overview?interval=8|180|1440&statName=<stat>` answers
//! `{totals: {<stat>: n, ...}, statsMax, shards: {<shard>: {rooms: [...], stats: {<room>: [{endTime, value}]}, gametimes}}}`.
//! The interval is the length of one value in minutes (8 values for 8 and 180, 7 for 1440, so about an hour, a day
//! and a week); `endTime × interval` is the end of the value in unix minutes. `totals` has every stat, the per-room
//! values only the one asked for. Answers are kept for 5 minutes.

use std::{
    collections::{BTreeMap, HashMap},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

use serde::Serialize;
use serde_json::Value;

use crate::{session::Session, Error, Result};

pub const KEEP: Duration = Duration::from_secs(300);

/// The stats the server keeps, with a name for people.
pub const STATS: [(&str, &str); 7] = [
    ("energyHarvested", "Energy harvested"),
    ("energyControl", "Energy to controllers"),
    ("energyCreeps", "Energy on creeps"),
    ("energyConstruction", "Energy on construction"),
    ("creepsProduced", "Creeps produced"),
    ("creepsLost", "Creeps lost"),
    ("powerProcessed", "Power processed"),
];

pub fn valid_stat(s: &str) -> bool {
    STATS.iter().any(|(k, _)| *k == s)
}

pub fn valid_interval(i: u32) -> bool {
    matches!(i, 8 | 180 | 1440)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Series {
    pub shard: String,
    pub room: String,
    /// (end of the value in unix seconds, value)
    pub points: Vec<(i64, f64)>,
    pub total: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Overview {
    pub interval: u32,
    pub stat: String,
    /// Every stat over the whole interval, all rooms together.
    pub totals: BTreeMap<String, f64>,
    /// Per room, rooms with the most first.
    pub series: Vec<Series>,
}

pub fn parse(v: &Value, interval: u32, stat: &str) -> Overview {
    let totals = v["totals"]
        .as_object()
        .map(|m| m.iter().filter_map(|(k, n)| Some((k.clone(), n.as_f64()?))).collect())
        .unwrap_or_default();
    let mut series = Vec::new();
    if let Some(shards) = v["shards"].as_object() {
        for (shard, sv) in shards {
            let Some(stats) = sv["stats"].as_object() else { continue };
            for (room, points) in stats {
                let points: Vec<(i64, f64)> = points
                    .as_array()
                    .map(|a| a.as_slice())
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|p| Some((p["endTime"].as_i64()? * interval as i64 * 60, p["value"].as_f64().unwrap_or(0.0))))
                    .collect();
                let total = points.iter().map(|p| p.1).sum();
                series.push(Series { shard: shard.clone(), room: room.clone(), points, total });
            }
        }
    }
    series.sort_by(|a, b| b.total.total_cmp(&a.total).then_with(|| a.room.cmp(&b.room)));
    Overview { interval, stat: stat.to_string(), totals, series }
}

fn cache() -> &'static Mutex<HashMap<String, (Instant, Overview)>> {
    static C: OnceLock<Mutex<HashMap<String, (Instant, Overview)>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// One stat over one interval; `fresh` asks again unless the last answer is under a minute old.
pub async fn load(s: &Session, interval: u32, stat: &str, fresh: bool) -> Result<Overview> {
    if !valid_interval(interval) || !valid_stat(stat) {
        return Err(Error::Profile(format!("no such statistic: {stat} over {interval} minutes")));
    }
    // Per player: the token is part of the key (kept in memory only).
    let key = format!("{}|{}|{interval}|{stat}", s.api.base(), s.token);
    if let Some((at, o)) = cache().lock().unwrap().get(&key) {
        let age = at.elapsed();
        if age < KEEP && (!fresh || age < Duration::from_secs(60)) {
            return Ok(o.clone());
        }
    }
    let v = s.get(&format!("/api/user/overview?interval={interval}&statName={stat}")).await?;
    let o = parse(&v, interval, stat);
    cache().lock().unwrap().insert(key, (Instant::now(), o.clone()));
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_an_answer() {
        let v = json!({"ok": 1, "statsMax": 9000,
            "totals": {"energyHarvested": 300, "creepsProduced": 4},
            "shards": {
                "shard0": {"rooms": [], "stats": {}, "gametimes": [1, null]},
                "shard3": {"rooms": ["W1N1", "W2N2"], "stats": {
                    "W1N1": [{"endTime": 100, "value": 10}, {"endTime": 101, "value": 20}],
                    "W2N2": [{"endTime": 100, "value": 100}, {"endTime": 101, "value": 170}]
                }}
            }});
        let o = parse(&v, 180, "energyHarvested");
        assert_eq!(o.totals["energyHarvested"], 300.0);
        assert_eq!(o.series.len(), 2);
        assert_eq!(o.series[0].room, "W2N2", "most first");
        assert_eq!(o.series[0].total, 270.0);
        assert_eq!(o.series[1].points[0], (100 * 180 * 60, 10.0), "endTime × interval minutes");
        assert_eq!(o.series[1].shard, "shard3");
    }

    #[test]
    fn checks_what_it_asks() {
        assert!(valid_stat("energyControl") && !valid_stat("x&y=1"));
        assert!(valid_interval(1440) && !valid_interval(60));
    }
}
