//! Recorded values over time (CPU, memory, GCL, storage …) per profile, for the History tab. Recent values are kept
//! as they came (48 hours), older ones as hourly averages, 30 days in all. One JSON file per profile in
//! `<data>/history/`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{paths, Result};

pub const FINE_FOR: i64 = 48 * 3600;
pub const KEEP_FOR: i64 = 30 * 24 * 3600;
const HOUR: i64 = 3600;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename = "HistorySeries")] // its name in the UI bindings (another type has the same)
pub struct Series {
    /// `(unix seconds, value)`, recent.
    #[serde(default)]
    pub fine: Vec<(i64, f64)>,
    /// `(start of the hour, average, number of values)`, older.
    #[serde(default)]
    pub hourly: Vec<(i64, f64, u32)>,
}

impl Series {
    pub fn add(&mut self, at: i64, value: f64) {
        if !value.is_finite() {
            return;
        }
        self.fine.push((at, value));
        self.compact(at);
    }

    /// Moves values older than 48 hours into hourly averages and drops what is older than 30 days.
    pub fn compact(&mut self, now: i64) {
        let cut = now - FINE_FOR;
        let old: Vec<(i64, f64)> = self.fine.iter().copied().filter(|(t, _)| *t < cut).collect();
        if !old.is_empty() {
            self.fine.retain(|(t, _)| *t >= cut);
            for (t, v) in old {
                let hour = t - t.rem_euclid(HOUR);
                match self.hourly.iter_mut().find(|h| h.0 == hour) {
                    Some(h) => {
                        h.1 = (h.1 * h.2 as f64 + v) / (h.2 + 1) as f64;
                        h.2 += 1;
                    }
                    None => self.hourly.push((hour, v, 1)),
                }
            }
            self.hourly.sort_by_key(|h| h.0);
        }
        self.hourly.retain(|h| h.0 >= now - KEEP_FOR);
    }

    /// Values since `since`, oldest first; hourly averages stand at the middle of their hour.
    pub fn since(&self, since: i64) -> Vec<(i64, f64)> {
        let mut out: Vec<(i64, f64)> = self.hourly.iter().map(|h| (h.0 + HOUR / 2, h.1)).filter(|(t, _)| *t >= since).collect();
        out.extend(self.fine.iter().copied().filter(|(t, _)| *t >= since));
        out
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct History {
    #[serde(default)]
    pub series: BTreeMap<String, Series>,
}

fn file(profile: &str) -> std::path::PathBuf {
    let safe: String = profile.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    paths::data_dir().join("history").join(format!("{safe}.json"))
}

impl History {
    pub fn load(profile: &str) -> History {
        crate::store::read_json(&file(profile))
    }

    pub fn save(&self, profile: &str) -> Result<()> {
        crate::store::write_json(&file(profile), self)
    }

    pub fn add(&mut self, metric: &str, at: i64, value: f64) {
        self.series.entry(metric.to_string()).or_default().add(at, value);
    }

    /// The time of the newest value of a metric.
    pub fn last(&self, metric: &str) -> Option<i64> {
        let s = self.series.get(metric)?;
        s.fine.last().map(|p| p.0).or_else(|| s.hourly.last().map(|h| h.0))
    }

    /// Drops what is too old in every metric, also in those nothing is added to any more (rooms lost long ago).
    pub fn forget(&mut self, now: i64) {
        self.series.retain(|_, s| {
            s.compact(now);
            !s.fine.is_empty() || !s.hourly.is_empty()
        });
    }

    /// The metrics kept per room (`W1N1/energy`, on the MMO `W1N1/energy@shard3`) with their values since `since`.
    pub fn rooms_since(&self, since: i64) -> BTreeMap<String, Vec<(i64, f64)>> {
        self.series.iter().filter(|(k, _)| k.contains('/')).map(|(k, s)| (k.clone(), s.since(since))).filter(|(_, v)| !v.is_empty()).collect()
    }

    pub fn since(&self, metrics: &[String], since: i64) -> BTreeMap<String, Vec<(i64, f64)>> {
        metrics.iter().map(|m| (m.clone(), self.series.get(m).map(|s| s.since(since)).unwrap_or_default())).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn condenses_and_forgets() {
        let mut s = Series::default();
        let start = 1_000_000 * HOUR;
        // Two values in the same hour, long ago, then one now.
        s.add(start, 10.0);
        s.add(start + 60, 20.0);
        let now = start + 3 * 24 * HOUR;
        s.add(now, 5.0);
        assert_eq!(s.fine, vec![(now, 5.0)], "older than 48 h left the fine list");
        assert_eq!(s.hourly, vec![(start, 15.0, 2)], "averaged per hour");
        assert_eq!(s.since(0), vec![(start + HOUR / 2, 15.0), (now, 5.0)]);
        assert_eq!(s.since(now - 10), vec![(now, 5.0)]);
        s.add(now + 31 * 24 * HOUR, 1.0);
        assert!(s.hourly.iter().all(|h| h.0 >= now), "older than 30 days is gone");
        s.add(now, f64::NAN);
        assert!(s.fine.iter().all(|(_, v)| v.is_finite()));
    }

    #[test]
    fn rooms_and_forgetting() {
        let mut h = History::default();
        let now = 1_000_000 * HOUR;
        h.add("cpu", now, 1.0);
        h.add("W1N1/creeps@shard3", now, 7.0);
        h.add("W9N9/creeps", now - 40 * 24 * HOUR, 3.0);
        assert_eq!(h.last("cpu"), Some(now));
        assert_eq!(h.last("nothing"), None);
        h.forget(now);
        assert_eq!(h.series.keys().collect::<Vec<_>>(), vec!["W1N1/creeps@shard3", "cpu"]);
        assert_eq!(h.rooms_since(0), [("W1N1/creeps@shard3".to_string(), vec![(now, 7.0)])].into());
        assert!(h.rooms_since(now + 1).is_empty());
    }

    #[test]
    fn file_round_trip() {
        let d = tempfile::tempdir().unwrap();
        let _env = crate::paths::TEST_ENV.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("STILLSUIT_DATA_DIR", d.path());
        let mut h = History::default();
        h.add("cpu", 100, 12.5);
        h.save("my profile").unwrap();
        assert_eq!(History::load("my profile"), h);
        assert!(d.path().join("history/my_profile.json").exists());
    }
}
