//! Benchmarks: a bot (from the catalogue) or a profile's own code, alone in the same start room of a separate
//! benchmark server, measured in ticks to each RCL. Several runs; the median counts. Results go to a local
//! highscore list per benchmark.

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
    paths,
    profile::{valid_name, valid_room_name, Auth, Kind, Profile, Profiles},
    scenario::{cli_json, cli_run, js, paused, Ctx, PlayerSpec},
    secrets::SecretStore,
    server::{self, ServerCli},
    servers,
    Error, Result,
};

/// The profile benchmarks use; it points at the server "bench" in Settings → Servers.
pub const BENCH_PROFILE: &str = "bench";
/// The benchmark server's preferred port (as before #48).
pub const BENCH_PORT: u16 = 21035;
pub const CONFIG_TEMPLATE: &str = include_str!("../../../templates/bench-config.yml");
pub const SHIPPED: &[&str] = &[include_str!("../../../benchmarks/rcl4.toml"), include_str!("../../../benchmarks/rcl2.toml")];

fn default_sample() -> u64 {
    5
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct BenchmarkSpec {
    pub name: String,
    #[serde(default)]
    pub about: String,
    /// A room name, or `auto`: the first free room with a controller and two sources.
    pub room: String,
    pub target_rcl: u8,
    pub max_ticks: u64,
    pub runs: u8,
    #[serde(default)]
    pub tick_duration: Option<u64>,
    #[serde(default = "default_sample")]
    pub sample_every: u64,
}

impl BenchmarkSpec {
    pub fn parse(text: &str, origin: &str) -> Result<Self> {
        let s: BenchmarkSpec = toml::from_str(text).map_err(|e| Error::Config { path: origin.into(), message: e.to_string() })?;
        let bad = |m: &str| Err(Error::Config { path: origin.into(), message: m.into() });
        if !valid_name(&s.name) {
            return bad("name: letters, digits, - and _");
        }
        if s.room != "auto" && !valid_room_name(&s.room) {
            return bad("room: a room name or \"auto\"");
        }
        if !(2..=8).contains(&s.target_rcl) {
            return bad("target_rcl: 2 to 8");
        }
        if s.runs == 0 || s.runs > 9 || s.max_ticks == 0 || s.sample_every == 0 {
            return bad("runs 1–9, max_ticks and sample_every above 0");
        }
        Ok(s)
    }
}

/// Shipped benchmarks plus `<config>/benchmarks/*.toml` (same name replaces).
pub fn list() -> Vec<BenchmarkSpec> {
    let mut all: BTreeMap<String, BenchmarkSpec> = BTreeMap::new();
    for t in SHIPPED {
        if let Ok(s) = BenchmarkSpec::parse(t, "shipped") {
            all.insert(s.name.clone(), s);
        }
    }
    if let Ok(dir) = std::fs::read_dir(paths::config_dir().join("benchmarks")) {
        for p in dir.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "toml")) {
            if let Ok(s) = std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| BenchmarkSpec::parse(&t, &p.display().to_string()).map_err(|e| e.to_string())) {
                all.insert(s.name.clone(), s);
            }
        }
    }
    all.into_values().collect()
}

pub fn find(name: &str) -> Result<BenchmarkSpec> {
    list().into_iter().find(|b| b.name == name).ok_or_else(|| Error::Profile(format!("no benchmark {name:?}")))
}

/// Who is measured.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", content = "id", rename_all = "lowercase")]
pub enum Contender {
    /// A fetched bot from the catalogue.
    Bot(String),
    /// One of your bots (Bots → My bots).
    Mine(String),
    /// Before bots were their own thing: a profile's code folder (now the bot that profile suggests). Kept so older
    /// highscores still read.
    Profile(String),
}

impl Contender {
    /// A catalogue id (or `bot:<id>`), `mine:<name>`, or the older `@profile:<name>`.
    pub fn parse(s: &str) -> Result<Self> {
        if let Some(p) = s.strip_prefix("@profile:") {
            return if valid_name(p) { Ok(Contender::Profile(p.into())) } else { Err(Error::Profile("@profile:<name>".into())) };
        }
        Ok(match crate::mybots::BotRef::parse(s)? {
            crate::mybots::BotRef::Mine(n) => Contender::Mine(n),
            crate::mybots::BotRef::Catalogue(id) => Contender::Bot(id),
        })
    }

