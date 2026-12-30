//! Scenarios: repeatable tests. A TOML file sets up players (foreign bots or test code), deploys your code, runs
//! console or server-CLI steps at given ticks, samples checks, and ends after a number of ticks or when a `stop`
//! check holds. Every run is saved as a JSON report, so runs before and after a code change can be compared.
//!
//! Where: `place = "world"` (the default) is your local server's world, with your player. `place = "bench"` is the
//! benchmark server: fresh start rooms (`rooms = { count, distance }`, chosen once and kept, `@room1`… in the file),
//! players only, reset before each run; with `runs` several times. That is what benchmarks (a measured value: `score`,
//! `better`) and duels (`duel = true`: `@profile` against `@opponent`) are; one format, one runner (#55).
//!
//! ```toml
//! name = "tower-target"
//! about = "A target with two towers next door"
//! ticks = 300                # how long to watch
//! sample_every = 10          # seconds between checks
//! tick_duration = 200        # ms per tick during the run (restored afterwards)
//! deploy = true              # upload the bot picked for the run first
//! restore = false            # true: snapshot the world before, put it back after (STILLSUIT's servers)
//!
//! [[player]]
//! name = "Target"
//! room = "$free_room_near_me" # a room name, or what a run finds: $my_room, $free_room_near_me, $my_keeper_room
//! code = "towers.js"         # what plays it: a path relative to this file, "@profile" (the bot picked for the run) or
//!                            #   "@bot:<id>" (a fetched bot). Or `bot = "…"` instead: a bot AI installed on the server
//! spawn = [25, 25]           # optional: where its first spawn goes (else a good place, always the same)
//! rcl = 5                    # optional
//! towers = 2                 # optional: towers with energy next to the spawn
//! keep = false               # remove the player afterwards (default)
//!
//! [[ask]]                    # a value asked at Run and remembered; `$raid` stands for it in rooms, steps, expect
//! name = "raid"
//! question = "How is your bot told to raid?"
//! default = ""               # optional
//! optional = true            # may stay empty; a step with nothing left is skipped (default: false)
//!
//! [[step]]
//! at = 0                     # tick offset
//! console = 'Memory.target = "W1N3"'   # or: cli = '...' (server CLI JavaScript; $me is your player's id)
//!
//! [[check]]
//! name = "target towers"
//! room = "W1N3"
//! count = { type = "tower", user = "Target" }   # user: me, any, or a player name; sum = "store.energy" adds up
//!                                               #   that field of the objects instead of counting them
//! expect = "== 0"
//! stop = true                # end the run as soon as this holds
//! always = false             # true: must hold at every sample, not only at the end
//! # other kinds: rcl = true (needs room) | errors = true | event = "type" | console = 'regex' | memory = "a.b"
//! ```

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::mpsc;

use crate::{
    api::Api,
    deploy::{self, GitInfo},
    events::{Event, Source},
    monitor, paths,
    placeholders::{self, Ask},
    profile::{valid_name, valid_room_name, Kind, Profile},
    secrets::SecretStore,
    server::ServerCli,
    session::Session,
    socket, Error, Result,
};

fn default_sample() -> u64 {
    10
}
fn yes() -> bool {
    true
}
fn one() -> u8 {
    1
}

/// Where a scenario runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "lowercase")]
pub enum Place {
    /// The local server's world (a local profile), with your player.
    #[default]
    World,
    /// The benchmark server: fresh start rooms, players only.
    Bench,
}

/// Which way a scenario's value is better.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "lowercase")]
pub enum Better {
    #[default]
    Lower,
    Higher,
}

