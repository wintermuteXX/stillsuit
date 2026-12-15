//! Duels: two bots on the benchmark server, each in a start room of its own, until one has no spawn left (else the
//! higher GCL when the ticks run out). A duel is a series of runs: the two bots swap rooms on every run, so a better
//! room does not decide it. Every run starts on reset rooms (as benchmarks do).
//!
//! ```toml
//! name = "duel-near"
//! about = "One room between them: the last with a spawn wins, else the higher GCL"
//! distance = 2        # rooms from one start room to the other (1: neighbours, 2: one room between)
//! max_ticks = 20000
//! runs = 2            # sides swap each run; an even number is fair
//! tick_duration = 50
//! sample_every = 10   # seconds between looks
//! ```
//!
//! The two start rooms are chosen once per duel (free rooms with a controller and two sources) and kept, so every
//! pairing plays on the same map. Results: `<data>/duels/<name>.json`.

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    api::Api,
    benchmark::{self, Contender, BENCH_PROFILE},
    paths,
    profile::valid_name,
    scenario::{cli_json, cli_run, js, Ctx, PlayerSpec},
    secrets::SecretStore,
    server::ServerCli,
    Error, Result,
};

pub const SHIPPED: &[&str] = &[include_str!("../../../duels/duel-near.toml")];

fn default_sample() -> u64 {
    10
}
fn default_runs() -> u8 {
    2
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct DuelSpec {
    pub name: String,
    #[serde(default)]
    pub about: String,
    /// Rooms from one start room to the other (Chebyshev distance on the map).
    pub distance: u8,
    pub max_ticks: u64,
    #[serde(default = "default_runs")]
    pub runs: u8,
    #[serde(default)]
    pub tick_duration: Option<u64>,
    #[serde(default = "default_sample")]
    pub sample_every: u64,
}

impl DuelSpec {
    pub fn parse(text: &str, origin: &str) -> Result<Self> {
        let s: DuelSpec = toml::from_str(text).map_err(|e| Error::Config { path: origin.into(), message: e.to_string() })?;
        let bad = |m: &str| Err(Error::Config { path: origin.into(), message: m.into() });
        if !valid_name(&s.name) {
            return bad("name: letters, digits, - and _");
        }
        if !(1..=5).contains(&s.distance) {
            return bad("distance: 1 to 5 rooms");
        }
        if s.runs == 0 || s.runs > 10 || s.max_ticks == 0 || s.sample_every == 0 {
            return bad("runs 1–10, max_ticks and sample_every above 0");
        }
        Ok(s)
    }
}

/// Shipped duels plus `<config>/duels/*.toml` (same name replaces).
pub fn list() -> Vec<DuelSpec> {
    let mut all: BTreeMap<String, DuelSpec> = BTreeMap::new();
    for t in SHIPPED {
        if let Ok(s) = DuelSpec::parse(t, "shipped") {
            all.insert(s.name.clone(), s);
        }
    }
    if let Ok(dir) = std::fs::read_dir(paths::config_dir().join("duels")) {
        for p in dir.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "toml")) {
            if let Ok(s) = std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| DuelSpec::parse(&t, &p.display().to_string()).map_err(|e| e.to_string())) {
                all.insert(s.name.clone(), s);
            }
        }
    }
    all.into_values().collect()
}

pub fn find(name: &str) -> Result<DuelSpec> {
    list().into_iter().find(|d| d.name == name).ok_or_else(|| Error::Profile(format!("no duel {name:?}")))
}

/// One side of a duel: who played, in what version.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Side {
    pub contender: Contender,
    pub label: String,
    pub version: String,
}

