//! Records values over time while the Room View tab's console is connected: CPU and memory from the live connection
//! (averaged per minute), and every few minutes GCL, credits and the own rooms, each on its own too (one empire summary). Stored per profile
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
        let rec = all.entry(profile.to_string()).or_insert_with(|| {
            let mut history = History::load(profile);
            history.forget(now());
            Rec { history, ..Default::default() }
        });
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

    /// Values with their own times, of each metric those newer than what is kept.
    fn add_newer(&self, profile: &str, values: BTreeMap<String, BTreeMap<i64, f64>>) {
        self.with(profile, |r| {
            for (name, points) in values {
                let last = r.history.last(&name).unwrap_or(0);
                for (t, v) in points.range(last + 1..) {
                    r.history.add(&name, *t, *v);
                }
            }
        });
    }

    /// What is kept per room (see `History::rooms_since`).
    pub fn rooms_since(&self, profile: &str, since: i64) -> BTreeMap<String, Vec<(i64, f64)>> {
        self.with(profile, |r| r.history.rooms_since(since))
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

/// What our question for the bucket answers with, before the number.
const BUCKET_MARK: &str = "@stillsuit-bucket ";

/// Asks the game for the CPU bucket, on the MMO on each shard with rooms. No server API has it, but the game's
/// console tells: the answer comes back over the console (see [`take_bucket`]). It only reads.
pub async fn ask_bucket(session: &stillsuit_core::session::Session) {
    let expression = format!("'{BUCKET_MARK}'+Game.cpu.bucket");
    let Ok(shards) = stillsuit_core::shards::detect(session, &Default::default()).await else { return };
    if shards.is_empty() {
        let _ = session.console(&expression).await;
    }
    for s in shards.iter().filter(|s| s.rooms > 0) {
        let _ = session.on_shard(Some(s.name.clone())).console(&expression).await;
    }
}

/// Takes the answers to [`ask_bucket`] out of a console event and passes them on (shard, bucket); none when nothing
/// else was in it.
pub fn take_bucket(event: stillsuit_core::socket::SocketEvent, mut found: impl FnMut(Option<&str>, f64)) -> Option<stillsuit_core::socket::SocketEvent> {
    use stillsuit_core::socket::SocketEvent;
    let SocketEvent::Result { shard, mut lines } = event else { return Some(event) };
    let had = lines.len();
    lines.retain(|l| match l.strip_prefix(BUCKET_MARK) {
        Some(v) => {
            if let Some(v) = v.trim().parse::<f64>().ok().filter(|v| v.is_finite()) {
                found(shard.as_deref(), v);
            }
            false
        }
        None => true,
    });
    (had == 0 || !lines.is_empty()).then_some(SocketEvent::Result { shard, lines })
}

/// The most ticks between two looks at a room from which a rate is told; longer, and the average says little.
const MOST_TICKS: u64 = 5_000;

/// What the last look saw, to tell rates from the next.
#[derive(Default)]
pub struct Before {
    /// Per shard: when, and the game time.
    ticks: HashMap<Option<String>, (i64, u64)>,
    /// Per shard and room: the controller's level and points.
    points: HashMap<(Option<String>, String), (u32, f64)>,
}

/// The values of one shard at one look, by metric (without the shard): of the rooms together and of each
/// (`W1N1/creeps`).
fn values_of(e: &stillsuit_core::empire::Empire, before: &mut Before, at: i64) -> Vec<(String, f64)> {
    let mut out: Vec<(String, f64)> = Vec::new();
    let ticks = e.game_time.and_then(|t| {
        let (at0, t0) = before.ticks.insert(e.shard.clone(), (at, t))?;
        let n = t.checked_sub(t0).filter(|n| (1..=MOST_TICKS).contains(n))?;
        Some((n as f64, (at - at0) as f64))
    });
    if let Some((n, secs)) = ticks {
        out.push(("tick".into(), secs / n));
    }
    let mut upgrade = None;
    for r in &e.rooms {
        let mut room = |name: &str, v: f64| out.push((format!("{}/{name}", r.room), v));
        room("level", r.level as f64);
        room("creeps", r.own_creeps as f64);
        if let Some(p) = r.progress {
            room("progress", p * 100.0);
        }
        if let Some(s) = r.storage_energy {
            room("storage", s as f64);
        }
        if r.spawns > 0 {
            room("spawning", r.spawning.len() as f64 * 100.0 / r.spawns as f64);
        }
        let key = (e.shard.clone(), r.room.clone());
        let Some(points) = r.points() else {
            before.points.remove(&key);
            continue;
        };
        let was = before.points.insert(key, (r.level, points));
        if let (Some(was), Some((n, _))) = (was, ticks) {
            if let Some(up) = stillsuit_core::empire::upgraded(was, (r.level, points)) {
                room("upgrade", up / n);
                *upgrade.get_or_insert(0.0) += up / n;
            }
        }
    }
    if let Some(up) = upgrade {
        out.push(("upgrade".into(), up));
    }
    out
}

/// Energy harvested per hour, by metric with its shard and by time: each room's and all together. The server's
/// newest value may still be growing, so only those that ended are taken.
fn harvest_of(o: &stillsuit_core::overview::Overview, now: i64) -> BTreeMap<String, BTreeMap<i64, f64>> {
    let per_hour = 60.0 / o.interval as f64;
    let mut out: BTreeMap<String, BTreeMap<i64, f64>> = BTreeMap::new();
    for s in &o.series {
        for (t, v) in s.points.iter().filter(|(t, _)| *t <= now) {
            let shard = Some(s.shard.as_str());
            for name in ["harvest".to_string(), metric("harvest", shard), metric(&format!("{}/harvest", s.room), shard)] {
                *out.entry(name).or_default().entry(*t).or_default() += v * per_hour;
            }
        }
    }
    out
}

/// GCL, credits and what the rooms tell, sampled every few minutes by the console task.
pub async fn sample_slow(recorder: &Recorder, profile: &str, session: &stillsuit_core::session::Session, before: &mut Before) {
    if let Ok(me) = session.me().await {
        if let (Some(level), Some(progress)) = (me.gcl_level, me.gcl_progress) {
            recorder.add(profile, "gcl", level as f64 + progress);
        }
        if let (Some(level), Some(progress)) = (me.gpl_level, me.gpl_progress) {
            recorder.add(profile, "gpl", level as f64 + progress);
        }
        if let Some(credits) = me.credits {
            recorder.add(profile, "credits", credits);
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
        for e in &parts {
            for (name, v) in values_of(e, before, now()) {
                recorder.add(profile, &metric(&name, e.shard.as_deref()), v);
            }
        }
    }
    // Harvested energy only the official servers tell; their answer covers the last hour.
    if stillsuit_core::worldmap::official(session.api.base()) {
        if let Ok(o) = stillsuit_core::overview::load(session, 8, "energyHarvested", false).await {
            recorder.add_newer(profile, harvest_of(&o, now()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stillsuit_core::{empire, overview};

    #[test]
    fn only_our_answers_are_taken() {
        use stillsuit_core::socket::SocketEvent::{Log, Result};
        let mut got = Vec::new();
        let mut take = |e| take_bucket(e, |s, v| got.push((s.map(String::from), v)));
        let shard = Some("shard3".to_string());
        let mixed = Result { shard: shard.clone(), lines: vec!["OK".into(), "@stillsuit-bucket 9500".into()] };
        assert_eq!(take(mixed), Some(Result { shard: shard.clone(), lines: vec!["OK".into()] }));
        assert_eq!(take(Result { shard: None, lines: vec!["@stillsuit-bucket 42".into()] }), None);
        assert_eq!(take(Result { shard: None, lines: vec!["@stillsuit-bucket undefined".into()] }), None, "hidden, but no value");
        let log = Log { shard: None, lines: vec!["@stillsuit-bucket 1".into()] };
        assert_eq!(take(log.clone()), Some(log), "what a bot logs is its own");
        assert_eq!(got, vec![(shard, 9500.0), (None, 42.0)]);
    }

    #[test]
    fn rates_need_two_looks() {
        let look = |time, progress| empire::Empire {
            shard: Some("shard3".into()),
            game_time: Some(time),
            rooms: vec![empire::RoomSummary { room: "W1N1".into(), level: 2, progress: Some(progress), spawns: 2, spawning: vec!["a".into()], own_creeps: 4, ..Default::default() }],
            ..Default::default()
        };
        let mut before = Before::default();
        let get = |v: &[(String, f64)], k: &str| v.iter().find(|(n, _)| n == k).map(|(_, v)| *v);
        let first = values_of(&look(1000, 0.1), &mut before, 0);
        assert_eq!((get(&first, "W1N1/spawning"), get(&first, "W1N1/progress")), (Some(50.0), Some(10.0)));
        assert_eq!((get(&first, "tick"), get(&first, "W1N1/upgrade"), get(&first, "W1N1/storage")), (None, None, None));
        // 100 ticks in 300 s, 0.1 of level 2's 45 000 points.
        let second = values_of(&look(1100, 0.2), &mut before, 300);
        assert_eq!(get(&second, "tick"), Some(3.0));
        assert!((get(&second, "W1N1/upgrade").unwrap() - 45.0).abs() < 1e-6);
        assert!((get(&second, "upgrade").unwrap() - 45.0).abs() < 1e-6);
        // After a long break no rate.
        assert_eq!(get(&values_of(&look(90_000, 0.9), &mut before, 200_000), "upgrade"), None);
    }

    #[test]
    fn harvest_per_hour_once() {
        let series = |shard: &str, room: &str, v: f64| overview::Series { shard: shard.into(), room: room.into(), points: vec![(480, v), (960, v), (1440, v)], total: 0.0 };
        let o = overview::Overview { interval: 8, stat: String::new(), totals: Default::default(), series: vec![series("shard3", "W1N1", 80.0), series("shard2", "W1N1", 8.0)], shards: vec![] };
        let h = harvest_of(&o, 1000);
        assert_eq!(h["harvest"], [(480, 660.0), (960, 660.0)].into(), "the one still growing waits");
        assert_eq!(h["W1N1/harvest@shard2"][&480], 60.0);
        let r = Recorder::default();
        r.add_newer("p-harvest", harvest_of(&o, 1000));
        r.add_newer("p-harvest", harvest_of(&o, 2000));
        assert_eq!(r.since("p-harvest", &["harvest@shard3".into()], 0)["harvest@shard3"].len(), 3, "each value once");
        assert_eq!(r.rooms_since("p-harvest", 0).len(), 2);
    }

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