/// Start rooms on the benchmark server: free rooms with a controller and two sources, `distance` rooms apart.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct AutoRooms {
    #[serde(default = "one")]
    pub count: u8,
    /// Rooms between neighbouring start rooms (1: they share a side); none: any free rooms.
    #[serde(default)]
    pub distance: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub name: String,
    #[serde(default)]
    pub about: String,
    pub ticks: u64,
    #[serde(default = "default_sample")]
    pub sample_every: u64,
    #[serde(default)]
    pub tick_duration: Option<u64>,
    #[serde(default = "yes")]
    pub deploy: bool,
    /// Snapshot the server's world before the run and put it back afterwards (see [`crate::snapshots`]), so every
    /// run starts from the same world. A run can say otherwise.
    #[serde(default)]
    pub restore: bool,
    #[serde(default, rename = "player")]
    pub players: Vec<PlayerSpec>,
    #[serde(default, rename = "step")]
    pub steps: Vec<Step>,
    #[serde(default, rename = "check")]
    pub checks: Vec<CheckSpec>,
    /// Values asked at Run (see [`crate::placeholders`]).
    #[serde(default, rename = "ask")]
    pub asks: Vec<Ask>,
    #[serde(default)]
    pub place: Place,
    /// How often to run it (bench); the value of the scenario is then the median of the passed runs.
    #[serde(default = "one")]
    pub runs: u8,
    /// A run's value: "ticks" (until a stop check held; the default) or a check's name (its value at the end).
    #[serde(default)]
    pub score: Option<String>,
    #[serde(default)]
    pub better: Better,
    /// Bench: the start rooms, `@room1`, `@room2`… in players, checks and steps.
    #[serde(default)]
    pub rooms: Option<AutoRooms>,
    /// Bench: two bots, the players with code `@profile` (A) and `@opponent` (B). They swap rooms every run; out is
    /// who has no spawn left, and when the ticks run out the higher GCL wins.
    #[serde(default)]
    pub duel: bool,
    /// Bench: the server mods it plays with, besides the base ones. The benchmark server gets exactly these before
    /// the run (and restarts when that changes them); none: it stays as it is.
    #[serde(default)]
    pub mods: Option<Vec<String>>,
    /// Bench: by the rules of the community's speedruns (see [`crate::speedrun`]): the whole world reset, ticks counted
    /// exactly from the respawn, and the tick of every room level kept.
    #[serde(default)]
    pub speedrun: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct PlayerSpec {
    pub name: String,
    pub room: String,
    /// A bot AI installed on the server that plays it; not needed (and not used) with `code`.
    #[serde(default)]
    pub bot: Option<String>,
    /// What plays it instead: a file next to the scenario, "@profile", "@opponent" or "@bot:<id>".
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub rcl: Option<u8>,
    #[serde(default)]
    pub towers: Option<u8>,
    /// Where its first spawn goes, `[x, y]`; none: with `code` a good place, always the same; with `bot` anywhere.
    #[serde(default)]
    pub spawn: Option<(u8, u8)>,
    #[serde(default)]
    pub keep: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub at: u64,
    #[serde(default)]
    pub console: Option<String>,
    #[serde(default)]
    pub cli: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct CountSpec {
    #[serde(default, rename = "type")]
    pub ty: Option<String>,
    #[serde(default)]
    pub user: Option<String>,
    /// Instead of counting the objects, add up this field of them (a dotted path, e.g. "store.energy").
    #[serde(default)]
    pub sum: Option<String>,
}

/// The number at a dotted path in an object (`store.energy`); 0 when it is missing.
fn number_at(o: &Value, path: &str) -> f64 {
    path.split('.').try_fold(o, |v, k| v.get(k)).and_then(Value::as_f64).unwrap_or(0.0)
}

/// A cli step's command with `$me` replaced by your player's id (as a JavaScript string).
pub fn cli_command(command: &str, me_id: &str) -> String {
    command.replace("$me", &js(me_id))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct CheckSpec {
    pub name: String,
    pub expect: String,
    #[serde(default)]
    pub stop: bool,
    /// Must hold at every sample, not only at the end (e.g. "no creep of yours ever died there").
    #[serde(default)]
    pub always: bool,
    #[serde(default)]
    pub room: Option<String>,
    #[serde(default)]
    pub count: Option<CountSpec>,
    #[serde(default)]
    pub rcl: bool,
    #[serde(default)]
    pub errors: bool,
    #[serde(default)]
    pub event: Option<String>,
    #[serde(default)]
    pub console: Option<String>,
    #[serde(default)]
    pub memory: Option<String>,
}

// ---- expectations ----

#[derive(Debug, Clone, PartialEq)]
pub enum Expect {
    Num(&'static str, f64),
    Text(bool, String),
}

pub fn parse_expect(s: &str) -> Result<Expect> {
    let s = s.trim();
    for op in ["==", "!=", ">=", "<=", ">", "<"] {
        if let Some(rest) = s.strip_prefix(op) {
            let rest = rest.trim();
            return Ok(match rest.parse::<f64>() {
                Ok(n) => Expect::Num(op, n),
                Err(_) if op == "==" || op == "!=" => Expect::Text(op == "==", rest.trim_matches('"').to_string()),
                Err(_) => return Err(Error::Profile(format!("expect {s:?}: {op} needs a number"))),
            });
        }
    }
    Err(Error::Profile(format!("expect {s:?}: start with ==, !=, >=, <=, > or <")))
}

/// What a value starts with that could not be read, followed by why.
const UNREAD: &str = "could not be read: ";

fn unread(value: &Value) -> bool {
    value.as_str().is_some_and(|s| s.starts_with(UNREAD))
}

/// Whether a value is as expected. One that could not be read never is, not even for `!=`: nothing is known of it.
pub fn holds(expect: &Expect, value: &Value) -> bool {
    if unread(value) {
        return false;
    }
    match expect {
        Expect::Num(op, n) => {
            let Some(v) = value.as_f64().or_else(|| value.as_str().and_then(|s| s.parse().ok())) else {
                return *op == "!=";
            };
            match *op {
                "==" => v == *n,
                "!=" => v != *n,
                ">=" => v >= *n,
                "<=" => v <= *n,
                ">" => v > *n,
                "<" => v < *n,
                _ => false,
            }
        }
        Expect::Text(eq, t) => {
            let v = match value {
                Value::String(s) => s.clone(),
                Value::Null => String::new(),
                other => other.to_string(),
            };
            (v == *t) == *eq
        }
    }
}

// ---- loading ----

impl Scenario {
    pub fn parse(text: &str, origin: &Path) -> Result<Self> {
        let sc: Scenario = toml::from_str(text).map_err(|e| Error::Config { path: origin.into(), message: e.to_string() })?;
        sc.validate().map_err(|e| Error::Config { path: origin.into(), message: e.to_string() })?;
        Ok(sc)
    }

    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
        Self::parse(&text, path)
    }

    /// A room in the file: a room name; on the bench also `@room1`… up to the number of start rooms, in the world
    /// also what a run fills in (`$my_room`, a value asked for).
    fn valid_room(&self, room: &str) -> bool {
        match room.strip_prefix("@room").and_then(|n| n.parse::<u8>().ok()) {
            Some(n) => self.place == Place::Bench && n >= 1 && n <= self.rooms.as_ref().map_or(0, |r| r.count),
            None => valid_room_name(room) || self.place == Place::World && placeholders::known(room, &self.asks),
        }
    }

    pub(crate) fn validate(&self) -> Result<()> {
        let bad = |m: String| Err(Error::Profile(m));
        if !valid_name(&self.name) {
            return bad(format!("name {:?}: letters, digits, - and _", self.name));
        }
        if self.ticks == 0 || self.sample_every == 0 {
            return bad("ticks and sample_every must be above 0".into());
        }
        if self.runs == 0 || self.runs > 10 {
            return bad("runs: 1 to 10".into());
        }
        if let Some(r) = &self.rooms {
            if self.place != Place::Bench || !(1..=4).contains(&r.count) || r.distance.is_some_and(|d| !(1..=5).contains(&d)) {
                return bad("rooms: only with place = \"bench\"; count 1–4, distance 1–5".into());
            }
        }
        if let Some(sc) = &self.score {
            if sc != "ticks" && !self.checks.iter().any(|c| &c.name == sc) {
                return bad(format!("score {sc:?}: \"ticks\" or the name of a check"));
            }
        }
        if !self.asks.is_empty() && self.place == Place::Bench {
            return bad("place = \"bench\": nothing is asked there, every run plays by the same rules".into());
        }
        placeholders::validate(&self.asks).map_err(Error::Profile)?;
        for p in &self.players {
            if !valid_name(&p.name) || !self.valid_room(&p.room) || p.bot.as_deref().is_some_and(|b| !valid_name(b)) {
                return bad(format!("player {:?}: check name, room and bot", p.name));
            }
            if p.bot.is_none() && p.code.is_none() {
                return bad(format!("player {:?}: say what plays it: code (\"@profile\", \"@bot:<id>\", a file) or bot (one installed on the server)", p.name));
            }
            if p.spawn.is_some_and(|(x, y)| !(1..=48).contains(&x) || !(1..=48).contains(&y)) {
                return bad(format!("player {:?}: spawn = [x, y], each 1 to 48", p.name));
            }
            if p.code.as_deref() == Some("@opponent") && !self.duel {
                return bad(format!("player {:?}: code = \"@opponent\" is for duels (duel = true)", p.name));
            }
        }
        if self.place == Place::Bench {
            // The benchmark server has no player of yours: no upload, nothing that needs your login or yourself.
            if self.deploy || self.restore {
                return bad("place = \"bench\": deploy and restore are for the world (set deploy = false)".into());
            }
            if self.steps.iter().any(|s| s.console.is_some()) {
                return bad("place = \"bench\": console steps need your player; use cli steps".into());
            }
            for c in &self.checks {
                if c.errors || c.event.is_some() || c.console.is_some() || c.memory.is_some() || c.count.as_ref().is_some_and(|n| n.user.as_deref() == Some("me")) {
                    return bad(format!("check {:?}: on the bench there is no player of yours (count, rcl, and players by name)", c.name));
                }
            }
            if self.players.is_empty() {
                return bad("place = \"bench\": give at least one player".into());
            }
        }
        if let Some(m) = &self.mods {
            if self.place != Place::Bench {
                return bad("mods: only with place = \"bench\"; in the world the mods are those of the profile's server".into());
            }
            crate::mods::with_base(m)?;
        }
        if self.speedrun {
            let one = match self.players.as_slice() {
                [p] if self.place == Place::Bench && !self.duel && valid_room_name(&p.room) && p.code.as_deref() == Some("@profile") => Some(p),
                _ => None,
            };
            let Some(p) = one.filter(|p| p.rcl.is_none() && p.towers.is_none()) else {
                return bad("speedrun = true: place = \"bench\" and one player with code = \"@profile\" in a named room, without rcl or towers".into());
            };
            if !self.checks.iter().any(|c| c.rcl && c.stop && c.room.as_deref() == Some(p.room.as_str())) {
                return bad("speedrun = true: needs a check with rcl = true and stop = true in the player's room".into());
            }
        }
        if self.duel {
            let n = |code: &str| self.players.iter().filter(|p| p.code.as_deref() == Some(code)).count();
            if self.place != Place::Bench || n("@profile") != 1 || n("@opponent") != 1 {
                return bad("duel = true: place = \"bench\" and one player each with code \"@profile\" and \"@opponent\"".into());
            }
        }
        for s in &self.steps {
            if s.console.is_some() == s.cli.is_some() {
                return bad(format!("step at {}: give exactly one of console or cli", s.at));
            }
        }
        for c in &self.checks {
            // A value asked for may be a number.
            parse_expect(&self.asks.iter().fold(c.expect.clone(), |t, a| t.replace(&format!("${}", a.name), "0")))?;
            let kinds = [c.count.is_some(), c.rcl, c.errors, c.event.is_some(), c.console.is_some(), c.memory.is_some()];
            if kinds.iter().filter(|k| **k).count() != 1 {
                return bad(format!("check {:?}: give exactly one of count, rcl, errors, event, console, memory", c.name));
            }
            if (c.count.is_some() || c.rcl) && !c.room.as_deref().is_some_and(|r| self.valid_room(r)) {
                return bad(format!("check {:?}: needs a room", c.name));
            }
            if let Some(re) = &c.console {
                Regex::new(re).map_err(|e| Error::Profile(format!("check {:?}: {e}", c.name)))?;
            }
        }
        Ok(())
    }
}

impl Scenario {
    /// The scenario with its start rooms filled in (`@room1` → `rooms[0]`, …) and, on the bench, its players named
    /// `Bench…`: the bench's reset removes those, should a run leave one behind. Checks follow the new names.
    pub(crate) fn placed(&self, rooms: &[String]) -> Scenario {
        let fill = |t: &str| rooms.iter().enumerate().rev().fold(t.to_string(), |t, (i, r)| t.replace(&format!("@room{}", i + 1), r));
        let bench = self.place == Place::Bench;
        let renamed = |n: &str| if bench && !n.starts_with("Bench") { format!("Bench{n}") } else { n.to_string() };
        let mut sc = self.clone();
        for p in &mut sc.players {
            p.room = fill(&p.room);
            p.name = renamed(&p.name);
        }
        for c in &mut sc.checks {
            c.room = c.room.as_deref().map(fill);
            if let Some(n) = &mut c.count {
                if let Some(u) = &n.user {
                    if self.players.iter().any(|p| &p.name == u) {
                        n.user = Some(renamed(u));
                    }
                }
            }
        }
        for st in &mut sc.steps {
            st.console = st.console.as_deref().map(fill);
            st.cli = st.cli.as_deref().map(fill);
        }
        sc
    }

    /// The bots a run needs: the bot under test (`@profile`, or an upload), and a duel's opponent.
    pub fn needs_opponent(&self) -> bool {
        self.duel
    }
}

/// Example scenarios shipped with STILLSUIT, as (file name, content).
pub const EXAMPLES: &[(&str, &str)] = &[
    ("smoke.toml", include_str!("../../../scenarios/smoke.toml")),
    ("tower-target.toml", include_str!("../../../scenarios/tower-target.toml")),
    ("towers.js", include_str!("../../../scenarios/towers.js")),
    ("fresh-start.toml", include_str!("../../../scenarios/fresh-start.toml")),
    ("raid-drain.toml", include_str!("../../../scenarios/raid-drain.toml")),
    ("keeper-gap.toml", include_str!("../../../scenarios/keeper-gap.toml")),
    ("speedrun.toml", include_str!("../../../scenarios/speedrun.toml")),
    ("duel-near.toml", include_str!("../../../scenarios/duel-near.toml")),
];

/// Copies the examples into `<config>/scenarios`, keeping files that exist. Returns the files written.
pub fn init_examples() -> Result<Vec<PathBuf>> {
    let dir = paths::config_dir().join("scenarios");
    std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    let mut written = Vec::new();
    for (name, text) in EXAMPLES {
        let p = dir.join(name);
        if !p.exists() {
            std::fs::write(&p, text).map_err(|e| Error::io(&p, e))?;
            written.push(p);
        }
    }
    Ok(written)
}

/// Where the shipped examples are written to be run and read (they live in the program; this is a copy that is
/// refreshed on every listing, never edited).
pub fn shipped_dir() -> PathBuf {
    paths::data_dir().join("scenarios-shipped")
}

/// Writes the shipped examples to [`shipped_dir`] (only files that differ).
pub fn write_shipped() -> Result<PathBuf> {
    let dir = shipped_dir();
    std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    for (name, text) in EXAMPLES {
        let p = dir.join(name);
        if std::fs::read_to_string(&p).ok().as_deref() != Some(*text) {
            std::fs::write(&p, text).map_err(|e| Error::io(&p, e))?;
        }
    }
    Ok(dir)
}

/// A scenario file in the list.
#[derive(Debug)]
pub struct Listed {
    pub path: PathBuf,
    pub scenario: Result<Scenario>,
    /// One of the examples shipped with STILLSUIT (read only).
    pub shipped: bool,
}

fn toml_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return vec![] };
    let mut files: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|e| e == "toml")).collect();
    files.sort();
    files
}

/// Benchmark and duel files of before (`<config>/benchmarks`, `<config>/duels`) become scenarios in [`own_dir`],
/// each once, also when it is deleted later (`<data>/adopted-tests.json` lists those done). The old files are left as
/// they are. Returns the files written.
pub fn adopt_legacy() -> Vec<PathBuf> {
    let specs: Vec<(String, String)> = crate::benchmark::legacy_specs()
        .into_iter()
        .map(|b| (b.name.clone(), b.to_scenario()))
        .chain(crate::duel::legacy_specs().into_iter().map(|d| (d.name.clone(), d.to_scenario())))
        .collect();
    if specs.is_empty() {
        return vec![];
    }
    let list = paths::data_dir().join("adopted-tests.json");
    let mut done: std::collections::BTreeSet<String> = crate::store::read_json(&list);
    let before = done.len();
    let mut written = Vec::new();
    for (name, text) in specs {
        let p = own_dir().join(format!("{name}.toml"));
        if done.contains(&name) {
            continue;
        }
        if !p.exists() {
            if crate::store::write(&p, &text).is_err() {
                continue;
            }
            written.push(p);
        }
        done.insert(name);
    }
    if done.len() != before {
        if let Err(e) = crate::store::write_json(&list, &done) {
            crate::diag::log("error", &format!("the old tests taken over: {e}"));
        }
    }
    written
}

