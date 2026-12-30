//! What a run gave: the report, kept as one JSON file per run.

use std::{collections::BTreeMap, path::PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Better, Place, Scenario};
use crate::{deploy::GitInfo, paths, Error, Result};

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use serde_json::json;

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
