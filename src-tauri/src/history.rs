//! Records values over time while the Control tab's console is connected: CPU and memory from the live connection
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

#[derive(Default)]
struct Rec {
    history: History,
    minute: i64,
    cpu: f64,
    memory: f64,
    n: u32,
    saved: i64,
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

    /// One CPU message of the live connection (about one a tick); stored as the average of each minute.
    pub fn cpu(&self, profile: &str, cpu: f64, memory: u64) {
        let t = now();
        let minute = t - t.rem_euclid(60);
        self.with(profile, |r| {
            if r.minute != minute && r.n > 0 {
                let n = r.n as f64;
                r.history.add("cpu", r.minute + 30, r.cpu / n);
                r.history.add("memory", r.minute + 30, r.memory / n / 1024.0);
                r.cpu = 0.0;
                r.memory = 0.0;
                r.n = 0;
            }
            r.minute = minute;
            r.cpu += cpu;
            r.memory += memory as f64;
            r.n += 1;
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
    if let Ok(e) = stillsuit_core::empire::load(session).await {
        recorder.add(profile, "rooms", e.rooms.len() as f64);
        recorder.add(profile, "storage_energy", e.rooms.iter().filter_map(|r| r.storage_energy).sum::<u64>() as f64);
        recorder.add(profile, "storage_used", e.rooms.iter().filter_map(|r| r.storage_used).sum::<u64>() as f64);
        recorder.add(profile, "creeps", e.rooms.iter().map(|r| r.own_creeps as u64).sum::<u64>() as f64);
    }
}