/// The scenarios: yours (`scenarios/` in the config folder), those in the given extra folders, then the shipped
/// examples, except those one of yours replaces (same name or file name).
pub fn list(extra: &[PathBuf]) -> Vec<Listed> {
    adopt_legacy();
    let mut out: Vec<Listed> = std::iter::once(own_dir())
        .chain(extra.iter().cloned())
        .flat_map(|d| toml_files(&d))
        .map(|p| Listed { scenario: Scenario::load(&p), path: p, shipped: false })
        .collect();
    let taken: std::collections::HashSet<String> = out
        .iter()
        .flat_map(|l| [l.scenario.as_ref().ok().map(|s| s.name.clone()), l.path.file_stem().map(|f| f.to_string_lossy().into_owned())])
        .flatten()
        .collect();
    if let Ok(dir) = write_shipped() {
        // Only what ships now: the folder still has the files of earlier versions.
        for p in toml_files(&dir).into_iter().filter(|p| EXAMPLES.iter().any(|(f, _)| p.file_name().is_some_and(|n| n == *f))) {
            let sc = Scenario::load(&p);
            let stem = p.file_stem().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            if taken.contains(&stem) || sc.as_ref().is_ok_and(|s| taken.contains(&s.name)) {
                continue;
            }
            out.push(Listed { path: p, scenario: sc, shipped: true });
        }
    }
    out
}

// ---- making and editing (Scenarios tab) ----

/// The format in short, shown beside the editor (docs/SCENARIOS.md has it all).
pub const REFERENCE: &str = r#"name = "tower-target"       # letters, digits, - and _
about = "One line on what it tests"
ticks = 300                  # how long to watch
sample_every = 10            # seconds between checks
tick_duration = 200          # ms per tick during the run
deploy = true                # upload the bot picked for the run first
restore = false              # true: put the world back after the run
# On the benchmark server instead (a benchmark or duel; no deploy/restore there):
# place = "bench"            # rooms are "@room1", "@room2", … picked once, reset each run
# rooms = { count = 2, distance = 2 }
# runs = 3                   # the value: median of the passed runs
# score = "RCL"              # a check's value instead of the ticks
# better = "lower"           # or "higher"
# duel = true                # code "@profile" (A) against code "@opponent" (B)
# mods = ["@admon-dev/screepsmod-speedrun"]  # the server mods it plays with
# speedrun = true            # exact ticks from the respawn, a time for every room level

[[player]]                 # another player, any number
name = "Target"
room = "W1N3"
code = "towers.js"           # what plays it: a file next to this one, "@profile"
                             #   (the bot picked for the run) or "@bot:<id>" (a fetched bot)
# bot = "simplebot"          # or, instead of code, a bot AI installed on the server
rcl = 5                      # optional
towers = 2                   # optional: towers with energy
spawn = [25, 25]             # optional: where its first spawn goes
#   Rooms can also be what they are for you, found when it runs: "$my_room" (your best one),
#   "$free_room_near_me", "$my_keeper_room" (a source keeper room your creeps work)
keep = false                 # keep the player afterwards

[[ask]]                      # a value asked at Run and remembered; $raid stands for it in
name = "raid"                #   rooms, steps and expect
question = "How is your bot told to raid?"
default = ""
optional = true              # may stay empty; a step with nothing left is skipped

[[step]]                     # at a tick: one of console or cli
at = 0
console = 'Memory.target = "$free_room_near_me"'
# cli = 'storage.db...'      # server CLI JavaScript; $me is your player's id

[[check]]                    # sampled; all must hold at the end
name = "target towers"
room = "W1N3"
count = { type = "tower", user = "Target" }  # user: me, any, a name
# count = { type = "tower", user = "Target", sum = "store.energy" }  # add up a field instead
expect = "== 0"              # == != < <= > >= with a number or text
stop = true                  # end the run once this holds
# always = true              # must hold at every sample, not only at the end
# instead of count, one of:
#   rcl = true (needs room)   errors = true
#   event = "attack"          console = 'regex'
#   memory = "a.b.c"
"#;

/// Your own scenarios: `<config>/scenarios`. Only files here are changed by the app.
pub fn own_dir() -> PathBuf {
    paths::config_dir().join("scenarios")
}

/// A file name in [`own_dir`]: letters, digits, - and _, ending in .toml or .js.
pub fn valid_file(file: &str) -> bool {
    file.rsplit_once('.').is_some_and(|(stem, ext)| valid_name(stem) && (ext == "toml" || ext == "js"))
}

/// A new scenario's starting point when there is no example to start from.
pub const EMPTY: &str = r#"# What this scenario tests, and how.
name = "NAME"
about = "Deploy, run 100 ticks, no code errors"
ticks = 100              # how long to watch
sample_every = 5         # seconds between checks
deploy = true            # upload the bot picked for the run first

# Players with a bot next to you (optional):
# [[player]]
# name = "Target"
# room = "$free_room_near_me"
# code = "@bot:tooangel"
# rcl = 3

# Console or server CLI commands at a tick (optional):
# [[step]]
# at = 10
# console = 'Memory.test = true'

[[check]]
name = "code errors"
errors = true
expect = "== 0"
"#;

/// The text of a template: "empty", or a shipped example by name ("smoke", "tower-target", …).
pub fn template(name: &str) -> Option<&'static str> {
    if name == "empty" {
        return Some(EMPTY);
    }
    EXAMPLES.iter().find(|(f, _)| f.strip_suffix(".toml") == Some(name)).map(|(_, t)| *t)
}

/// The template names, "empty" first.
pub fn templates() -> Vec<String> {
    std::iter::once("empty".to_string()).chain(EXAMPLES.iter().filter_map(|(f, _)| f.strip_suffix(".toml").map(String::from))).collect()
}

/// The text with its top-level `name = …` set to `name` (added at the top when there is none).
pub fn with_name(text: &str, name: &str) -> String {
    let mut done = false;
    let mut in_table = false;
    let mut out: Vec<String> = text
        .lines()
        .map(|l| {
            let t = l.trim_start();
            if t.starts_with('[') {
                in_table = true;
            }
            if !done && !in_table && t.starts_with("name") && t[4..].trim_start().starts_with('=') {
                done = true;
                format!("name = {}", serde_json::to_string(name).expect("a string"))
            } else {
                l.to_string()
            }
        })
        .collect();
    if !done {
        out.insert(0, format!("name = {}", serde_json::to_string(name).expect("a string")));
    }
    out.join("\n") + "\n"
}

/// Test code files a scenario names (`code = "x.js"`, not "@profile").
pub fn code_files(text: &str) -> Vec<String> {
    let Ok(sc) = toml::from_str::<Scenario>(text) else { return vec![] };
    sc.players.into_iter().filter_map(|p| p.code).filter(|c| c != "@profile").collect()
}

/// Makes a new scenario `<name>.toml` in [`own_dir`] from `text` (its name set to `name`). Test code it names is
/// copied along when missing: from `source_dir` (a copy of a scenario elsewhere) or from the shipped examples.
pub fn create(name: &str, text: &str, source_dir: Option<&Path>) -> Result<PathBuf> {
    if !valid_name(name) {
        return Err(Error::Profile(format!("name {name:?}: letters, digits, - and _")));
    }
    let dir = own_dir();
    std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    let path = dir.join(format!("{name}.toml"));
    if path.exists() {
        return Err(Error::Profile(format!("a scenario file {name}.toml exists already")));
    }
    let text = with_name(text, name);
    for code in code_files(&text) {
        let target = dir.join(&code);
        if target.exists() || !valid_file(&code) {
            continue;
        }
        let from_source = source_dir.and_then(|d| std::fs::read_to_string(d.join(&code)).ok());
        let shipped = EXAMPLES.iter().find(|(f, _)| *f == code).map(|(_, t)| t.to_string());
        if let Some(t) = from_source.or(shipped) {
            std::fs::write(&target, t).map_err(|e| Error::io(&target, e))?;
        }
    }
    std::fs::write(&path, text).map_err(|e| Error::io(&path, e))?;
    Ok(path)
}

/// Checks a scenario's text as the runner would; `Err` holds the message (with line and column for TOML errors).
pub fn check_text(text: &str) -> std::result::Result<(), String> {
    let sc: Scenario = toml::from_str(text).map_err(|e| e.to_string())?;
    sc.validate().map_err(|e| match e {
        Error::Profile(m) => m,
        other => other.to_string(),
    })
}

fn own_file(file: &str) -> Result<PathBuf> {
    if !valid_file(file) {
        return Err(Error::Profile(format!("{file:?}: a file name like tower-target.toml or towers.js")));
    }
    Ok(own_dir().join(file))
}

/// Saves one of your scenario files (TOML or test code).
pub fn save_file(file: &str, text: &str) -> Result<PathBuf> {
    let path = own_file(file)?;
    std::fs::create_dir_all(own_dir()).map_err(|e| Error::io(own_dir(), e))?;
    std::fs::write(&path, text).map_err(|e| Error::io(&path, e))?;
    Ok(path)
}

/// Deletes one of your scenario files (its reports stay).
pub fn delete_file(file: &str) -> Result<()> {
    let path = own_file(file)?;
    std::fs::remove_file(&path).map_err(|e| Error::io(&path, e))
}

