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

mod expect;
mod files;
mod report;
mod run;

pub use expect::*;
pub use files::*;
pub use report::*;
pub use run::*;

use std::path::Path;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    placeholders::{self, Ask},
    profile::{valid_name, valid_room_name},
    Error, Result,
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

/// Ticks a speedrun to each room level may take (from RCL 2 on): room for a slow bot, but not for one that is stuck.
const GOAL_TICKS: [u64; 7] = [5_000, 20_000, 40_000, 80_000, 200_000, 500_000, 1_200_000];

/// The first whole number in a text (the server's CLI answers in sentences).
fn first_number(s: &str) -> Option<u64> {
    let digits: String = s.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
    fn numbers_from_cli_output() {
        assert_eq!(first_number("200"), Some(200));
        assert_eq!(first_number("Current minimal tick duration is 250ms"), Some(250));
        assert_eq!(first_number("none"), None);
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
}
