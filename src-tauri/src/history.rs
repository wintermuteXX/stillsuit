//! Records values over time while the Room View tab's console is connected: CPU and memory from the live connection
//! (averaged per minute), and every few minutes GCL and the rooms' storage (one empire summary). Stored per profile
//! by `stillsuit_core::history`, read by the History tab.

use std::{
    collections::{BTreeMap, HashMap},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

use stillsuit_core::history::History;

/// How often the slower values (GCL, storage) are sampled.
pub const SLOW_EVERY: std::time::Duration = std::time::Duration::from_secs(300);
const SAVE_EVERY: i64 = 120;

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// One minute's CPU messages of one shard (or of the one world), to average.
#[derive(Default)]
struct Minute {
    minute: i64,
    cpu: f64,
    memory: f64,
    n: u32,
}

#[derive(Default)]
struct Rec {
    history: History,
    /// By metric suffix: "" for a server without shards, "@shard3" on the MMO.
    minutes: HashMap<String, Minute>,
    saved: i64,
}

/// The metric's name for a shard: `cpu@shard3`; plain `cpu` without a shard.
pub fn metric(name: &str, shard: Option<&str>) -> String {
    match shard {
        Some(s) => format!("{name}@{s}"),
        None => name.to_string(),
    }
}

#[derive(Default)]
pub struct Recorder {
    profiles: Mutex<HashMap<String, Rec>>,
}

impl Recorder {
    fn with<T>(&self, profile: &str, f: impl FnOnce(&mut Rec) -> T) -> T {
        let mut all = self.profiles.lock().unwrap();
        let rec = all.entry(profile.to_string()).or_insert_with(|| Rec { history: History::load(profile), ..Default::default() });
        let out = f(rec);
        let t = now();
        if t - rec.saved >= SAVE_EVERY {
            rec.saved = t;
            if let Err(e) = rec.history.save(profile) {
                eprintln!("stillsuit: history for {profile}: {e}");
            }
        }
        out
    }

    /// One CPU message of the live connection (about one a tick, per shard on the MMO); stored as the average of
    /// each minute, per shard when the message names one.
    pub fn cpu(&self, profile: &str, shard: Option<&str>, cpu: f64, memory: u64) {
        self.cpu_at(now(), profile, shard, cpu, memory);
    }

    fn cpu_at(&self, t: i64, profile: &str, shard: Option<&str>, cpu: f64, memory: u64) {
        let minute = t - t.rem_euclid(60);
        self.with(profile, |r| {
            let m = r.minutes.entry(shard.map(|s| format!("@{s}")).unwrap_or_default()).or_default();
            if m.minute != minute && m.n > 0 {
                let n = m.n as f64;
                r.history.add(&metric("cpu", shard), m.minute + 30, m.cpu / n);
                r.history.add(&metric("memory", shard), m.minute + 30, m.memory / n / 1024.0);
                *m = Minute::default();
            }
            m.minute = minute;
            m.cpu += cpu;
            m.memory += memory as f64;
            m.n += 1;
        });
    }

    pub fn add(&self, profile: &str, metric: &str, value: f64) {
        let t = now();
        self.with(profile, |r| r.history.add(metric, t, value));
    }

    pub fn since(&self, profile: &str, metrics: &[String], since: i64) -> BTreeMap<String, Vec<(i64, f64)>> {
        self.with(profile, |r| r.history.since(metrics, since))
    }

    /// Writes everything (on quit).
    pub fn flush(&self) {
        for (profile, r) in self.profiles.lock().unwrap().iter() {
            let _ = r.history.save(profile);
        }
    }
}

/// GCL and the rooms' storage, sampled every few minutes by the console task.
pub async fn sample_slow(recorder: &Recorder, profile: &str, session: &stillsuit_core::session::Session) {
    if let Ok(me) = session.me().await {
        if let (Some(level), Some(progress)) = (me.gcl_level, me.gcl_progress) {
            recorder.add(profile, "gcl", level as f64 + progress);
        }
    }
    // All shards together, and on the MMO each shard on its own (`storage_energy@shard3`).
    if let Ok(parts) = stillsuit_core::empire::load_all(session).await {
        let sums = |rooms: &[&stillsuit_core::empire::RoomSummary]| {
            [
                ("rooms", rooms.len() as f64),
                ("storage_energy", rooms.iter().filter_map(|r| r.storage_energy).sum::<u64>() as f64),
                ("storage_used", rooms.iter().filter_map(|r| r.storage_used).sum::<u64>() as f64),
                ("creeps", rooms.iter().map(|r| r.own_creeps as u64).sum::<u64>() as f64),
            ]
        };
        let all: Vec<_> = parts.iter().flat_map(|e| e.rooms.iter()).collect();
        for (name, v) in sums(&all) {
            recorder.add(profile, name, v);
        }
        for e in parts.iter().filter(|e| e.shard.is_some()) {
            for (name, v) in sums(&e.rooms.iter().collect::<Vec<_>>()) {
                recorder.add(profile, &metric(name, e.shard.as_deref()), v);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_is_kept_as_the_average_of_a_minute() {
        let _dirs = crate::test_dirs();
        let r = Recorder::default();
        let t = now();
        let start = t - t.rem_euclid(60) - 120;
        for (s, cpu) in [(1, 10.0), (30, 20.0), (59, 60.0), (61, 5.0)] {
            r.cpu_at(start + s, "p", None, cpu, 2048);
        }
        // The other shard has a minute of its own.
        r.cpu_at(start + 1, "p", Some("shard3"), 7.0, 1024);
        r.cpu_at(start + 62, "p", Some("shard3"), 9.0, 1024);
        let got = r.since("p", &["cpu".into(), "memory".into(), "cpu@shard3".into()], start);
        assert_eq!(got["cpu"], [(start + 30, 30.0)], "the running minute is not there yet");
        assert_eq!(got["memory"], [(start + 30, 2.0)]);
        assert_eq!(got["cpu@shard3"], [(start + 30, 7.0)]);
        // Written on quit, read by the next start.
        r.flush();
        assert_eq!(Recorder::default().since("p", &["cpu".into()], start)["cpu"], [(start + 30, 30.0)]);
    }
}