// ---- reports ----

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CheckResult {
    pub name: String,
    pub expect: String,
    pub value: Value,
    pub ok: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Sample {
    pub tick: u64,
    pub values: Vec<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct EventLine {
    pub tick: u64,
    pub kind: String,
    pub text: String,
}

/// The bot that played a run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Played {
    /// `mine:<name>` or `bot:<id>` (as picked for the run).
    pub key: String,
    /// The bot's name, or the catalogue entry's name.
    pub label: String,
    /// Git commit of your bot (`+` when changed), or the catalogue bot's version.
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Report {
    pub scenario: String,
    pub file: String,
    pub profile: String,
    /// Unix seconds.
    pub started: u64,
    pub git: Option<GitInfo>,
    /// The bot that played (`name version`), as text; reports before `played` have only this.
    #[serde(default)]
    pub bot: Option<String>,
    /// The bot that played; none when no bot plays in the scenario (or in reports before it was kept).
    #[serde(default)]
    pub played: Option<Played>,
    pub ticks_run: u64,
    pub seconds: u64,
    pub ended_by: String,
    pub ok: bool,
    pub checks: Vec<CheckResult>,
    pub samples: Vec<Sample>,
    pub events: Vec<EventLine>,
    pub error: Option<String>,
    /// The snapshot the world was put back to after the run (none: the run's changes stay).
    #[serde(default)]
    pub restored: Option<String>,
    /// What the run filled in: the rooms found (`my_room`, …) and the values asked for.
    #[serde(default)]
    pub filled: BTreeMap<String, String>,
    #[serde(default)]
    pub place: Place,
    /// A duel's second bot (B; `played` is A).
    #[serde(default)]
    pub opponent: Option<Played>,
    /// Every run (one in the world; `runs` on the bench). The fields above describe the last one.
    #[serde(default)]
    pub runs: Vec<RunOutcome>,
    /// The scenario's value: the run's (see `score`), or the median of the passed runs; none when it failed.
    #[serde(default)]
    pub value: Option<f64>,
    #[serde(default)]
    pub better: Better,
    /// A duel's score: runs won by A and by B, and drawn.
    #[serde(default)]
    pub duel: Option<DuelScore>,
    /// The mods of the server it ran on (none known: a server of your own, or a report from before they were kept).
    #[serde(default)]
    pub mods: Vec<String>,
}

/// One run of a scenario.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunOutcome {
    /// The start rooms (bench), in order; in a duel A's room first.
    pub rooms: Vec<String>,
    pub ok: bool,
    pub ticks: u64,
    pub ended_by: String,
    pub value: Option<f64>,
    /// Duels: "a", "b", or none (a draw, or an error).
    pub winner: Option<String>,
    pub seconds: u64,
    pub error: Option<String>,
    /// Speedruns: the tick every room level was reached.
    #[serde(default)]
    pub splits: Vec<crate::speedrun::Split>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DuelScore {
    pub a: u32,
    pub b: u32,
    pub draws: u32,
}

/// A run's value: ticks until a stop check held (`score` unset or "ticks"), or a check's value at the end.
pub fn run_value(sc: &Scenario, ended_by: &str, ticks: u64, checks: &[CheckResult]) -> Option<f64> {
    match sc.score.as_deref() {
        None | Some("ticks") => ended_by.starts_with("stop: ").then_some(ticks as f64),
        Some(name) => checks.iter().find(|c| c.name == name).and_then(|c| c.value.as_f64()),
    }
}

/// The median of the values of the passed runs, when more than half passed (as benchmarks had it).
pub fn median_value(runs: &[RunOutcome]) -> Option<f64> {
    let mut v: Vec<f64> = runs.iter().filter(|r| r.ok).filter_map(|r| r.value).collect();
    if v.is_empty() || v.len() * 2 <= runs.len() {
        return None;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    Some(if v.len() % 2 == 1 { v[v.len() / 2] } else { (v[v.len() / 2 - 1] + v[v.len() / 2]) / 2.0 })
}

pub fn reports_dir(scenario: &str) -> PathBuf {
    paths::data_dir().join("scenarios").join(scenario)
}

pub fn save_report(r: &Report) -> Result<PathBuf> {
    let dir = reports_dir(&r.scenario);
    std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    let path = dir.join(format!("{}.json", r.started));
    std::fs::write(&path, serde_json::to_string_pretty(r).expect("serialisable")).map_err(|e| Error::io(&path, e))?;
    Ok(path)
}

/// Saved reports of a scenario, oldest first.
pub fn load_reports(scenario: &str) -> Vec<Report> {
    let Ok(entries) = std::fs::read_dir(reports_dir(scenario)) else { return vec![] };
    let mut out: Vec<Report> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .filter_map(|t| serde_json::from_str(&t).ok())
        .collect();
    out.sort_by_key(|r| r.started);
    out
}

/// The runs of a scenario that a bot played (`mine:<name>` / `bot:<id>`), oldest first.
pub fn reports_of(scenario: &str, bot: &str) -> Vec<Report> {
    load_reports(scenario).into_iter().filter(|r| r.played.as_ref().is_some_and(|p| p.key == bot)).collect()
}

// ---- running ----

const MAX_EVENTS: usize = 300;

pub(crate) struct Ctx<'a> {
    pub(crate) api: Api,
    /// The signed-in user of the profile; benchmarks run without one.
    pub(crate) session: Option<&'a Session>,
    pub(crate) cli: Arc<ServerCli>,
    pub(crate) me_id: String,
    /// The profile whose server the run plays on.
    pub(crate) profile: String,
    pub(crate) user_ids: Mutex<HashMap<String, Option<String>>>,
    /// The caller holds the simulation paused while players are made (speedruns: no tick before the bot's own code).
    pub(crate) held: bool,
    /// Bench: where the login of the profile "bench" is kept. The player of the bot under test gets it, so the app can
    /// show the run as that player (room view, Empire, World map, console).
    pub(crate) follow: Option<Arc<dyn SecretStore>>,
}

pub(crate) async fn cli_run(cli: &Arc<ServerCli>, js: String) -> Result<String> {
    let cli = cli.clone();
    tokio::task::spawn_blocking(move || cli.run(&js)).await.map_err(|e| Error::Command(e.to_string()))?
}

pub(crate) async fn cli_json(cli: &Arc<ServerCli>, expr: String) -> Result<Value> {
    let cli = cli.clone();
    tokio::task::spawn_blocking(move || cli.json(&expr)).await.map_err(|e| Error::Command(e.to_string()))?
}

/// Runs `body` with the simulation paused, so the processors do not write objects back over the changes.
pub(crate) async fn paused<F, Fut, T>(cli: &Arc<ServerCli>, body: F) -> Result<T>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<T>>,
{
    cli_run(cli, "system.pauseSimulation()".into()).await?;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let r = body().await;
    cli_run(cli, "system.resumeSimulation()".into()).await?;
    r
}

pub(crate) fn js(v: impl Serialize) -> String {
    serde_json::to_string(&v).expect("serialisable")
}

/// A random password (30 hex digits) for players STILLSUIT logs in on its own.
pub fn random_password() -> String {
    let mut b = [0u8; 15];
    getrandom::fill(&mut b).expect("random");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

impl Ctx<'_> {
    /// [`paused`], unless the caller holds the simulation already (resuming would end that).
    async fn paused<F, Fut, T>(&self, body: F) -> Result<T>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Result<T>>,
    {
        if self.held { body().await } else { paused(&self.cli, body).await }
    }

    async fn user_id(&self, name: &str) -> Result<Option<String>> {
        match name {
            "me" => return Ok(Some(self.me_id.clone())),
            "any" => return Ok(None),
            _ => {}
        }
        if let Some(id) = self.user_ids.lock().unwrap().get(name) {
            return Ok(id.clone());
        }
        let v = self.api.get_public(&format!("/api/user/find?username={name}")).await;
        let id = v.ok().and_then(|v| v["user"]["_id"].as_str().map(String::from));
        self.user_ids.lock().unwrap().insert(name.into(), id.clone());
        Ok(id)
    }

    async fn objects(&self, room: &str) -> Result<Vec<Value>> {
        Ok(self.api.room_objects(room).await?["objects"].as_array().cloned().unwrap_or_default())
    }

    async fn value(&self, c: &CheckSpec, events: &[(u64, Event)]) -> Result<Value> {
        if let Some(count) = &c.count {
            let room = c.room.as_deref().expect("validated");
            let user = match count.user.as_deref() {
                Some(u) => Some(self.user_id(u).await?.unwrap_or_else(|| format!("<unknown {u}>"))),
                None => None,
            };
            let objects = self.objects(room).await?;
            let matching = objects
                .iter()
                .filter(|o| count.ty.as_deref().is_none_or(|t| o["type"] == t))
                .filter(|o| user.as_deref().is_none_or(|u| o["user"] == u));
            return Ok(match &count.sum {
                Some(path) => json!(matching.map(|o| number_at(o, path)).sum::<f64>()),
                None => json!(matching.count()),
            });
        }
        if c.rcl {
            let room = c.room.as_deref().expect("validated");
            let level = self.objects(room).await?.iter().find(|o| o["type"] == "controller").and_then(|o| o["level"].as_u64());
            return Ok(json!(level.unwrap_or(0)));
        }
        if c.errors {
            return Ok(json!(events.iter().filter(|(_, e)| e.kind == "error" && e.source == Source::Console).count()));
        }
        if let Some(t) = &c.event {
            return Ok(json!(events.iter().filter(|(_, e)| e.source == Source::Bot && &e.kind == t).count()));
        }
        if let Some(re) = &c.console {
            let re = Regex::new(re).expect("validated");
            return Ok(json!(events.iter().filter(|(_, e)| e.source == Source::Console && e.kind == "log" && re.is_match(&e.text)).count()));
        }
        if let Some(path) = &c.memory {
            let session = self.session.ok_or_else(|| Error::Profile("memory checks need a login".into()))?;
            let v = session.get(&format!("/api/user/memory?path={path}")).await?;
            let data = &v["data"];
            return Ok(match data.as_str().and_then(|s| s.starts_with("gz:").then(|| socket::unpack(s))).flatten() {
                Some(text) => serde_json::from_str(&text).unwrap_or(Value::String(text)),
                None => data.clone(),
            });
        }
        unreachable!("validated")
    }

    /// Creates a test player; returns its user id. `code`: a file next to the scenario, `@profile` (the bot under
    /// test, `under_test`), `@opponent` (a duel's second bot) or `@bot:<id>` (a fetched bot from the catalogue).
    pub(crate) async fn create_player(
        &self,
        p: &PlayerSpec,
        base: &Path,
        under_test: Option<&serde_json::Map<String, Value>>,
        opponent: Option<&serde_json::Map<String, Value>>,
        log: &mut impl FnMut(&str),
    ) -> Result<String> {
        let objects = self.objects(&p.room).await?;
        let ctl = objects.iter().find(|o| o["type"] == "controller").ok_or_else(|| Error::Command(format!("{} has no controller", p.room)))?;
        if ctl["user"].is_string() || ctl["reservation"].is_object() {
            return Err(Error::Command(format!("{} is taken", p.room)));
        }
        if self.user_id(&p.name).await?.is_some() {
            return Err(Error::Command(format!("a player {} exists already", p.name)));
        }
        let id_of = || async {
            cli_json(&self.cli, format!("storage.db.users.findOne({{ username: {} }}).then((u) => u && u._id)", js(&p.name)))
                .await?
                .as_str()
                .map(String::from)
                .ok_or_else(|| Error::Command(format!("player {} was not created", p.name)))
        };
        let id = if let Some(code) = &p.code {
            // As a person would start: an account (screepsmod-auth), the code uploaded, then the first spawn placed. So
            // nothing but this code ever plays for it.
            let modules = if code == "@profile" {
                under_test.cloned().ok_or_else(|| Error::Profile("code = \"@profile\": pick a bot for the run".into()))?
            } else if code == "@opponent" {
                opponent.cloned().ok_or_else(|| Error::Profile("code = \"@opponent\": pick the second bot for the duel".into()))?
            } else if let Some(id) = code.strip_prefix("@bot:") {
                crate::bots::load_modules(id)?
            } else {
                let path = base.join(code);
                let text = std::fs::read_to_string(&path).map_err(|e| Error::io(&path, e))?;
                serde_json::Map::from_iter([("main".to_string(), Value::String(text))])
            };
            let (x, y) = match p.spawn {
                Some((x, y)) => (x as i32, y as i32),
                None => {
                    let at = |o: &Value| Some((o["x"].as_i64()? as i32, o["y"].as_i64()? as i32));
                    let sources: Vec<(i32, i32)> = objects.iter().filter(|o| o["type"] == "source").filter_map(at).collect();
                    let terrain = self.api.room_terrain(&p.room, None).await?;
                    at(ctl)
                        .and_then(|c| crate::speedrun::spawn_spot(&terrain, &sources, c))
                        .ok_or_else(|| Error::Command(format!("no good place for a spawn in {}; give one: spawn = [x, y]", p.room)))?
                }
            };
            let follow = self.follow.as_ref().filter(|_| code == "@profile");
            let password = follow.map(|s| crate::benchmark::password(s.as_ref())).unwrap_or_else(random_password);
            self.api.post_public("/api/register/submit", &json!({ "username": p.name, "password": password })).await?;
            let token = self.api.signin(&p.name, &password).await?;
            self.api.post_authed("/api/user/code", &token, &json!({ "branch": "default", "modules": modules })).await?;
            self.api.post_authed("/api/game/place-spawn", &token, &json!({ "room": p.room, "x": x, "y": y, "name": "Spawn1" })).await?;
            // The speedrun mod of open-screeps restarts the world for an upload when the player has a room. The upload
            // came first, but it looks a moment later: take back a restart it may have planned.
            cli_run(&self.cli, "storage.env.set('speedrun:status', 'running')".into()).await?;
            if let Some(s) = follow {
                // Only for watching: the run goes on without it.
                if let Err(e) = crate::benchmark::sign_in(&p.name, &password, s.as_ref()) {
                    log(&format!("profile bench could not be logged in as {}: {e}", p.name));
                }
            }
            log(&format!("player {}: {code} in {}, spawn at {x},{y}", p.name, p.room));
            id_of().await?
        } else {
            let bot = p.bot.as_deref().expect("validated");
            let at = p.spawn.map(|(x, y)| format!(", x: {x}, y: {y}")).unwrap_or_default();
            cli_run(&self.cli, format!("bots.spawn({}, {}, {{ username: {}{at} }})", js(bot), js(&p.room), js(&p.name))).await?;
            log(&format!("player {}: the server's bot {bot} in {}", p.name, p.room));
            id_of().await?
        };
        self.user_ids.lock().unwrap().remove(&p.name);

        if p.rcl.is_some() || p.towers.is_some() {
            let spawn = cli_json(&self.cli, format!("storage.db[\"rooms.objects\"].findOne({{ type: \"spawn\", user: {} }})", js(&id))).await?;
            let (sx, sy) = (spawn["x"].as_i64().unwrap_or(25), spawn["y"].as_i64().unwrap_or(25));
            let terrain = self.api.room_terrain(&p.room, None).await?;
            let mut taken: std::collections::HashSet<(i64, i64)> =
                self.objects(&p.room).await?.iter().filter_map(|o| Some((o["x"].as_i64()?, o["y"].as_i64()?))).collect();
            let mut tiles = Vec::new();
            let want = p.towers.unwrap_or(0) as usize;
            'outer: for r in 2..=4i64 {
                for dx in -r..=r {
                    for dy in -r..=r {
                        if tiles.len() >= want {
                            break 'outer;
                        }
                        let (x, y) = (sx + dx, sy + dy);
                        if dx.abs().max(dy.abs()) != r || !(3..=46).contains(&x) || !(3..=46).contains(&y) {
                            continue;
                        }
                        if terrain.as_bytes()[(y * 50 + x) as usize] & 1 == 1 || taken.contains(&(x, y)) {
                            continue;
                        }
                        taken.insert((x, y));
                        tiles.push((x, y));
                    }
                }
            }
            let level = p.rcl.map(|l| l.max(if want > 0 { 3 } else { 1 }));
            self.paused(|| async {
                if let Some(l) = level {
                    cli_run(&self.cli, format!(
                        "storage.db[\"rooms.objects\"].update({{ room: {}, type: \"controller\" }}, {{ $set: {{ level: {l}, progress: 0, safeMode: null, safeModeAvailable: 0, safeModeCooldown: null }} }})",
                        js(&p.room)
                    ))
                    .await?;
                }
                for (x, y) in &tiles {
                    let tower = json!({
                        "type": "tower", "x": x, "y": y, "room": p.room, "user": id, "notifyWhenAttacked": true,
                        "store": { "energy": 1000 }, "storeCapacityResource": { "energy": 1000 }, "hits": 3000, "hitsMax": 3000,
                        "actionLog": { "attack": null, "heal": null, "repair": null }
                    });
                    cli_run(&self.cli, format!("storage.db[\"rooms.objects\"].insert({tower})")).await?;
                }
                Ok(())
            })
            .await?;
            log(&format!("player {}: RCL {}, {} towers", p.name, level.map(|l| l.to_string()).unwrap_or_else(|| "unchanged".into()), tiles.len()));
        }
        Ok(id)
    }

    pub(crate) async fn remove_player(&self, p: &PlayerSpec) -> Result<()> {
        // bots.removeUser only takes players marked as bots; the name in the mark does not matter.
        cli_run(&self.cli, format!("storage.db.users.update({{ username: {} }}, {{ $set: {{ bot: 'test' }} }})", js(&p.name))).await?;
        cli_run(&self.cli, format!("bots.removeUser({})", js(&p.name))).await?;
        Ok(())
    }
}

/// What watching a run gave.
pub(crate) struct Watched {
    pub(crate) samples: Vec<Sample>,
    pub(crate) last: Vec<Value>,
    pub(crate) specs: Vec<Expect>,
    pub(crate) ended_by: String,
    /// Duels: 'a', 'b', or none (a draw).
    pub(crate) winner: Option<char>,
    pub(crate) gcl: (u64, u64),
}

/// One CLI expression: spawns and GCL (control points) of two players, `[[spawns, gcl], [spawns, gcl]]`.
fn duel_look(a: &str, b: &str) -> String {
    format!(
        "Promise.all([{a}, {b}].map((id) => Promise.all([storage.db['rooms.objects'].find({{ type: 'spawn', user: id }}), storage.db.users.findOne({{ _id: id }})]).then(([s, u]) => [s.length, (u && u.gcl) || 0])))",
        a = js(a),
        b = js(b)
    )
}

static STOP: AtomicBool = AtomicBool::new(false);

/// Ends the run going on at its next look (within a second once it plays); its report is kept, with what it reached.
pub fn stop() {
    STOP.store(true, Ordering::Relaxed);
}
pub(crate) fn stopped() -> bool {
    STOP.load(Ordering::Relaxed)
}
/// What a run ended by [`stop`] says it ended by.
pub const STOPPED: &str = "stopped by you";

/// The run going on in this process: its profile and the game tick it counts from.
static RUN_START: Mutex<Option<(String, u64)>> = Mutex::new(None);

/// The game tick the run going on on this profile's server counts its ticks from, if one plays.
pub fn run_start(profile: &str) -> Option<u64> {
    RUN_START.lock().unwrap().as_ref().filter(|(p, _)| p == profile).map(|(_, t)| *t)
}

/// Tells [`run_start`] of a run until it is dropped, however the run ends.
struct Counting;
impl Counting {
    fn from(profile: &str, tick: u64) -> Self {
        *RUN_START.lock().unwrap() = Some((profile.to_string(), tick));
        Self
    }
}
impl Drop for Counting {
    fn drop(&mut self) {
        *RUN_START.lock().unwrap() = None;
    }
}

/// Ticks a speedrun to each room level may take (from RCL 2 on): room for a slow bot, but not for one that is stuck.
const GOAL_TICKS: [u64; 7] = [5_000, 20_000, 40_000, 80_000, 200_000, 500_000, 1_200_000];

fn goal_check(sc: &Scenario) -> Option<usize> {
    sc.speedrun.then(|| sc.checks.iter().position(|c| c.rcl && c.stop)).flatten()
}

/// The room level a speedrun runs to.
pub fn goal_of(sc: &Scenario) -> Option<u8> {
    first_number(&sc.checks[goal_check(sc)?].expect).map(|n| n as u8)
}

/// Another room level for a speedrun to run to, and the ticks that go with it.
pub fn set_goal(sc: &mut Scenario, rcl: u8) -> Result<()> {
    let i = goal_check(sc).ok_or_else(|| Error::Profile(format!("{}: only a speedrun has a goal to change", sc.name)))?;
    if !(2..=8).contains(&rcl) {
        return Err(Error::Profile(format!("goal RCL {rcl}: 2 to 8")));
    }
    if goal_of(sc) != Some(rcl) {
        sc.checks[i].expect = format!(">= {rcl}");
        sc.ticks = GOAL_TICKS[rcl as usize - 2];
    }
    Ok(())
}

/// What a run on the bench does differently than its file says.
#[derive(Debug, Clone, Default)]
pub struct BenchOptions {
    /// This speedrun mod in the place of the one the scenario names.
    pub speedrun_mod: Option<String>,
    /// A speedrun: to this room level.
    pub goal: Option<u8>,
}

/// Told about every room level a speedrun reached, with all of them so far.
pub(crate) type OnLevels<'a> = &'a mut (dyn FnMut(&[crate::speedrun::Split]) + Send);

/// Watches a run from tick 0: steps at their ticks, a sample of every check every `sample_every` seconds, until a
/// stop check holds, the ticks are up, or (`duel`: the two players' ids) one side has no spawn left. `start`: the
/// game tick to count from (none: now).
#[allow(clippy::too_many_arguments)]
pub(crate) async fn watch(
    ctx: &Ctx<'_>,
    sc: &Scenario,
    session: Option<&Session>,
    events: &Arc<Mutex<Vec<(u64, Event)>>>,
    tick_now: &AtomicU64,
    duel: Option<(&str, &str)>,
    start: Option<u64>,
    mut on_levels: Option<OnLevels<'_>>,
    log: &mut (impl FnMut(&str) + Send),
) -> Result<Watched> {
    let game_time = || async { ctx.api.get_public("/api/game/time").await.map(|v| v["time"].as_u64().unwrap_or(0)) };
    let t0 = match start {
        Some(t) => t,
        None => game_time().await?,
    };
    let _counting = Counting::from(&ctx.profile, t0);
    let clock = Instant::now();
    let deadline = clock + Duration::from_secs(sc.ticks * 5 + 300);
    let specs: Vec<Expect> = sc.checks.iter().map(|c| parse_expect(&c.expect)).collect::<Result<_>>()?;
    let mut done = vec![false; sc.steps.len()];
    let mut samples = Vec::new();
    let mut last: Vec<Value>;
    let ended_by;
    let mut winner = None;
    let mut gcl = (0, 0);
    let mut levels = 0;
    loop {
        let tick = game_time().await?.saturating_sub(t0);
        tick_now.store(tick, Ordering::Relaxed);
        for (i, s) in sc.steps.iter().enumerate() {
            if done[i] || s.at > tick {
                continue;
            }
            done[i] = true;
            if let Some(c) = &s.console {
                session.ok_or_else(|| Error::Profile("console steps need your player".into()))?.console(c).await?;
                log(&format!("tick {tick}: console {c}"));
            } else if let Some(c) = &s.cli {
                let out = cli_run(&ctx.cli, cli_command(c, &ctx.me_id)).await?;
                log(&format!("tick {tick}: cli → {}", out.chars().take(120).collect::<String>()));
            }
            events.lock().unwrap().push((tick, Event::new(Source::Server, "step", None, format!("step at {}", s.at))));
        }
        let snapshot = events.lock().unwrap().clone();
        let mut values = Vec::new();
        for c in &sc.checks {
            values.push(ctx.value(c, &snapshot).await.unwrap_or_else(|e| json!(format!("{UNREAD}{e}"))));
        }
        let summary: Vec<String> = sc.checks.iter().zip(&values).map(|(c, v)| format!("{}={}", c.name, v)).collect();
        log(&format!("tick {tick}: {}", summary.join(", ")));
        samples.push(Sample { tick, values: values.clone() });
        last = values;
        if let Some(on) = on_levels.as_mut() {
            // A look that fails is no reason to end the run: the next one has them all.
            let splits = crate::speedrun::splits(&ctx.cli).await.unwrap_or_default();
            if splits.len() > levels {
                for s in &splits[levels..] {
                    log(&format!("RCL {} at tick {}", s.rcl, s.tick));
                }
                levels = splits.len();
                on(&splits);
            }
        }
        if let Some((a, b)) = duel {
            let v = cli_json(&ctx.cli, duel_look(a, b)).await?;
            let n = |i: usize, j: usize| v[i][j].as_f64().unwrap_or(0.0) as u64;
            let (sa, ga, sb, gb) = (n(0, 0), n(0, 1), n(1, 0), n(1, 1));
            gcl = (ga, gb);
            let out = tick >= sc.ticks || Instant::now() > deadline;
            if let Some((w, by)) = crate::duel::decide(sa, sb, ga, gb, out) {
                winner = w;
                ended_by = format!("duel: {by}");
                break;
            }
            log(&format!("tick {tick}: spawns {sa}:{sb}, GCL {ga}:{gb}"));
        }
        if let Some(c) = sc.checks.iter().zip(&specs).zip(&last).find(|((c, e), v)| c.stop && holds(e, v)).map(|((c, _), _)| c) {
            ended_by = format!("stop: {}", c.name);
            break;
        }
        if tick >= sc.ticks {
            ended_by = "ticks".to_string();
            break;
        }
        if Instant::now() > deadline {
            ended_by = "time limit (server too slow)".to_string();
            break;
        }
        if stopped() {
            ended_by = STOPPED.to_string();
            break;
        }
        let next = Instant::now() + Duration::from_secs(sc.sample_every);
        while Instant::now() < next && !stopped() {
            tokio::time::sleep(Duration::from_millis(500).min(next.saturating_duration_since(Instant::now()))).await;
        }
    }
    Ok(Watched { samples, last, specs, ended_by, winner, gcl })
}

/// The checks' results at the end of a run (`always` ones: the first sample where they broke, if any; a
/// look that failed breaks nothing, but the last one has to be there).
pub(crate) fn check_results(sc: &Scenario, samples: &[Sample], last: Vec<Value>, specs: &[Expect]) -> Vec<CheckResult> {
    sc.checks
        .iter()
        .zip(specs)
        .zip(last)
        .enumerate()
        .map(|(i, ((c, e), v))| {
            let broken = c.always.then(|| samples.iter().find_map(|s: &Sample| s.values.get(i).filter(|v| !unread(v) && !holds(e, v)).cloned())).flatten();
            match broken {
                Some(bad) => CheckResult { name: c.name.clone(), expect: c.expect.clone(), ok: false, value: bad },
                None => CheckResult { name: c.name.clone(), expect: c.expect.clone(), ok: holds(e, &v), value: v },
            }
        })
        .collect()
}

fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn first_number(s: &str) -> Option<u64> {
    let digits: String = s.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// Runs a scenario file against a local profile. `log` gets progress lines. The report is saved and returned.
/// Whether a scenario needs a bot (it uploads one, or a player plays the bot under test).
/// The rooms a scenario names (players first, then checks), each once and in that order. On the bench these are the
/// placeholders `@room1..`; [`crate::bench_run::kept_rooms`] has the rooms chosen for them.
pub fn rooms_of(sc: &Scenario) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in sc.players.iter().map(|p| p.room.as_str()).chain(sc.checks.iter().filter_map(|c| c.room.as_deref())) {
        if !out.iter().any(|o| o == r) {
            out.push(r.to_string());
        }
    }
    out
}

pub fn needs_bot(sc: &Scenario) -> bool {
    sc.deploy || sc.players.iter().any(|p| p.code.as_deref() == Some("@profile"))
}

/// The snapshot a scenario's run keeps of the world before it (one per scenario, replaced by the next run).
pub fn snapshot_name(scenario: &str) -> String {
    let clean: String = scenario.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).take(50).collect();
    format!("before-{clean}")
}

