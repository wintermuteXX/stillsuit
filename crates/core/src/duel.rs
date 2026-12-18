//! Duels of before: their files (`<config>/duels/*.toml`, turned into scenarios: a duel is a scenario with
//! `duel = true` now) and their results (`<data>/duels/<name>.json`, still shown in Tests → Results). Also what the
//! scenario runner uses for duels: room positions and who won.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{
    benchmark::Contender,
    paths,
    profile::valid_name,
    Error, Result,
};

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

/// Duel files of before (`<config>/duels/*.toml`), to be turned into scenarios.
pub fn legacy_specs() -> Vec<DuelSpec> {
    let Ok(dir) = std::fs::read_dir(paths::config_dir().join("duels")) else { return vec![] };
    dir.filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .filter_map(|p| std::fs::read_to_string(&p).ok().and_then(|t| DuelSpec::parse(&t, &p.display().to_string()).ok()))
        .collect()
}

impl DuelSpec {
    /// The same duel as a scenario file.
    pub fn to_scenario(&self) -> String {
        let s = crate::benchmark::toml_str;
        format!(
            "# Made from the duel file {name}.toml of before (duels are scenarios now).\nname = {n}\nabout = {about}\nplace = \"bench\"\nrooms = {{ count = 2, distance = {d} }}\nduel = true\nruns = {runs}\nticks = {ticks}\n{td}sample_every = {every}\ndeploy = false\n\n[[player]]\nname = \"A\"\nroom = \"@room1\"\nbot = \"zeswarm\"\ncode = \"@profile\"\n\n[[player]]\nname = \"B\"\nroom = \"@room2\"\nbot = \"zeswarm\"\ncode = \"@opponent\"\n",
            name = self.name,
            n = s(&self.name),
            about = s(&self.about),
            d = self.distance,
            runs = self.runs,
            ticks = self.max_ticks,
            td = self.tick_duration.map(|d| format!("tick_duration = {d}\n")).unwrap_or_default(),
            every = self.sample_every,
        )
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_specs_become_scenarios() {
        let spec = DuelSpec::parse("name='far'\nabout='Far apart'\ndistance=3\nmax_ticks=9000\nruns=4", "t").unwrap();
        let sc = crate::scenario::Scenario::parse(&spec.to_scenario(), std::path::Path::new("t")).unwrap();
        assert!(sc.duel && sc.runs == 4 && sc.ticks == 9000);
        assert_eq!(sc.rooms.unwrap().distance, Some(3));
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
    }

    #[test]
    fn who_wins() {
        assert_eq!(decide(1, 1, 5, 9, false), None);
        assert_eq!(decide(0, 1, 5, 9, false), Some((Some('b'), "no spawn left")));
        assert_eq!(decide(2, 0, 0, 9, false), Some((Some('a'), "no spawn left")));
        assert_eq!(decide(0, 0, 5, 9, false), Some((None, "both lost their spawns")));
        assert_eq!(decide(1, 1, 9, 5, true), Some((Some('a'), "GCL")));
        assert_eq!(decide(1, 1, 5, 5, true), Some((None, "equal GCL")));
    }
}