impl Side {
    /// `mine:<name>` / `bot:<id>` (none for the older profile contenders).
    pub fn key(&self) -> Option<String> {
        match &self.contender {
            Contender::Bot(id) => Some(format!("bot:{id}")),
            Contender::Mine(n) => Some(format!("mine:{n}")),
            Contender::Profile(_) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DuelRun {
    /// Where A and B started (they swap every run).
    pub room_a: String,
    pub room_b: String,
    /// "a", "b", or none: a draw (or an error).
    pub winner: Option<String>,
    /// "no spawn left", "GCL", "both lost their spawns", "equal GCL".
    pub by: String,
    pub ticks: u64,
    pub gcl_a: u64,
    pub gcl_b: u64,
    pub seconds: u64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DuelResult {
    pub duel: String,
    pub a: Side,
    pub b: Side,
    pub runs: Vec<DuelRun>,
    pub wins_a: u32,
    pub wins_b: u32,
    pub draws: u32,
    /// Unix seconds.
    pub date: u64,
    pub tick_duration: Option<u64>,
}

pub fn results_path(duel: &str) -> PathBuf {
    paths::data_dir().join("duels").join(format!("{duel}.json"))
}

/// All results of a duel, oldest first.
pub fn results(duel: &str) -> Vec<DuelResult> {
    let mut v: Vec<DuelResult> = std::fs::read_to_string(results_path(duel)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    v.sort_by_key(|r| r.date);
    v
}

fn save(r: &DuelResult) -> Result<()> {
    let p = results_path(&r.duel);
    let mut all = results(&r.duel);
    all.push(r.clone());
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| Error::io(d, e))?;
    }
    std::fs::write(&p, serde_json::to_string_pretty(&all).expect("json")).map_err(|e| Error::io(p, e))
}

/// Map position of a room name: `W0N0` is (-1, -1), `E0S0` is (0, 0).
pub fn room_xy(room: &str) -> Option<(i32, i32)> {
    let b = room.as_bytes();
    let (h, rest) = (b.first()?, &room[1..]);
    let split = rest.find(['N', 'S'])?;
    let (x, v) = (rest[..split].parse::<i32>().ok()?, &rest[split..]);
    let y = v[1..].parse::<i32>().ok()?;
    let x = match h {
        b'W' => -x - 1,
        b'E' => x,
        _ => return None,
    };
    let y = match v.as_bytes()[0] {
        b'N' => -y - 1,
        _ => y,
    };
    Some((x, y))
}

/// The first pair of rooms (by name) exactly `distance` apart.
pub fn pick_pair(rooms: &[String], distance: u8) -> Option<(String, String)> {
    let d = distance as i32;
    for (i, a) in rooms.iter().enumerate() {
        let Some((ax, ay)) = room_xy(a) else { continue };
        for b in &rooms[i + 1..] {
            let Some((bx, by)) = room_xy(b) else { continue };
            if (ax - bx).abs().max((ay - by).abs()) == d {
                return Some((a.clone(), b.clone()));
            }
        }
    }
    None
}

/// The duel's two start rooms: chosen once, then kept (in the benchmark server's room file, as `duel:<name>`).
async fn start_rooms(api: &Api, spec: &DuelSpec) -> Result<(String, String)> {
    let key = format!("duel:{}", spec.name);
    let path = benchmark::rooms_path();
    let mut known: BTreeMap<String, String> = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if let Some((a, b)) = known.get(&key).and_then(|v| v.split_once(' ')) {
        return Ok((a.to_string(), b.to_string()));
    }
    let free = benchmark::free_rooms(api).await?;
    let (a, b) = pick_pair(&free, spec.distance)
        .ok_or_else(|| Error::Command(format!("no two free rooms {} apart with a controller and two sources each", spec.distance)))?;
    known.insert(key, format!("{a} {b}"));
    std::fs::write(&path, serde_json::to_string_pretty(&known).expect("json")).map_err(|e| Error::io(&path, e))?;
    Ok((a, b))
}

/// Player names on the server: `Bench` first (the benchmark reset removes them), then A or B and the bot.
fn player_name(side: char, c: &Contender) -> String {
    let raw = match c {
        Contender::Bot(id) => id.clone(),
        Contender::Mine(n) | Contender::Profile(n) => n.clone(),
    };
    let clean: String = raw.chars().filter(|c| c.is_ascii_alphanumeric()).take(12).collect();
    format!("Bench{side}{clean}")
}

/// Who won a run from what was seen: spawns left and GCL of each.
pub fn decide(spawns_a: u64, spawns_b: u64, gcl_a: u64, gcl_b: u64, out_of_ticks: bool) -> Option<(Option<char>, &'static str)> {
    match (spawns_a, spawns_b) {
        (0, 0) => Some((None, "both lost their spawns")),
        (0, _) => Some((Some('b'), "no spawn left")),
        (_, 0) => Some((Some('a'), "no spawn left")),
        _ if !out_of_ticks => None,
        _ if gcl_a > gcl_b => Some((Some('a'), "GCL")),
        _ if gcl_b > gcl_a => Some((Some('b'), "GCL")),
        _ => Some((None, "equal GCL")),
    }
}

fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Runs a duel between `a` and `b` on the benchmark server. `log` gets progress lines. The result is saved.
pub async fn run(spec: &DuelSpec, a: &Contender, b: &Contender, secrets: Arc<dyn SecretStore>, mut log: impl FnMut(&str) + Send) -> Result<DuelResult> {
    if a == b {
        return Err(Error::Profile("a duel needs two different bots".into()));
    }
    let mut sides = Vec::new();
    for c in [a, b] {
        let mut l = |m: &str| log(m);
        let code = crate::mybots::code(&c.bot()?, &mut l).await?;
        sides.push((Side { contender: c.clone(), label: code.label.clone(), version: code.version.clone() }, code.modules));
    }
    let bench = benchmark::ensure_running(secrets.as_ref(), &mut log).await?;
    let ctx = Ctx {
        api: Api::new(&bench.url),
        session: None,
        cli: Arc::new(ServerCli::for_profile(BENCH_PROFILE, &bench)?),
        me_id: String::new(),
        user_ids: Mutex::new(HashMap::new()),
    };
    let (room1, room2) = start_rooms(&ctx.api, spec).await?;
    log(&format!("start rooms {room1} and {room2}"));
    let old_duration = cli_run(&ctx.cli, "system.getTickDuration()".into()).await.ok().and_then(|s| s.chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse::<u64>().ok());
    if let Some(d) = spec.tick_duration {
        cli_run(&ctx.cli, format!("system.setTickDuration({d})")).await?;
    }

    let mut runs = Vec::new();
    for n in 0..spec.runs {
        // Sides swap every run.
        let (ra, rb) = if n % 2 == 0 { (&room1, &room2) } else { (&room2, &room1) };
        let pa = PlayerSpec { name: player_name('A', a), room: ra.clone(), bot: "zeswarm".into(), code: Some("@profile".into()), rcl: None, towers: None, keep: false };
        let pb = PlayerSpec { name: player_name('B', b), room: rb.clone(), ..pa.clone() };
        log(&format!("run {}/{}: {} in {ra}, {} in {rb}", n + 1, spec.runs, sides[0].0.label, sides[1].0.label));
        let result = one_run(&ctx, spec, (&pa, &sides[0].1), (&pb, &sides[1].1), &mut log).await;
        let _ = ctx.remove_player(&pa).await;
        let _ = ctx.remove_player(&pb).await;
        let r = result.unwrap_or_else(|e| DuelRun {
            room_a: ra.clone(),
            room_b: rb.clone(),
            winner: None,
            by: "error".into(),
            ticks: 0,
            gcl_a: 0,
            gcl_b: 0,
            seconds: 0,
            error: Some(e.to_string()),
        });
        let who = match r.winner.as_deref() {
            Some("a") => sides[0].0.label.clone(),
            Some("b") => sides[1].0.label.clone(),
            _ => "nobody".into(),
        };
        log(&format!("run {}: {who} won ({}) after {} ticks", n + 1, r.by, r.ticks));
        runs.push(r);
    }
    if let (Some(_), Some(d)) = (spec.tick_duration, old_duration) {
        let _ = cli_run(&ctx.cli, format!("system.setTickDuration({d})")).await;
    }
    let count = |w: Option<&str>| runs.iter().filter(|r| r.error.is_none() && r.winner.as_deref() == w).count() as u32;
    let mut sides = sides.into_iter().map(|(s, _)| s);
    let result = DuelResult {
        duel: spec.name.clone(),
        a: sides.next().expect("two"),
        b: sides.next().expect("two"),
        wins_a: count(Some("a")),
        wins_b: count(Some("b")),
        draws: count(None),
        runs,
        date: now_unix(),
        tick_duration: spec.tick_duration,
    };
    save(&result)?;
    Ok(result)
}

async fn one_run(
    ctx: &Ctx<'_>,
    spec: &DuelSpec,
    (pa, code_a): (&PlayerSpec, &serde_json::Map<String, Value>),
    (pb, code_b): (&PlayerSpec, &serde_json::Map<String, Value>),
    log: &mut (impl FnMut(&str) + Send),
) -> Result<DuelRun> {
    benchmark::reset_room(ctx, &pa.room).await?;
    benchmark::reset_room(ctx, &pb.room).await?;
    let id_a = ctx.create_player(pa, Path::new("."), Some(code_a), log).await?;
    let id_b = ctx.create_player(pb, Path::new("."), Some(code_b), log).await?;
    let clock = Instant::now();
    let game_time = || async { ctx.api.get_public("/api/game/time").await.map(|v| v["time"].as_u64().unwrap_or(0)) };
    let t0 = game_time().await?;
    let deadline = clock + Duration::from_secs(spec.max_ticks.saturating_mul(2).max(600) + 300);
    let look = format!(
        "Promise.all([{a}, {b}].map((id) => Promise.all([storage.db['rooms.objects'].find({{ type: 'spawn', user: id }}), storage.db.users.findOne({{ _id: id }})]).then(([s, u]) => [s.length, (u && u.gcl) || 0])))",
        a = js(&id_a),
        b = js(&id_b)
    );
    loop {
        let tick = game_time().await?.saturating_sub(t0);
        let v = cli_json(&ctx.cli, look.clone()).await?;
        let n = |i: usize, j: usize| v[i][j].as_f64().unwrap_or(0.0) as u64;
        let (sa, ga, sb, gb) = (n(0, 0), n(0, 1), n(1, 0), n(1, 1));
        let out = tick >= spec.max_ticks || Instant::now() > deadline;
        if let Some((winner, by)) = decide(sa, sb, ga, gb, out) {
            return Ok(DuelRun {
                room_a: pa.room.clone(),
                room_b: pb.room.clone(),
                winner: winner.map(|c| c.to_string()),
                by: by.into(),
                ticks: tick,
                gcl_a: ga,
                gcl_b: gb,
                seconds: clock.elapsed().as_secs(),
                error: None,
            });
        }
        if tick > 0 && tick % 1000 < spec.sample_every.max(1) * 2 {
            log(&format!("tick {tick}: spawns {sa}:{sb}, GCL {ga}:{gb}"));
        }
        tokio::time::sleep(Duration::from_secs(spec.sample_every)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_parse() {
        let all: Vec<_> = SHIPPED.iter().map(|t| DuelSpec::parse(t, "s").unwrap()).collect();
        assert!(all.iter().any(|d| d.name == "duel-near" && d.runs % 2 == 0));
        assert!(DuelSpec::parse("name='x'\ndistance=0\nmax_ticks=1", "t").is_err());
        assert!(DuelSpec::parse("name='x'\ndistance=2\nmax_ticks=1\nruns=0", "t").is_err());
    }

    #[test]
    fn rooms_on_the_map() {
        assert_eq!(room_xy("W0N0"), Some((-1, -1)));
        assert_eq!(room_xy("E0S0"), Some((0, 0)));
        assert_eq!(room_xy("W3N10"), Some((-4, -11)));
        assert_eq!(room_xy("E2S5"), Some((2, 5)));
        assert_eq!(room_xy("X1N1"), None);
        let free: Vec<String> = ["W1N1", "W2N1", "W3N1", "W5N5"].iter().map(|s| s.to_string()).collect();
        assert_eq!(pick_pair(&free, 1), Some(("W1N1".into(), "W2N1".into())));
        assert_eq!(pick_pair(&free, 2), Some(("W1N1".into(), "W3N1".into())));
        assert_eq!(pick_pair(&free, 5), None);
    }

    #[test]
    fn who_wins() {
        assert_eq!(decide(1, 1, 5, 9, false), None);
        assert_eq!(decide(0, 1, 5, 9, false), Some((Some('b'), "no spawn left")));
        assert_eq!(decide(2, 0, 0, 9, false), Some((Some('a'), "no spawn left")));
        assert_eq!(decide(0, 0, 5, 9, false), Some((None, "both lost their spawns")));
        assert_eq!(decide(1, 1, 9, 5, true), Some((Some('a'), "GCL")));
        assert_eq!(decide(1, 1, 5, 5, true), Some((None, "equal GCL")));
        assert_eq!(player_name('A', &Contender::Mine("my-bot".into())), "BenchAmybot");
    }
}