/// Runs a scenario on a local profile. `bot`: what plays as your player (and as players with `code = "@profile"`);
/// without one, the bot the profile suggests for deploy. `restore`: put the world back afterwards (none: as the
/// scenario says).
/// Runs a scenario: in the world of a local profile (`name`, `profile`), or on the benchmark server (`place =
/// "bench"`; the profile is not used). `bot`: the bot picked for the run; `opponent`: a duel's second bot. `answers`: to
/// what the scenario asks; what is missing is taken from the run before.
#[allow(clippy::too_many_arguments)]
pub async fn run(
    path: &Path,
    name: &str,
    profile: &Profile,
    bot: Option<crate::mybots::BotRef>,
    opponent: Option<crate::mybots::BotRef>,
    restore: Option<bool>,
    bench: BenchOptions,
    answers: &BTreeMap<String, String>,
    secrets: Arc<dyn SecretStore>,
    mut log: impl FnMut(&str) + Send,
) -> Result<Report> {
    let mut sc = Scenario::load(path)?;
    STOP.store(false, Ordering::Relaxed);
    if sc.place == Place::Bench {
        if let (Some(m), Some(mods)) = (bench.speedrun_mod, &sc.mods) {
            sc.mods = Some(crate::mods::swap_speedrun(mods, &m)?);
        }
        if let Some(rcl) = bench.goal {
            set_goal(&mut sc, rcl)?;
        }
        return crate::bench_run::run(path, sc, bot, opponent, secrets, log).await;
    }
    let base = path.parent().map(Path::to_path_buf).unwrap_or_default();
    if profile.kind != Kind::Local {
        return Err(Error::Profile(format!("scenarios change the world; profile {name} is not local")));
    }
    let (sc, mut filled) = placeholders::ask(&sc, answers)?;
    let session = Session::open(name, profile, secrets.as_ref()).await?;
    let me = session.me().await?;
    let (sc, found) = placeholders::rooms(&sc, &session, &me.id).await?;
    for (what, room) in &found {
        log(&format!("{}: {room}", placeholders::about(what)));
    }
    filled.extend(found);
    // Before anything changes: the world as it is.
    let snapshot = if restore.unwrap_or(sc.restore) {
        let info = crate::snapshots::server_of(profile).ok_or_else(|| {
            Error::Profile(format!("putting the world back needs one of STILLSUIT's servers; profile {name} uses its own compose file (run it with the world kept: --keep-world, or World after a run: keep the changes)"))
        })?;
        let snap = snapshot_name(&sc.name);
        log("saving the world…");
        let (i, n) = (info.clone(), snap.clone());
        let taken = tokio::task::spawn_blocking(move || crate::snapshots::take(&i, &n)).await.map_err(|e| Error::Command(e.to_string()))??;
        log(&format!("world saved as snapshot {snap} ({} KB); it is put back after the run", taken.bytes / 1024));
        Some((info, snap))
    } else {
        None
    };
    let ctx = Ctx {
        api: Api::new(&profile.url),
        session: Some(&session),
        cli: Arc::new(ServerCli::for_profile(name, profile)?),
        me_id: me.id.clone(),
        profile: name.to_string(),
        user_ids: Mutex::new(HashMap::new()),
        held: false,
        follow: None,
    };
    let started = now_unix();
    let clock = Instant::now();

    // Events (console errors, bot events) for checks and the report.
    let events: Arc<Mutex<Vec<(u64, Event)>>> = Arc::new(Mutex::new(Vec::new()));
    let tick_now = Arc::new(AtomicU64::new(0));
    let (tx, mut rx) = mpsc::channel(512);
    let mon = tokio::spawn(monitor::run(name.into(), profile.clone(), secrets.clone(), tx, Duration::from_secs(3600)));
    let collector = {
        let (events, tick_now) = (events.clone(), tick_now.clone());
        tokio::spawn(async move {
            while let Some(e) = rx.recv().await {
                if e.kind == "monitor" || (e.kind == "log" && e.source == Source::Console && events.lock().unwrap().len() > 5000) {
                    continue;
                }
                events.lock().unwrap().push((tick_now.load(Ordering::Relaxed), e));
            }
        })
    };

    let old_duration = first_number(&cli_run(&ctx.cli, "system.getTickDuration()".into()).await?);
    let mut created: Vec<&PlayerSpec> = Vec::new();
    let mut git = None;
    let mut bot_label = None;
    let mut played = None;

    let body = async {
        let code = if needs_bot(&sc) {
            let bot = bot.clone().or_else(|| profile.bot.clone().map(crate::mybots::BotRef::Mine)).ok_or_else(|| Error::Profile("pick a bot for the run".into()))?;
            let mut l = |s: &str| log(s);
            let c = crate::mybots::code(&bot, &mut l).await?;
            played = Some(Played { key: bot.key(), label: c.label.clone(), version: c.version.clone() });
            Some(c)
        } else {
            None
        };
        if let Some(c) = &code {
            git = c.git.clone();
            bot_label = Some(format!("{} {}", c.label, c.version));
            if sc.deploy {
                deploy::deploy(name, profile, &session, c, |s| log(s)).await?;
            }
        }
        for p in &sc.players {
            ctx.create_player(p, &base, code.as_ref().map(|c| &c.modules), None, &mut log).await?;
            created.push(p);
        }
        if let Some(d) = sc.tick_duration {
            cli_run(&ctx.cli, format!("system.setTickDuration({d})")).await?;
            log(&format!("tick duration {d} ms"));
        }
        // Give the monitor a moment to connect before tick 0.
        tokio::time::sleep(Duration::from_secs(2)).await;
        let w = watch(&ctx, &sc, Some(&session), &events, &tick_now, None, None, None, &mut log).await?;
        Ok::<_, Error>((w.samples, w.last, w.specs, w.ended_by))
    };
    let outcome = body.await;

    // Clean up whatever happened.
    let mut cleanup_errors = Vec::new();
    if let (Some(_), Some(d)) = (sc.tick_duration, old_duration) {
        if let Err(e) = cli_run(&ctx.cli, format!("system.setTickDuration({d})")).await {
            cleanup_errors.push(e.to_string());
        }
    }
    for p in created.iter().filter(|p| !p.keep) {
        match ctx.remove_player(p).await {
            Ok(()) => log(&format!("player {} removed", p.name)),
            Err(e) => cleanup_errors.push(e.to_string()),
        }
    }
    mon.abort();
    collector.abort();
    let mut restored = None;
    if let Some((info, snap)) = snapshot {
        let (s, n) = (secrets.clone(), snap.clone());
        let (ltx, mut lrx) = mpsc::unbounded_channel::<String>();
        let job = tokio::task::spawn_blocking(move || {
            crate::snapshots::restore(&info, &n, s.as_ref(), Duration::from_secs(600), &mut |line| {
                let _ = ltx.send(line.to_string());
            })
        });
        while let Some(line) = lrx.recv().await {
            log(&line);
        }
        match job.await.map_err(|e| Error::Command(e.to_string())).and_then(|r| r) {
            Ok(()) => restored = Some(snap),
            Err(e) => cleanup_errors.push(format!("putting the world back: {e}")),
        }
    }

    let ticks_run = tick_now.load(Ordering::Relaxed);
    let event_lines: Vec<EventLine> = events
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, e)| !(e.source == Source::Console && e.kind == "log"))
        .take(MAX_EVENTS)
        .map(|(t, e)| EventLine { tick: *t, kind: e.kind.clone(), text: e.text.chars().take(300).collect() })
        .collect();
    let (samples, checks, ended_by, error) = match outcome {
        Ok((samples, last, specs, ended_by)) => {
            let checks = check_results(&sc, &samples, last, &specs);
            (samples, checks, ended_by, None)
        }
        Err(e) => (vec![], vec![], "error".to_string(), Some(e.to_string())),
    };
    let error = match (error, cleanup_errors.is_empty()) {
        (Some(e), _) => Some(e),
        (None, false) => Some(format!("cleanup: {}", cleanup_errors.join("; "))),
        (None, true) => None,
    };
    let ok = error.is_none() && checks.iter().all(|c: &CheckResult| c.ok);
    let value = if ok { run_value(&sc, &ended_by, ticks_run, &checks) } else { None };
    let ended_by_copy = ended_by.clone();
    let report = Report {
        scenario: sc.name.clone(),
        file: path.display().to_string(),
        profile: name.into(),
        started,
        git,
        bot: bot_label,
        played,
        ticks_run,
        seconds: clock.elapsed().as_secs(),
        ended_by,
        ok,
        checks,
        samples,
        events: event_lines,
        error: error.clone(),
        restored,
        filled,
        place: Place::World,
        opponent: None,
        runs: vec![RunOutcome { rooms: vec![], ok, ticks: ticks_run, ended_by: ended_by_copy, value, winner: None, seconds: clock.elapsed().as_secs(), error, splits: vec![] }],
        value,
        better: sc.better,
        duel: None,
        mods: crate::snapshots::server_of(profile).map(|i| i.mods()).unwrap_or_default(),
    };
    save_report(&report)?;
    Ok(report)
}

