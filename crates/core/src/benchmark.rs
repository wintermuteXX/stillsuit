//! Benchmarks: a bot (from the catalogue) or a profile's own code, alone in the same start room of a separate
//! benchmark server, measured in ticks to each RCL. Several runs; the median counts. Results go to a local
//! highscore list per benchmark.

use std::{
    collections::BTreeMap,
    path::PathBuf,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

use crate::{
    api::Api,
    paths,
    profile::{valid_name, valid_room_name, Auth, Kind, Profile, Profiles},
    pause::paused,
    scenario::{cli_json, cli_run, js, Ctx},
    secrets::SecretStore,
    server,
    servers,
    Error, Result,
};

/// The profile benchmarks use; it points at the server "bench" in Settings → Servers.
pub const BENCH_PROFILE: &str = "bench";
/// The benchmark server's preferred port (as before #48).
pub const BENCH_PORT: u16 = 21035;
pub const CONFIG_TEMPLATE: &str = include_str!("../../../templates/bench-config.yml");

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

/// Benchmark files of before (`<config>/benchmarks/*.toml`): benchmarks are scenarios now (`place = "bench"`), and
/// these are turned into such (see [`crate::scenario::adopt_legacy`]).
pub fn legacy_specs() -> Vec<BenchmarkSpec> {
    let Ok(dir) = std::fs::read_dir(paths::config_dir().join("benchmarks")) else { return vec![] };
    dir.filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .filter_map(|p| std::fs::read_to_string(&p).ok().and_then(|t| BenchmarkSpec::parse(&t, &p.display().to_string()).ok()))
        .collect()
}

impl BenchmarkSpec {
    /// The same benchmark as a scenario file.
    pub fn to_scenario(&self) -> String {
        let room = if self.room == "auto" { "@room1".to_string() } else { self.room.clone() };
        let rooms = if self.room == "auto" { "rooms = { count = 1 }\n" } else { "" };
        format!(
            "# Made from the benchmark file {name}.toml of before (benchmarks are scenarios now).\nname = {n}\nabout = {about}\nplace = \"bench\"\n{rooms}runs = {runs}\nticks = {ticks}\n{td}sample_every = {every}\ndeploy = false\n\n[[player]]\nname = \"Bot\"\nroom = {room}\ncode = \"@profile\"\n\n[[check]]\nname = \"RCL\"\nroom = {room}\nrcl = true\nexpect = \">= {rcl}\"\nstop = true\n",
            name = self.name,
            n = toml_str(&self.name),
            about = toml_str(&self.about),
            runs = self.runs,
            ticks = self.max_ticks,
            td = self.tick_duration.map(|d| format!("tick_duration = {d}\n")).unwrap_or_default(),
            every = self.sample_every,
            room = toml_str(&room),
            rcl = self.target_rcl,
        )
    }
}

/// A TOML string.
pub(crate) fn toml_str(s: &str) -> String {
    toml::Value::String(s.to_string()).to_string()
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

// ---- the benchmark server ----

pub fn server_dir() -> PathBuf {
    servers::dir_of(servers::BENCH)
}

/// The benchmark server: one of the local servers (Settings → Servers), named "bench", made with the benchmark
/// config (fast ticks) when missing, and the `bench` profile that points at it.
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

/// Starts the benchmark server (Steam key from the keychain) and waits until it answers. `mods`: the mods it must
/// have, besides the base ones; when it has others it gets these and is restarted (none: as it is).
pub async fn ensure_running(secrets: &dyn SecretStore, mods: Option<&[String]>, mut log: impl FnMut(&str)) -> Result<Profile> {
    let p = ensure_files()?;
    let api = Api::new(&p.url);
    let info = servers::get(servers::BENCH).ok_or_else(|| Error::Command("the benchmark server is missing".into()))?;
    if let Some(m) = mods {
        if info.set_mods(m)? {
            log(&format!("benchmark server: mods set to {}", info.mods().join(", ")));
            let i = info.clone();
            tokio::task::spawn_blocking(move || servers::stop(&i)).await.map_err(|e| Error::Command(e.to_string()))??;
        }
    }
    if api.version().await.is_ok() {
        return Ok(p);
    }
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

/// The password of the players the profile "bench" logs in as: the kept one, so the login stays good from run to run.
pub(crate) fn password(secrets: &dyn SecretStore) -> String {
    let kept = secrets.get(&crate::secrets::profile_key(BENCH_PROFILE, "password")).ok().flatten();
    kept.filter(|p| p.len() >= 8).unwrap_or_else(crate::scenario::random_password)
}

/// Makes the profile "bench" log in as `player`: the bot under test, whose run the app then shows as its own.
pub(crate) fn sign_in(player: &str, password: &str, secrets: &dyn SecretStore) -> Result<()> {
    secrets.set(&crate::secrets::profile_key(BENCH_PROFILE, "password"), password)?;
    let mut all = Profiles::load()?;
    let Some(p) = all.profiles.get(BENCH_PROFILE) else { return Ok(()) };
    if p.auth == Auth::Password && p.username.as_deref() == Some(player) {
        return Ok(());
    }
    let p = Profile { auth: Auth::Password, username: Some(player.into()), ..p.clone() };
    all.insert(BENCH_PROFILE, p)?;
    all.save()
}

/// Removes the players of earlier runs (named `Bench…`) with all they have.
pub(crate) async fn remove_players(ctx: &Ctx<'_>) -> Result<()> {
    let names = cli_json(&ctx.cli, "storage.db.users.find({ username: { $regex: '^Bench' } }).then((u) => u.map((x) => x.username))".into()).await?;
    for n in names.as_array().cloned().unwrap_or_default().iter().filter_map(|v| v.as_str()) {
        cli_run(&ctx.cli, format!("storage.db.users.update({{ username: {} }}, {{ $set: {{ bot: 'test' }} }})", js(n))).await?;
        cli_run(&ctx.cli, format!("bots.removeUser({})", js(n))).await?;
    }
    Ok(())
}

/// Clears the start room: players named `Bench…` removed, leftovers deleted, controller and sources reset.
pub(crate) async fn reset_room(ctx: &Ctx<'_>, room: &str) -> Result<()> {
    remove_players(ctx).await?;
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


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bench_logs_in_as_the_player() {
        let (cfg, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let _env = crate::paths::TEST_ENV.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("STILLSUIT_CONFIG_DIR", cfg.path());
        std::env::set_var("STILLSUIT_DATA_DIR", data.path());
        let s = crate::secrets::MemoryStore::default();
        assert_eq!(ensure_files().unwrap().auth, Auth::None);
        let pw = password(&s);
        sign_in("BenchBot", &pw, &s).unwrap();
        let p = ensure_files().unwrap();
        assert_eq!((p.auth, p.username.as_deref(), p.server.as_deref()), (Auth::Password, Some("BenchBot"), Some("bench")));
        assert_eq!(password(&s), pw, "the same for the next run");
        sign_in("BenchA", &pw, &s).unwrap();
        assert_eq!(ensure_files().unwrap().username.as_deref(), Some("BenchA"));
        std::env::remove_var("STILLSUIT_CONFIG_DIR");
        std::env::remove_var("STILLSUIT_DATA_DIR");
    }

    fn r(reached: bool, t: u64) -> RunResult {
        RunResult { ticks_to: [(4u8, t)].into(), reached, ticks_run: t, seconds: 1, error: None }
    }

    #[test]
    fn old_specs_become_scenarios() {
        let spec = BenchmarkSpec::parse("name='rcl5'\nabout='To RCL 5'\nroom='auto'\ntarget_rcl=5\nmax_ticks=60000\nruns=3\ntick_duration=50", "t").unwrap();
        let sc = crate::scenario::Scenario::parse(&spec.to_scenario(), std::path::Path::new("t")).unwrap();
        assert_eq!((sc.name.as_str(), sc.place, sc.runs, sc.ticks, sc.tick_duration), ("rcl5", crate::scenario::Place::Bench, 3, 60000, Some(50)));
        assert_eq!(sc.checks[0].expect, ">= 5");
        assert_eq!(sc.players[0].code.as_deref(), Some("@profile"));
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
        assert_eq!(Contender::parse("mine:screeps-ts").unwrap(), Contender::Mine("screeps-ts".into()));
        assert_eq!(Contender::parse("bot:zeswarm").unwrap(), Contender::Bot("zeswarm".into()));
    }
}