    pub fn key(&self) -> String {
        match self {
            Contender::Bot(id) => id.clone(),
            Contender::Mine(n) => format!("mine:{n}"),
            Contender::Profile(p) => format!("@profile:{p}"),
        }
    }

    /// What plays: a profile of before stands for the bot it suggests.
    pub(crate) fn bot(&self) -> Result<crate::mybots::BotRef> {
        use crate::mybots::BotRef;
        Ok(match self {
            Contender::Bot(id) => BotRef::Catalogue(id.clone()),
            Contender::Mine(n) => BotRef::Mine(n.clone()),
            Contender::Profile(p) => {
                crate::mybots::adopt_from_profiles();
                let profiles = Profiles::load()?;
                let (_, prof) = profiles.resolve(Some(p))?;
                BotRef::Mine(prof.bot.clone().ok_or_else(|| Error::Profile(format!("profile {p} has no bot; pick one of yours")))?)
            }
        })
    }

    /// Player name on the server: letters and digits only.
    fn player_name(&self) -> String {
        let raw = match self {
            Contender::Bot(id) => id.clone(),
            Contender::Mine(p) | Contender::Profile(p) => format!("own{p}"),
        };
        let clean: String = raw.chars().filter(|c| c.is_ascii_alphanumeric()).take(14).collect();
        format!("Bench{clean}")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunResult {
    /// Tick (since the start of the run) at which each RCL was first reached.
    pub ticks_to: BTreeMap<u8, u64>,
    pub reached: bool,
    pub ticks_run: u64,
    pub seconds: u64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Score {
    pub benchmark: String,
    pub contender: Contender,
    pub label: String,
    /// npm version, Git commit, or the own code's commit.
    pub version: String,
    pub room: String,
    pub target_rcl: u8,
    pub runs: Vec<RunResult>,
    /// Median ticks to the target over the runs that reached it, if most did.
    pub median: Option<u64>,
    pub date: u64,
    pub tick_duration: Option<u64>,
}

/// Median of the runs that reached the target; `None` unless more than half reached it.
pub fn median_ticks(runs: &[RunResult], target: u8) -> Option<u64> {
    let mut t: Vec<u64> = runs.iter().filter(|r| r.reached).filter_map(|r| r.ticks_to.get(&target).copied()).collect();
    if t.len() * 2 <= runs.len() {
        return None;
    }
    t.sort_unstable();
    Some(t[t.len() / 2])
}

pub fn highscores_path(benchmark: &str) -> PathBuf {
    paths::data_dir().join("highscores").join(format!("{benchmark}.json"))
}

/// All results of a benchmark, best first (fewest ticks; unfinished ones last).
pub fn highscores(benchmark: &str) -> Vec<Score> {
    let mut v: Vec<Score> = std::fs::read_to_string(highscores_path(benchmark)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    v.sort_by_key(|s| (s.median.is_none(), s.median.unwrap_or(u64::MAX), std::cmp::Reverse(s.date)));
    v
}

fn save_score(s: &Score) -> Result<()> {
    let p = highscores_path(&s.benchmark);
    let mut all = highscores(&s.benchmark);
    all.push(s.clone());
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| Error::io(d, e))?;
    }
    std::fs::write(&p, serde_json::to_string_pretty(&all).expect("json")).map_err(|e| Error::io(p, e))
}

// ---- the benchmark server ----

pub fn server_dir() -> PathBuf {
    servers::dir_of(servers::BENCH)
}

/// The benchmark server: one of the local servers (Settings → Servers), named "bench", made with the benchmark
/// config (zeswarm places the spawns, fast ticks) when missing, and the `bench` profile that points at it.
pub fn ensure_files() -> Result<Profile> {
    servers::adopt_old_bench();
    let info = match servers::get(servers::BENCH) {
        Some(i) => i,
        None => servers::create_on(servers::BENCH, Some(CONFIG_TEMPLATE), None, Some(BENCH_PORT))?,
    };
    let mut profiles = Profiles::load()?;
    let wanted = Profile { kind: Kind::Local, url: info.url(), auth: Auth::None, server: Some(servers::BENCH.into()), ..Profile::local_default() };
    match profiles.profiles.get(BENCH_PROFILE) {
        // A bench profile of before (its own compose file in the old folder) now uses the server.
        Some(p) if p.server.as_deref() != Some(servers::BENCH) || p.compose_file.is_some() || p.url != info.url() => {
            let mut p = p.clone();
            p.compose_file = None;
            p.server = Some(servers::BENCH.into());
            p.url = info.url();
            profiles.insert(BENCH_PROFILE, p)?;
            profiles.save()?;
        }
        Some(_) => {}
        None => {
            let default = profiles.default.clone();
            profiles.insert(BENCH_PROFILE, wanted)?;
            profiles.default = default.or(Some(BENCH_PROFILE.into()));
            profiles.save()?;
        }
    }
    Ok(profiles.profiles[BENCH_PROFILE].clone())
}

/// The benchmark server's address (after [`ensure_files`]).
pub fn bench_url() -> String {
    servers::get(servers::BENCH).map(|i| i.url()).unwrap_or_else(|| format!("http://127.0.0.1:{BENCH_PORT}"))
}

/// Starts the benchmark server (Steam key from the keychain) and waits until it answers.
pub async fn ensure_running(secrets: &dyn SecretStore, mut log: impl FnMut(&str)) -> Result<Profile> {
    let p = ensure_files()?;
    let api = Api::new(&p.url);
    if api.version().await.is_ok() {
        return Ok(p);
    }
    let info = servers::get(servers::BENCH).ok_or_else(|| Error::Command("the benchmark server is missing".into()))?;
    let key = server::steam_key(secrets)?;
    log("starting the benchmark server (the first start installs the server, a few minutes)");
    tokio::task::spawn_blocking(move || server::Compose::new(info.compose_file()).up(Some(&key)))
        .await
        .map_err(|e| Error::Command(e.to_string()))??;
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(900) {
        if api.version().await.is_ok() {
            log("benchmark server answers");
            // The world needs a moment after the API is up.
            tokio::time::sleep(Duration::from_secs(5)).await;
            return Ok(p);
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
    Err(Error::Command("the benchmark server did not answer within 15 minutes".into()))
}

pub fn stop_server() -> Result<()> {
    ensure_files()?;
    let info = servers::get(servers::BENCH).ok_or_else(|| Error::Command("the benchmark server is missing".into()))?;
    servers::stop(&info)
}

pub(crate) fn rooms_path() -> PathBuf {
    server_dir().join("rooms.json")
}

/// The start room of a benchmark. With `auto` it is chosen once and then kept, so every contender plays in the same
/// room (the room is reset before each run anyway; leftovers would otherwise make it look taken).
async fn start_room(api: &Api, spec: &BenchmarkSpec) -> Result<String> {
    if spec.room != "auto" {
        return Ok(spec.room.clone());
    }
    let mut known: BTreeMap<String, String> = std::fs::read_to_string(rooms_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if let Some(r) = known.get(&spec.name) {
        return Ok(r.clone());
    }
    let r = pick_room(api, "auto").await?;
    known.insert(spec.name.clone(), r.clone());
    let p = rooms_path();
    std::fs::write(&p, serde_json::to_string_pretty(&known).expect("json")).map_err(|e| Error::io(p, e))?;
    Ok(r)
}

/// `auto`: the first free room (by name) with a controller and two sources and no keeper lair.
async fn pick_room(api: &Api, spec_room: &str) -> Result<String> {
    if spec_room != "auto" {
        return Ok(spec_room.into());
    }
    free_rooms(api).await?.into_iter().next().ok_or_else(|| Error::Command("no free room with a controller and two sources".into()))
}

/// The free rooms (by name) with a controller and two sources, no keeper lair and nothing of a player's.
pub(crate) async fn free_rooms(api: &Api) -> Result<Vec<String>> {
    let size = api.get_world_size().await.unwrap_or(12);
    let mut rooms = crate::fishbowl::discover_rooms(api, size).await;
    rooms.sort();
    let mut out = Vec::new();
    for r in rooms {
        let v = api.room_objects(&r).await?;
        let o = v["objects"].as_array().cloned().unwrap_or_default();
        let count = |t: &str| o.iter().filter(|x| x["type"] == t).count();
        let ctl = o.iter().find(|x| x["type"] == "controller");
        let free = ctl.is_some_and(|c| c["user"].is_null() && c["reservation"].is_null());
        if free && count("source") == 2 && count("keeperLair") == 0 && !o.iter().any(|x| x["user"].is_string()) {
            out.push(r);
        }
    }
    Ok(out)
}

/// Clears the start room: players named `Bench…` removed, leftovers deleted, controller and sources reset.
pub(crate) async fn reset_room(ctx: &Ctx<'_>, room: &str) -> Result<()> {
    let names = cli_json(&ctx.cli, "storage.db.users.find({ username: { $regex: '^Bench' } }).then((u) => u.map((x) => x.username))".into()).await?;
    for n in names.as_array().cloned().unwrap_or_default().iter().filter_map(|v| v.as_str()) {
        cli_run(&ctx.cli, format!("storage.db.users.update({{ username: {} }}, {{ $set: {{ bot: 'zeswarm' }} }})", js(n))).await?;
        cli_run(&ctx.cli, format!("bots.removeUser({})", js(n))).await?;
    }
    paused(&ctx.cli, || async {
        cli_run(&ctx.cli, format!(
            "storage.db['rooms.objects'].removeWhere({{ room: {}, type: {{ $nin: ['source', 'mineral', 'controller', 'keeperLair', 'extractor', 'portal', 'wall'] }} }})",
            js(room)
        )).await?;
        cli_run(&ctx.cli, format!(
            "storage.db['rooms.objects'].update({{ room: {}, type: 'controller' }}, {{ $set: {{ level: 0, progress: 0, user: null, reservation: null, downgradeTime: null, safeMode: null, safeModeAvailable: 0, safeModeCooldown: null, sign: null, upgradeBlocked: null }} }})",
            js(room)
        )).await?;
        cli_run(&ctx.cli, format!(
            "storage.db['rooms.objects'].find({{ room: {}, type: 'source' }}).then((s) => Promise.all(s.map((x) => storage.db['rooms.objects'].update({{ _id: x._id }}, {{ $set: {{ energy: x.energyCapacity }} }}))))",
            js(room)
        )).await?;
        Ok(())
    })
    .await
}

fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Runs a benchmark for one contender on the benchmark server. `log` gets progress lines.
pub async fn run(spec: &BenchmarkSpec, contender: &Contender, secrets: Arc<dyn SecretStore>, mut log: impl FnMut(&str) + Send) -> Result<Score> {
    // What runs: a catalogue bot's fetched modules, or one of your bots (built first when it has a build command).
    let code = {
        let mut l = |m: &str| log(m);
        crate::mybots::code(&contender.bot()?, &mut l).await?
    };
    let label = if code.mine { format!("own code ({})", code.label) } else { code.label.clone() };
    let version = code.version.clone();
    let bench = ensure_running(secrets.as_ref(), &mut log).await?;
    let ctx = Ctx {
        api: Api::new(&bench.url),
        session: None,
        cli: Arc::new(ServerCli::for_profile(BENCH_PROFILE, &bench)?),
        me_id: String::new(),
        user_ids: Mutex::new(HashMap::new()),
    };
    let room = start_room(&ctx.api, spec).await?;
    log(&format!("start room {room}"));
    let old_duration = cli_run(&ctx.cli, "system.getTickDuration()".into()).await.ok().and_then(|s| s.chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse::<u64>().ok());
    if let Some(d) = spec.tick_duration {
        cli_run(&ctx.cli, format!("system.setTickDuration({d})")).await?;
    }
    let player = PlayerSpec {
        name: contender.player_name(),
        room: room.clone(),
        bot: "zeswarm".into(),
        code: Some("@profile".into()),
        rcl: None,
        towers: None,
        keep: false,
    };

    let mut runs = Vec::new();
    for n in 1..=spec.runs {
        log(&format!("run {n}/{}: resetting {room}", spec.runs));
        let result = one_run(&ctx, spec, &player, &code.modules, &room, &mut log).await;
        let _ = ctx.remove_player(&player).await;
        let r = result.unwrap_or_else(|e| RunResult { ticks_to: BTreeMap::new(), reached: false, ticks_run: 0, seconds: 0, error: Some(e.to_string()) });
        log(&format!(
            "run {n}: {} after {} ticks ({})",
            if r.reached { "reached" } else { "not reached" },
            r.ticks_run,
            r.ticks_to.iter().map(|(l, t)| format!("RCL {l} at {t}")).collect::<Vec<_>>().join(", ")
        ));
        runs.push(r);
    }
    if let (Some(_), Some(d)) = (spec.tick_duration, old_duration) {
        let _ = cli_run(&ctx.cli, format!("system.setTickDuration({d})")).await;
    }
    let score = Score {
        benchmark: spec.name.clone(),
        contender: contender.clone(),
        label,
        version,
        room,
        target_rcl: spec.target_rcl,
        median: median_ticks(&runs, spec.target_rcl),
        runs,
        date: now_unix(),
        tick_duration: spec.tick_duration,
    };
    save_score(&score)?;
    Ok(score)
}

async fn one_run(
    ctx: &Ctx<'_>,
    spec: &BenchmarkSpec,
    player: &PlayerSpec,
    modules: &serde_json::Map<String, Value>,
    room: &str,
    log: &mut (impl FnMut(&str) + Send),
) -> Result<RunResult> {
    reset_room(ctx, room).await?;
    let id = ctx.create_player(player, Path::new("."), Some(modules), log).await?;
    let clock = Instant::now();
    let game_time = || async { ctx.api.get_public("/api/game/time").await.map(|v| v["time"].as_u64().unwrap_or(0)) };
    let t0 = game_time().await?;
    let mut ticks_to = BTreeMap::new();
    let deadline = clock + Duration::from_secs(spec.max_ticks.saturating_mul(2).max(600) + 300);
    loop {
        let tick = game_time().await?.saturating_sub(t0);
        let objects = ctx.api.room_objects(room).await?;
        let level = objects["objects"]
            .as_array()
            .and_then(|a| a.iter().find(|o| o["type"] == "controller" && o["user"] == Value::String(id.clone())))
            .and_then(|c| c["level"].as_u64())
            .unwrap_or(0) as u8;
        for l in 2..=level.min(8) {
            ticks_to.entry(l).or_insert(tick);
        }
        let reached = level >= spec.target_rcl;
        if reached || tick >= spec.max_ticks || Instant::now() > deadline {
            return Ok(RunResult { ticks_to, reached, ticks_run: tick, seconds: clock.elapsed().as_secs(), error: None });
        }
        tokio::time::sleep(Duration::from_secs(spec.sample_every)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(reached: bool, t: u64) -> RunResult {
        RunResult { ticks_to: [(4u8, t)].into(), reached, ticks_run: t, seconds: 1, error: None }
    }

    #[test]
    fn shipped_specs_parse() {
        let all: Vec<_> = SHIPPED.iter().map(|t| BenchmarkSpec::parse(t, "s").unwrap()).collect();
        assert!(all.iter().any(|s| s.name == "rcl4" && s.target_rcl == 4 && s.room == "auto"));
    }

    #[test]
    fn bad_specs() {
        assert!(BenchmarkSpec::parse("name='x'\nroom='nowhere'\ntarget_rcl=4\nmax_ticks=1\nruns=1", "t").is_err());
        assert!(BenchmarkSpec::parse("name='x'\nroom='auto'\ntarget_rcl=9\nmax_ticks=1\nruns=1", "t").is_err());
        assert!(BenchmarkSpec::parse("name='x'\nroom='auto'\ntarget_rcl=4\nmax_ticks=1\nruns=0", "t").is_err());
    }

    #[test]
    fn medians() {
        assert_eq!(median_ticks(&[r(true, 300), r(true, 100), r(true, 200)], 4), Some(200));
        assert_eq!(median_ticks(&[r(true, 300), r(false, 0), r(true, 100)], 4), Some(300), "2 of 3 reached: median of those");
        assert_eq!(median_ticks(&[r(true, 300), r(false, 0)], 4), None, "half is not enough");
        assert_eq!(median_ticks(&[], 4), None);
    }

    #[test]
    fn contenders() {
        assert_eq!(Contender::parse("zeswarm").unwrap(), Contender::Bot("zeswarm".into()));
        assert_eq!(Contender::parse("@profile:local").unwrap(), Contender::Profile("local".into()));
        assert!(Contender::parse("Bad Bot").is_err());
        assert_eq!(Contender::Bot("tooangel".into()).player_name(), "Benchtooangel");
        assert_eq!(Contender::Profile("my-bot".into()).player_name(), "Benchownmybot");
        assert_eq!(Contender::parse("mine:screeps-ts").unwrap(), Contender::Mine("screeps-ts".into()));
        assert_eq!(Contender::parse("bot:zeswarm").unwrap(), Contender::Bot("zeswarm".into()));
    }
}