#[cfg(test)]
mod editing_tests {
    use super::*;

    #[test]
    fn names_and_templates() {
        assert!(valid_file("tower-target.toml") && valid_file("towers.js"));
        assert!(!valid_file("../x.toml") && !valid_file("x.txt") && !valid_file(".toml"));
        let t = with_name("# c\nname = \"old\"\nticks = 5\n[[player]]\nname = \"P\"\n", "new");
        assert!(t.contains("name = \"new\"") && t.contains("name = \"P\""));
        assert!(with_name("ticks = 5\n", "x").starts_with("name = \"x\"\n"));
        for name in templates() {
            let text = with_name(template(&name).unwrap(), "t");
            assert_eq!(check_text(&text), Ok(()), "template {name}");
        }
        assert!(check_text("name = \"x\"\nticks = 0\n").unwrap_err().contains("above 0"));
        assert!(check_text("name = ").unwrap_err().contains("line 1"));
        assert_eq!(code_files(template("tower-target").unwrap()), ["towers.js"]);
    }

    #[test]
    fn create_copies_test_code() {
        let tmp = tempfile::tempdir().unwrap();
        let _env = crate::paths::TEST_ENV.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("STILLSUIT_CONFIG_DIR", tmp.path());
        let p = create("raid", template("tower-target").unwrap(), None).unwrap();
        assert!(Scenario::load(&p).unwrap().name == "raid");
        assert!(own_dir().join("towers.js").exists());
        assert!(create("raid", EMPTY, None).is_err());
        assert!(create("bad name", EMPTY, None).is_err());
        save_file("raid.toml", "x").unwrap();
        assert!(save_file("../raid.toml", "x").is_err());
        delete_file("raid.toml").unwrap();
        assert!(!p.exists());
        std::env::remove_var("STILLSUIT_CONFIG_DIR");
    }

    #[test]
    fn sums_and_me() {
        let o = json!({ "store": { "energy": 700 } });
        assert_eq!(number_at(&o, "store.energy"), 700.0);
        assert_eq!(number_at(&o, "store.power"), 0.0);
        assert_eq!(cli_command("find({ user: $me })", "abc"), r#"find({ user: "abc" })"#);
        for (file, text) in EXAMPLES.iter().filter(|(f, _)| f.ends_with(".toml")) {
            Scenario::parse(text, Path::new(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        }
        let kg = Scenario::parse(template("keeper-gap").unwrap(), Path::new("k")).unwrap();
        assert!(kg.checks[0].always && kg.steps[0].cli.as_deref().unwrap().contains("$me"));
        let rd = Scenario::parse(template("raid-drain").unwrap(), Path::new("r")).unwrap();
        assert_eq!(rd.checks[0].count.as_ref().unwrap().sum.as_deref(), Some("store.energy"));
    }

    #[test]
    fn shipped_unless_replaced() {
        let cfg = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let _env = crate::paths::TEST_ENV.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("STILLSUIT_CONFIG_DIR", cfg.path());
        std::env::set_var("STILLSUIT_DATA_DIR", data.path());
        let names = |l: &[Listed]| l.iter().map(|x| (x.scenario.as_ref().unwrap().name.clone(), x.shipped)).collect::<Vec<_>>();
        std::fs::write(write_shipped().unwrap().join("rcl2.toml"), "name = \"rcl2\"\nticks = 1\n").unwrap(); // of an earlier version
        let all = list(&[]);
        let shipped = ["duel-near", "fresh-start", "keeper-gap", "raid-drain", "smoke", "speedrun", "tower-target"];
        assert_eq!(names(&all), shipped.map(|n| (n.to_string(), true)));
        create("smoke", template("smoke").unwrap(), None).unwrap();
        create("mine", EMPTY, None).unwrap();
        let all = list(&[]);
        assert_eq!(
            names(&all),
            [
                ("mine".into(), false),
                ("smoke".into(), false),
                ("duel-near".into(), true),
                ("fresh-start".into(), true),
                ("keeper-gap".into(), true),
                ("raid-drain".into(), true),
                ("speedrun".into(), true),
                ("tower-target".into(), true)
            ]
        );
        // A benchmark file of before becomes one of your scenarios, once; the old file stays.
        let old = cfg.path().join("benchmarks");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("rcl6.toml"), "name='rcl6'\nroom='auto'\ntarget_rcl=6\nmax_ticks=90000\nruns=1").unwrap();
        let all = list(&[]);
        let rcl6 = all.iter().find(|l| l.scenario.as_ref().is_ok_and(|s| s.name == "rcl6")).expect("adopted");
        assert!(!rcl6.shipped && rcl6.scenario.as_ref().unwrap().place == Place::Bench);
        assert!(old.join("rcl6.toml").exists());
        assert!(adopt_legacy().is_empty(), "only once");
        delete_file("rcl6.toml").unwrap();
        assert!(!list(&[]).iter().any(|l| l.path.ends_with("rcl6.toml")), "deleted is deleted");
        std::env::remove_var("STILLSUIT_CONFIG_DIR");
        std::env::remove_var("STILLSUIT_DATA_DIR");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = r#"
name = "tower-target"
ticks = 300
tick_duration = 200

[[player]]
name = "Target"
room = "W1N3"
bot = "zeswarm"
code = "towers.js"
rcl = 5
towers = 2

[[step]]
at = 10
console = 'Memory.x = 1'

[[check]]
name = "towers"
room = "W1N3"
count = { type = "tower", user = "Target" }
expect = "== 0"
stop = true

[[check]]
name = "errors"
errors = true
expect = "== 0"
"#;

    #[test]
    fn a_run_tells_its_start_while_it_plays() {
        let run = Counting::from("bench-x", 54073);
        assert_eq!(run_start("bench-x"), Some(54073));
        assert_eq!(run_start("local"), None);
        drop(run);
        assert_eq!(run_start("bench-x"), None);
    }

    #[test]
    fn parse_example() {
        let s = Scenario::parse(EXAMPLE, Path::new("x")).unwrap();
        assert_eq!(s.players[0].towers, Some(2));
        assert!(s.deploy, "deploy defaults to true");
        assert_eq!(s.sample_every, 10);
        assert_eq!(s.checks[0].count.as_ref().unwrap().ty.as_deref(), Some("tower"));
    }

    #[test]
    fn invalid_scenarios() {
        let bad = |t: &str| Scenario::parse(t, Path::new("x")).unwrap_err().to_string();
        assert!(bad("name='x'\nticks=10\n[[check]]\nname='c'\nexpect='== 1'").contains("exactly one"));
        assert!(bad("name='x'\nticks=10\n[[check]]\nname='c'\nrcl=true\nexpect='== 1'").contains("needs a room"));
        assert!(bad("name='x'\nticks=10\n[[check]]\nname='c'\nerrors=true\nexpect='about 1'").contains("start with"));
        assert!(bad("name='x'\nticks=10\n[[step]]\nat=1").contains("exactly one of console or cli"));
        assert!(bad("name='x'\nticks=10\n[[player]]\nname='P'\nroom='nowhere'\nbot='z'").contains("check name"));
        assert!(bad("name='x'\nticks=10\ntypo=1").contains("unknown field"));
        assert!(bad("name='bad name'\nticks=10").contains("letters"));
    }

    #[test]
    fn expectations() {
        let e = |s: &str, v: Value| holds(&parse_expect(s).unwrap(), &v);
        assert!(e("== 0", json!(0)));
        assert!(e(">= 3", json!(4)));
        assert!(!e("< 3", json!(3)));
        assert!(!e("!= 2", json!(format!("{UNREAD}timed out"))), "nothing is known");
        assert!(!e("!= lost", json!(format!("{UNREAD}timed out"))));
        assert!(e("!= 2", json!("error: x")), "non-numbers are not equal to a number");
        assert!(!e(">= 1", json!(null)));
        assert!(e("== W5N8", json!("W5N8")));
        assert!(e("!= done", json!("running")));
        assert!(e("== 5", json!("5")), "numeric strings compare as numbers");
        assert!(parse_expect("> abc").is_err());
    }

    #[test]
    fn numbers_from_cli_output() {
        assert_eq!(first_number("200"), Some(200));
        assert_eq!(first_number("Current minimal tick duration is 250ms"), Some(250));
        assert_eq!(first_number("none"), None);
    }

    #[test]
    fn report_round_trip() {
        let r = Report {
            scenario: "s".into(),
            file: "f".into(),
            profile: "p".into(),
            started: 1,
            git: None,
            bot: None,
            ticks_run: 10,
            seconds: 3,
            ended_by: "ticks".into(),
            ok: true,
            checks: vec![CheckResult { name: "c".into(), expect: "== 0".into(), value: json!(0), ok: true }],
            samples: vec![Sample { tick: 0, values: vec![json!(0)] }],
            events: vec![],
            error: None,
            restored: None, filled: BTreeMap::new(),
            played: Some(Played { key: "mine:a".into(), label: "a".into(), version: "abc1234".into() }),
            place: Place::Bench,
            opponent: None,
            runs: vec![RunOutcome { rooms: vec!["W1N1".into()], ok: true, ticks: 10, ended_by: "ticks".into(), value: None, winner: None, seconds: 3, error: None, splits: vec![crate::speedrun::Split { rcl: 2, tick: 9, stats: None }] }],
            value: Some(10.0),
            better: Better::Higher,
            duel: Some(DuelScore { a: 1, b: 0, draws: 1 }),
            mods: vec!["screepsmod-auth".into()],
        };
        let text = serde_json::to_string(&r).unwrap();
        assert_eq!(serde_json::from_str::<Report>(&text).unwrap(), r);
        // Reports from before `played` and `restored` still read.
        let mut old: Value = serde_json::from_str(&text).unwrap();
        old.as_object_mut().unwrap().retain(|k, _| !["played", "restored", "place", "opponent", "runs", "value", "better", "duel", "mods"].contains(&k.as_str()));
        let old: Report = serde_json::from_value(old).unwrap();
        assert_eq!((old.played, old.place, old.runs.len(), old.better), (None, Place::World, 0, Better::Lower));
    }

    fn bench(extra: &str) -> std::result::Result<Scenario, String> {
        let text = format!("name = \"b\"\nplace = \"bench\"\nticks = 100\ndeploy = false\nrooms = {{ count = 2, distance = 2 }}\n{extra}");
        Scenario::parse(&text, Path::new("t")).map_err(|e| e.to_string())
    }

    #[test]
    fn mods_and_speedruns() {
        let sr = |extra: &str, player: &str| {
            let text = format!("name = \"s\"\nplace = \"bench\"\nticks = 100\ndeploy = false\nspeedrun = true\n{extra}\n[[player]]\nname = \"Bot\"\nroom = \"W7N3\"\nbot = \"zeswarm\"\ncode = \"@profile\"\n{player}\n[[check]]\nname = \"RCL\"\nroom = \"W7N3\"\nrcl = true\nexpect = \">= 5\"\nstop = true\n");
            Scenario::parse(&text, Path::new("t")).map_err(|e| e.to_string())
        };
        assert_eq!(sr("", "spawn = [20, 30]").unwrap().players[0].spawn, Some((20, 30)));
        assert!(sr("", "spawn = [0, 30]").unwrap_err().contains("1 to 48"));
        assert!(sr("", "rcl = 3").unwrap_err().contains("without rcl"));
        assert!(sr("mods = [\"a b\"]", "").unwrap_err().contains("npm package"));
        assert!(sr("mods = []", "").is_ok());
        let world = Scenario::parse("name = \"w\"\nticks = 1\nmods = [\"screepsmod-history\"]\n", Path::new("t")).unwrap_err().to_string();
        assert!(world.contains("only with place"), "{world}");
        let shipped = Scenario::parse(template("speedrun").unwrap(), Path::new("t")).unwrap();
        assert!(shipped.speedrun && rooms_of(&shipped) == [crate::speedrun::ROOM]);
        assert_eq!(shipped.mods.clone().unwrap(), [crate::mods::SPEEDRUN]);
        assert_eq!(goal_of(&shipped), Some(5));
        let mut to7 = shipped.clone();
        set_goal(&mut to7, 7).unwrap();
        assert_eq!((goal_of(&to7), to7.checks[0].expect.as_str()), (Some(7), ">= 7"));
        assert!(to7.ticks > shipped.ticks, "a higher level gets more time");
        assert!(set_goal(&mut to7, 1).is_err() && set_goal(&mut to7, 9).is_err());
        let mut other = Scenario::parse("name = \"w\"\nticks = 1\n", Path::new("t")).unwrap();
        assert!(set_goal(&mut other, 3).is_err() && goal_of(&other).is_none());
    }

    #[test]
    fn bench_format() {
        let players = "[[player]]\nname = \"A\"\nroom = \"@room1\"\nbot = \"zeswarm\"\ncode = \"@profile\"\n[[player]]\nname = \"B\"\nroom = \"@room2\"\nbot = \"zeswarm\"\ncode = \"@opponent\"\n";
        let ok = bench(&format!("duel = true\nruns = 2\n{players}[[check]]\nname = \"towers\"\nroom = \"@room2\"\ncount = {{ type = \"tower\", user = \"B\" }}\nexpect = \">= 0\"\n[[step]]\nat = 5\ncli = 'x(\"@room1\")'\n")).unwrap();
        // Rooms filled in, players named Bench…, checks follow the names.
        let p = ok.placed(&["W1N1".into(), "W3N1".into()]);
        assert_eq!((p.players[0].name.as_str(), p.players[0].room.as_str(), p.players[1].room.as_str()), ("BenchA", "W1N1", "W3N1"));
        assert_eq!(p.checks[0].room.as_deref(), Some("W3N1"));
        assert_eq!(p.checks[0].count.as_ref().unwrap().user.as_deref(), Some("BenchB"));
        assert_eq!(p.steps[0].cli.as_deref(), Some("x(\"W1N1\")"));
        // The rooms it names: players first, each once.
        assert_eq!(rooms_of(&ok), ["@room1", "@room2"]);
        assert_eq!(rooms_of(&p), ["W1N1", "W3N1"]);
        // What the bench refuses.
        assert!(bench("[[player]]\nname = \"A\"\nroom = \"@room3\"\nbot = \"zeswarm\"\n").unwrap_err().contains("player"));
        assert!(bench(players).unwrap_err().contains("@opponent"), "@opponent needs duel = true");
        assert!(bench("deploy = true\n[[player]]\nname = \"A\"\nroom = \"@room1\"\nbot = \"zeswarm\"\n").is_err());
        assert!(bench("[[player]]\nname = \"A\"\nroom = \"@room1\"\nbot = \"zeswarm\"\n[[check]]\nname = \"e\"\nerrors = true\nexpect = \"== 0\"\n").unwrap_err().contains("no player of yours"));
        assert!(bench("score = \"nope\"\n[[player]]\nname = \"A\"\nroom = \"@room1\"\nbot = \"zeswarm\"\n").unwrap_err().contains("score"));
        // @room… only on the bench.
        assert!(Scenario::parse("name = \"w\"\nticks = 9\n[[player]]\nname = \"A\"\nroom = \"@room1\"\nbot = \"zeswarm\"\n", Path::new("t")).is_err());
    }

    #[test]
    fn values_and_medians() {
        let sc = Scenario::parse("name = \"v\"\nticks = 9\n", Path::new("t")).unwrap();
        assert_eq!(run_value(&sc, "stop: RCL", 120, &[]), Some(120.0));
        assert_eq!(run_value(&sc, "ticks", 120, &[]), None);
        let mut by_check = sc.clone();
        by_check.score = Some("energy".into());
        let c = CheckResult { name: "energy".into(), expect: ">= 0".into(), value: json!(4500), ok: true };
        assert_eq!(run_value(&by_check, "ticks", 9, &[c]), Some(4500.0));
        let o = |ok: bool, v: Option<f64>| RunOutcome { rooms: vec![], ok, ticks: 0, ended_by: String::new(), value: v, winner: None, seconds: 0, error: None, splits: vec![] };
        assert_eq!(median_value(&[o(true, Some(300.0)), o(true, Some(100.0)), o(true, Some(200.0))]), Some(200.0));
        assert_eq!(median_value(&[o(true, Some(300.0)), o(false, None), o(true, Some(100.0))]), Some(200.0), "2 of 3 passed: median of those");
        assert_eq!(median_value(&[o(true, Some(300.0)), o(false, None)]), None, "half is not enough");
        assert_eq!(median_value(&[o(true, Some(7.0))]), Some(7.0));
    }
}
