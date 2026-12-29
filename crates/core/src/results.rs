//! Test results in one model, each tied to the bot (and version) that played.
//!
//! Every test is a scenario (#55): in the world, a benchmark (`place = "bench"`, a measured value) or a duel. Their
//! reports (`scenario::load_reports`) are read and turned into [`ResultEntry`]s, and so are the results of before
//! benchmarks and duels were scenarios (`benchmark::highscores`, `duel::results`; under the same test name). From
//! them come a board per test (bots and versions ranked, with their history) and a matrix per bot (all tests over
//! its recent versions).
//!
//! What a result is: a run passes or fails; its value is the scenario's `score` (by default the ticks until a stop
//! check held; with several runs the median), better as the scenario says (`better`, lower by default). A duel
//! gives a result to each of its two bots: passed when it won more runs than it lost; no value.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::benchmark::{self, Contender, Score};
use crate::duel::{self, DuelResult};
use crate::scenario::{self, Better, Place, Report, Scenario};
use crate::speedrun::Split;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, serde::Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "lowercase")]
pub enum TestKind {
    Scenario,
    Benchmark,
    Duel,
}

/// What kind of scenario a test is (for showing it).
pub fn kind_of(place: Place, duel: bool) -> TestKind {
    match (place, duel) {
        (Place::Bench, true) => TestKind::Duel,
        (Place::Bench, false) => TestKind::Benchmark,
        _ => TestKind::Scenario,
    }
}

/// A test that can be run (a scenario: in the world, a benchmark or a duel).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TestInfo {
    pub kind: TestKind,
    pub name: String,
    pub about: String,
    /// A bot plays in it (results belong to bots); false for scenarios that only run test code.
    pub with_bot: bool,
    /// Runs or scores recorded.
    pub results: u32,
}

/// One result: a scenario run, or a benchmark score (itself a few runs).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ResultEntry {
    pub kind: TestKind,
    pub test: String,
    /// `mine:<name>` or `bot:<id>`; none when no bot played, or for old runs that kept only a text.
    pub bot: Option<String>,
    /// The bot's name (or what an old run kept), "test code" when no bot played.
    pub label: String,
    pub version: String,
    /// Unix seconds.
    pub date: u64,
    pub ok: bool,
    /// The test's value (ticks until a stop check held by default; the median when there were several runs).
    pub value: Option<f64>,
    pub better: Better,
    /// Short: failed checks, runs that reached the target, or the error.
    pub note: String,
}

/// A scenario's report as results: one, or two for a duel (one per bot).
pub fn from_report(r: &Report) -> Vec<ResultEntry> {
    let first = entry_of(r);
    match (&r.duel, &r.opponent) {
        (Some(d), Some(b)) => {
            let note = |won: u32, lost: u32, other: &str| {
                let how = if won > lost { "won" } else if won < lost { "lost" } else { "drew" };
                format!("{how} {won}–{lost}{} against {other}", if d.draws > 0 { format!(" ({} drawn)", d.draws) } else { String::new() })
            };
            let a = ResultEntry { ok: d.a > d.b, value: None, note: note(d.a, d.b, &format!("{} {}", b.label, b.version)), ..first.clone() };
            let b_entry = ResultEntry {
                bot: Some(b.key.clone()),
                label: b.label.clone(),
                version: b.version.clone(),
                ok: d.b > d.a,
                value: None,
                note: note(d.b, d.a, &format!("{} {}", first.label, first.version)),
                ..first
            };
            vec![a, b_entry]
        }
        _ => vec![first],
    }
}

fn entry_of(r: &Report) -> ResultEntry {
    let (bot, label, version) = match (&r.played, &r.bot) {
        (Some(p), _) => (Some(p.key.clone()), p.label.clone(), p.version.clone()),
        // Before `played`: only "name version".
        (None, Some(text)) => match text.rsplit_once(' ') {
            Some((l, v)) => (None, l.to_string(), v.to_string()),
            None => (None, text.clone(), String::new()),
        },
        (None, None) => (None, "test code".to_string(), r.git.as_ref().map(|g| format!("{}{}", g.commit, if g.dirty { "+" } else { "" })).unwrap_or_default()),
    };
    let failed: Vec<&str> = r.checks.iter().filter(|c| !c.ok).map(|c| c.name.as_str()).collect();
    let note = match (&r.error, failed.is_empty()) {
        (Some(e), _) => e.chars().take(120).collect(),
        (None, false) => format!("failed: {}", failed.join(", ")),
        (None, true) => r.ended_by.clone(),
    };
    // Reports before `runs` kept no value: the tick a stop check ended a passed run.
    let value = if r.runs.is_empty() { (r.ok && r.ended_by.starts_with("stop")).then_some(r.ticks_run as f64) } else { r.value };
    ResultEntry {
        kind: kind_of(r.place, r.duel.is_some()),
        test: r.scenario.clone(),
        bot,
        label,
        version,
        date: r.started,
        ok: r.ok,
        value,
        better: r.better,
        note,
    }
}

/// A benchmark score as a result.
pub fn from_score(s: &Score) -> ResultEntry {
    let bot = match &s.contender {
        Contender::Bot(id) => Some(format!("bot:{id}")),
        Contender::Mine(n) => Some(format!("mine:{n}")),
        Contender::Profile(_) => None,
    };
    let reached = s.runs.iter().filter(|r| r.reached).count();
    ResultEntry {
        kind: TestKind::Benchmark,
        test: s.benchmark.clone(),
        bot,
        label: s.label.clone(),
        version: s.version.clone(),
        date: s.date,
        ok: s.median.is_some(),
        value: s.median.map(|m| m as f64),
        better: Better::Lower,
        note: format!("{reached}/{} runs reached RCL {}", s.runs.len(), s.target_rcl),
    }
}

/// A duel as two results, one for each bot.
pub fn from_duel(d: &DuelResult) -> [ResultEntry; 2] {
    let side = |me: &duel::Side, other: &duel::Side, won: u32, lost: u32| {
        let how = if won > lost { "won" } else if won < lost { "lost" } else { "drew" };
        ResultEntry {
            kind: TestKind::Duel,
            test: d.duel.clone(),
            bot: me.key(),
            label: me.label.clone(),
            version: me.version.clone(),
            date: d.date,
            ok: won > lost,
            value: None,
            better: Better::Lower,
            note: format!("{how} {won}–{lost}{} against {} {}", if d.draws > 0 { format!(" ({} drawn)", d.draws) } else { String::new() }, other.label, other.version),
        }
    };
    [side(&d.a, &d.b, d.wins_a, d.wins_b), side(&d.b, &d.a, d.wins_b, d.wins_a)]
}

/// A bot in one version on a test's board.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ResultRow {
    pub bot: Option<String>,
    pub label: String,
    pub version: String,
    pub runs: u32,
    pub passed: u32,
    /// The best value of its passing results.
    pub best: Option<f64>,
    /// Its newest result.
    pub last: ResultEntry,
}

/// The board of one test: bots and versions, best first (pass rate, then value, then newest), and all results,
/// newest first (the history).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ResultBoard {
    pub rows: Vec<ResultRow>,
    pub history: Vec<ResultEntry>,
}

pub fn board(entries: Vec<ResultEntry>) -> ResultBoard {
    let mut groups: BTreeMap<(Option<String>, String, String), Vec<ResultEntry>> = BTreeMap::new();
    for e in &entries {
        groups.entry((e.bot.clone(), e.label.clone(), e.version.clone())).or_default().push(e.clone());
    }
    let mut rows: Vec<ResultRow> = groups
        .into_iter()
        .map(|((bot, label, version), es)| ResultRow {
            bot,
            label,
            version,
            runs: es.len() as u32,
            passed: es.iter().filter(|e| e.ok).count() as u32,
            best: best_of(&es),
            last: es.iter().max_by_key(|e| e.date).cloned().expect("a group has entries"),
        })
        .collect();
    let better = entries.first().map(|e| e.better).unwrap_or_default();
    // Unset values last; then the better one first.
    let key = |v: Option<f64>| match (v, better) {
        (None, _) => f64::INFINITY,
        (Some(v), Better::Lower) => v,
        (Some(v), Better::Higher) => -v,
    };
    rows.sort_by(|a, b| {
        // Pass rate a.passed/a.runs against b.passed/b.runs, without floats.
        (b.passed as u64 * a.runs as u64)
            .cmp(&(a.passed as u64 * b.runs as u64))
            .then(key(a.best).total_cmp(&key(b.best)))
            .then(b.last.date.cmp(&a.last.date))
    });
    let mut history = entries;
    history.sort_by_key(|e| std::cmp::Reverse(e.date));
    ResultBoard { rows, history }
}

/// The best value of the passed results among `es` (lowest or highest, as the test says).
fn best_of<E: std::borrow::Borrow<ResultEntry>>(es: &[E]) -> Option<f64> {
    let vals = es.iter().map(|e| e.borrow()).filter(|e| e.ok).filter_map(|e| e.value.map(|v| (v, e.better)));
    vals.fold(None, |best: Option<f64>, (v, b)| {
        Some(match (best, b) {
            (None, _) => v,
            (Some(x), Better::Lower) => x.min(v),
            (Some(x), Better::Higher) => x.max(v),
        })
    })
}

/// One test's results for one version of a bot.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ResultCell {
    pub runs: u32,
    pub passed: u32,
    pub best: Option<f64>,
    /// Its newest result passed.
    pub last_ok: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ResultMatrixRow {
    pub kind: TestKind,
    pub test: String,
    /// One per version of [`ResultMatrix::versions`]; none: not run with it.
    pub cells: Vec<Option<ResultCell>>,
}

/// A bot over its recent versions: one row per test it ran, one column per version (newest first).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ResultMatrix {
    pub bot: String,
    pub label: String,
    pub versions: Vec<String>,
    pub rows: Vec<ResultMatrixRow>,
}

pub fn matrix(entries: &[ResultEntry], bot: &str, max_versions: usize) -> ResultMatrix {
    let mine: Vec<&ResultEntry> = entries.iter().filter(|e| e.bot.as_deref() == Some(bot)).collect();
    // Versions by their newest result.
    let mut newest: BTreeMap<&str, u64> = BTreeMap::new();
    for e in &mine {
        let d = newest.entry(e.version.as_str()).or_default();
        *d = (*d).max(e.date);
    }
    let mut versions: Vec<(&str, u64)> = newest.into_iter().collect();
    versions.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let versions: Vec<String> = versions.into_iter().take(max_versions).map(|(v, _)| v.to_string()).collect();
    let mut tests: BTreeMap<(TestKind, &str), Vec<&ResultEntry>> = BTreeMap::new();
    for e in &mine {
        tests.entry((e.kind, e.test.as_str())).or_default().push(e);
    }
    let rows = tests
        .into_iter()
        .map(|((kind, test), es)| ResultMatrixRow {
            kind,
            test: test.to_string(),
            cells: versions
                .iter()
                .map(|v| {
                    let of: Vec<&&ResultEntry> = es.iter().filter(|e| &e.version == v).collect();
                    (!of.is_empty()).then(|| ResultCell {
                        runs: of.len() as u32,
                        passed: of.iter().filter(|e| e.ok).count() as u32,
                        best: best_of(&of.iter().map(|e| **e).collect::<Vec<&ResultEntry>>()),
                        last_ok: of.iter().max_by_key(|e| e.date).is_some_and(|e| e.ok),
                    })
                })
                .collect(),
        })
        .collect();
    let label = mine.iter().max_by_key(|e| e.date).map(|e| e.label.clone()).unwrap_or_else(|| bot.to_string());
    ResultMatrix { bot: bot.to_string(), label, versions, rows }
}

/// A bot in one version in the speedrun highscores: its best tick for every room level, from all its runs. A run
/// that did not get to its goal counts with the levels it reached.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LevelRow {
    pub bot: Option<String>,
    pub label: String,
    pub version: String,
    pub levels: Vec<Split>,
    pub runs: u32,
    /// Unix seconds of its newest run.
    pub last: u64,
    /// The speedrun mod it played with; runs with another one are a row of their own.
    pub speedrun_mod: Option<String>,
}

/// The speedrun highscores out of a test's reports: the highest level reached first, then the fewest ticks to it.
pub fn levels(reports: &[Report]) -> Vec<LevelRow> {
    let mut rows: Vec<LevelRow> = Vec::new();
    for r in reports {
        let e = entry_of(r);
        let speedrun_mod = r.mods.iter().find(|m| crate::mods::is_speedrun(m)).cloned();
        for run in r.runs.iter().filter(|x| !x.splits.is_empty()) {
            let same = |x: &LevelRow| x.bot == e.bot && x.label == e.label && x.version == e.version && x.speedrun_mod == speedrun_mod;
            let i = rows.iter().position(same).unwrap_or_else(|| {
                rows.push(LevelRow { bot: e.bot.clone(), label: e.label.clone(), version: e.version.clone(), levels: vec![], runs: 0, last: 0, speedrun_mod: speedrun_mod.clone() });
                rows.len() - 1
            });
            let row = &mut rows[i];
            row.runs += 1;
            row.last = row.last.max(r.started);
            for s in &run.splits {
                match row.levels.iter_mut().find(|l| l.rcl == s.rcl) {
                    // The whole split: what is told of a level belongs to the run that was fastest to it.
                    Some(l) if s.tick < l.tick => *l = *s,
                    Some(_) => {}
                    None => row.levels.push(*s),
                }
            }
            row.levels.sort_by_key(|l| l.rcl);
        }
    }
    rows.sort_by_key(|r| r.levels.last().map(|l| (std::cmp::Reverse(l.rcl), l.tick)));
    rows
}

/// A bot that has results.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct BotSeen {
    pub bot: String,
    pub label: String,
    pub results: u32,
    /// Unix seconds of its newest result.
    pub last: u64,
}

/// The bots with results, the most recently tested first.
pub fn bots(entries: &[ResultEntry]) -> Vec<BotSeen> {
    let mut seen: BTreeMap<&str, BotSeen> = BTreeMap::new();
    for e in entries {
        let Some(b) = e.bot.as_deref() else { continue };
        let s = seen.entry(b).or_insert_with(|| BotSeen { bot: b.to_string(), label: e.label.clone(), results: 0, last: 0 });
        s.results += 1;
        if e.date >= s.last {
            s.last = e.date;
            s.label = e.label.clone();
        }
    }
    let mut all: Vec<BotSeen> = seen.into_values().collect();
    all.sort_by(|a, b| b.last.cmp(&a.last).then(a.bot.cmp(&b.bot)));
    all
}

// ---- Elo over all duels ----

/// One run of a duel between two bots.
#[derive(Debug, Clone, PartialEq)]
pub struct Game {
    pub date: u64,
    /// Key (`mine:<name>` / `bot:<id>`), name and version of A and B.
    pub a: (String, String, String),
    pub b: (String, String, String),
    /// A's points: 1 won, 0.5 drawn, 0 lost.
    pub score: f64,
}

/// A bot in the ranking of all duels.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct EloRow {
    pub bot: String,
    pub label: String,
    /// The version of its last duel; the rating is the bot's, over all its versions.
    pub version: String,
    pub rating: f64,
    /// What its last duel (all runs of it) changed.
    pub change: f64,
    pub won: u32,
    pub lost: u32,
    pub drawn: u32,
    /// Unix seconds of its last duel.
    pub last: u64,
}

/// Every bot starts here; a run moves at most `ELO_K` points from one to the other.
const ELO_START: f64 = 1500.0;
const ELO_K: f64 = 32.0;

/// The ranking out of the runs, oldest first: whoever beats a higher rated bot gains more.
pub fn elo(mut games: Vec<Game>) -> Vec<EloRow> {
    games.sort_by_key(|g| g.date);
    let mut rows: Vec<EloRow> = Vec::new();
    // A bot against itself (two versions) says nothing about it against others.
    for g in games.iter().filter(|g| g.a.0 != g.b.0) {
        let [a, b] = [&g.a, &g.b].map(|side| {
            let i = rows.iter().position(|r| r.bot == side.0).unwrap_or_else(|| {
                rows.push(EloRow { bot: side.0.clone(), label: String::new(), version: String::new(), rating: ELO_START, change: 0.0, won: 0, lost: 0, drawn: 0, last: 0 });
                rows.len() - 1
            });
            (rows[i].label, rows[i].version) = (side.1.clone(), side.2.clone());
            i
        });
        let expected = 1.0 / (1.0 + 10f64.powf((rows[b].rating - rows[a].rating) / 400.0));
        let gain = ELO_K * (g.score - expected);
        for (i, gain, score) in [(a, gain, g.score), (b, -gain, 1.0 - g.score)] {
            let r = &mut rows[i];
            if r.last != g.date {
                (r.last, r.change) = (g.date, 0.0);
            }
            r.rating += gain;
            r.change += gain;
            *(if score > 0.5 { &mut r.won } else if score < 0.5 { &mut r.lost } else { &mut r.drawn }) += 1;
        }
    }
    rows.sort_by(|x, y| y.rating.total_cmp(&x.rating).then(y.last.cmp(&x.last)));
    rows
}

fn points(winner: Option<&str>) -> f64 {
    match winner {
        Some("a") => 1.0,
        Some(_) => 0.0,
        None => 0.5,
    }
}

/// The runs of a duel's report that were played to the end: no errors, not stopped.
fn games_of(r: &Report) -> Vec<Game> {
    let (Some(_), Some(a), Some(b)) = (&r.duel, &r.played, &r.opponent) else { return vec![] };
    let side = |p: &scenario::Played| (p.key.clone(), p.label.clone(), p.version.clone());
    let played = r.runs.iter().filter(|x| x.error.is_none() && !(x.winner.is_none() && x.ended_by == scenario::STOPPED));
    played.map(|x| Game { date: r.started, a: side(a), b: side(b), score: points(x.winner.as_deref()) }).collect()
}

/// The runs of a duel of before duels were scenarios.
fn games_of_old(d: &DuelResult) -> Vec<Game> {
    let side = |s: &duel::Side| s.key().map(|k| (k, s.label.clone(), s.version.clone()));
    let (Some(a), Some(b)) = (side(&d.a), side(&d.b)) else { return vec![] };
    d.runs.iter().filter(|x| x.error.is_none()).map(|x| Game { date: d.date, a: a.clone(), b: b.clone(), score: points(x.winner.as_deref()) }).collect()
}

/// The ranking over all duels, whatever their rules.
pub fn duel_ranking(extra: &[std::path::PathBuf]) -> Vec<EloRow> {
    let duels = tests(extra).into_iter().filter(|t| t.kind == TestKind::Duel);
    elo(duels
        .flat_map(|t| {
            let mut g: Vec<Game> = scenario::load_reports(&t.name).iter().flat_map(games_of).collect();
            g.extend(duel::results(&t.name).iter().flat_map(games_of_old));
            g
        })
        .collect())
}

// ---- reading what is stored ----

/// The tests: the scenarios (yours, those in `extra` folders and the shipped ones), with how many results each has.
pub fn tests(extra: &[std::path::PathBuf]) -> Vec<TestInfo> {
    let mut out: Vec<TestInfo> = Vec::new();
    for l in scenario::list(extra) {
        if let Ok(s) = l.scenario {
            if out.iter().any(|t| t.name == s.name) {
                continue;
            }
            out.push(info(&s));
        }
    }
    out
}

fn result_count(name: &str) -> u32 {
    (scenario::load_reports(name).len() + benchmark::highscores(name).len() + duel::results(name).len()) as u32
}

fn info(s: &Scenario) -> TestInfo {
    let results = result_count(&s.name);
    TestInfo { kind: kind_of(s.place, s.duel), with_bot: scenario::needs_bot(s), name: s.name.clone(), about: s.about.clone(), results }
}

/// The results of one test: its reports, and what benchmarks and duels of the same name kept before they were
/// scenarios.
pub fn of_test(name: &str) -> Vec<ResultEntry> {
    let mut out: Vec<ResultEntry> = scenario::load_reports(name).iter().flat_map(from_report).collect();
    out.extend(benchmark::highscores(name).iter().map(from_score));
    out.extend(duel::results(name).iter().flat_map(from_duel));
    out
}

/// All results of all tests.
pub fn all(extra: &[std::path::PathBuf]) -> Vec<ResultEntry> {
    tests(extra).iter().flat_map(|t| of_test(&t.name)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(test: &str, bot: Option<&str>, version: &str, date: u64, ok: bool, value: Option<f64>) -> ResultEntry {
        ResultEntry {
            kind: TestKind::Scenario,
            test: test.into(),
            bot: bot.map(String::from),
            label: bot.map(|b| b.trim_start_matches("mine:").to_string()).unwrap_or_else(|| "test code".into()),
            version: version.into(),
            date,
            ok,
            value,
            better: Better::Lower,
            note: String::new(),
        }
    }

    #[test]
    fn board_ranks_by_pass_rate_then_value() {
        let b = board(vec![
            e("s", Some("mine:a"), "v1", 1, false, None),
            e("s", Some("mine:a"), "v1", 2, true, Some(90.0)),
            e("s", Some("mine:a"), "v2", 3, true, Some(80.0)),
            e("s", Some("mine:b"), "x", 4, true, Some(50.0)),
            e("s", Some("mine:b"), "x", 5, true, Some(70.0)),
        ]);
        let order: Vec<(&str, &str)> = b.rows.iter().map(|r| (r.label.as_str(), r.version.as_str())).collect();
        assert_eq!(order, [("b", "x"), ("a", "v2"), ("a", "v1")]);
        assert_eq!(b.rows[0].best, Some(50.0));
        assert_eq!((b.rows[2].runs, b.rows[2].passed), (2, 1));
        assert_eq!(b.history.first().unwrap().date, 5);
    }

    #[test]
    fn elo_over_duels() {
        let side = |k: &str, v: &str| (format!("mine:{k}"), k.to_string(), v.to_string());
        let g = |date, a: &str, b: &str, score| Game { date, a: side(a, "v1"), b: side(b, "v1"), score };
        assert!(elo(vec![]).is_empty());
        // Even bots: the winner takes half of K.
        let r = elo(vec![g(1, "a", "b", 1.0)]);
        assert_eq!(r.iter().map(|x| (x.label.as_str(), x.rating, x.won, x.lost)).collect::<Vec<_>>(), [("a", 1516.0, 1, 0), ("b", 1484.0, 0, 1)]);
        // In order of date, not of the list; a draw against a stronger one gains; nothing is lost on the whole.
        let r = elo(vec![g(3, "c", "a", 0.5), g(1, "a", "b", 1.0), g(2, "a", "b", 1.0), g(2, "a", "b", 1.0)]);
        assert_eq!(r.iter().map(|x| x.label.as_str()).collect::<Vec<_>>(), ["a", "c", "b"]);
        assert!(r[1].rating > 1500.0 && (r[1].change - (r[1].rating - 1500.0)).abs() < 1e-9 && r[1].drawn == 1);
        assert!((r.iter().map(|x| x.rating).sum::<f64>() - 4500.0).abs() < 1e-9);
        // The change is that of the whole last duel (two runs here).
        assert!((r[2].change + 14.53 + 13.21).abs() < 0.02, "{}", r[2].change);
        // Two versions of one bot do not rate it.
        assert!(elo(vec![g(1, "a", "a", 1.0)]).is_empty());
    }

    #[test]
    fn games_of_a_duel() {
        let run = |winner: Option<&str>, ended_by: &str, error: Option<&str>| serde_json::json!({ "rooms": [], "ok": false, "ticks": 1, "ended_by": ended_by, "value": null, "winner": winner, "seconds": 0, "error": error });
        let r: Report = serde_json::from_value(serde_json::json!({
            "scenario": "duel-near", "file": "", "profile": "bench", "started": 7, "git": null, "ticks_run": 0, "seconds": 0, "ended_by": "", "ok": false,
            "checks": [], "samples": [], "events": [], "error": null, "place": "bench", "duel": { "a": 1, "b": 1, "draws": 1 },
            "played": { "key": "mine:a", "label": "a", "version": "1" }, "opponent": { "key": "bot:b", "label": "b", "version": "2" },
            "runs": [run(Some("a"), "duel: GCL", None), run(Some("b"), "duel: GCL", None), run(None, "duel: equal GCL", None), run(None, "stopped by you", None), run(None, "error", Some("x"))],
        }))
        .unwrap();
        assert_eq!(games_of(&r).iter().map(|g| g.score).collect::<Vec<_>>(), [1.0, 0.0, 0.5]);
    }

    #[test]
    fn a_best_tick_for_every_level() {
        let report = |version: &str, started: u64, mods: &[&str], splits: &[(u8, u64)]| -> Report {
            serde_json::from_value(serde_json::json!({
                "scenario": "speedrun", "file": "", "profile": "bench", "started": started, "git": null, "ticks_run": 0, "seconds": 0, "ended_by": "", "ok": false,
                "checks": [], "samples": [], "events": [], "error": null, "place": "bench", "mods": mods,
                "played": { "key": "mine:a", "label": "a", "version": version },
                "runs": [{ "rooms": [], "ok": false, "ticks": 0, "ended_by": "", "value": null, "winner": null, "seconds": 0, "error": null,
                    "splits": splits.iter().map(|(r, t)| serde_json::json!({ "rcl": r, "tick": t })).collect::<Vec<_>>() }],
            }))
            .unwrap()
        };
        let m = crate::mods::SPEEDRUN;
        let l = levels(&[
            report("v1", 1, &[m], &[(2, 400), (3, 5000)]),
            report("v1", 2, &[m], &[(2, 500), (3, 4000), (4, 9000)]),
            report("v2", 3, &[m], &[(2, 300), (3, 3000)]),
            report("v2", 4, &[m], &[]),
            report("v2", 5, &["screepsmod-server-speedrun"], &[(2, 200)]),
        ]);
        let ticks = |i: usize| l[i].levels.iter().map(|s| (s.rcl, s.tick)).collect::<Vec<_>>();
        assert_eq!(l.len(), 3);
        assert_eq!((l[0].version.as_str(), l[0].runs, l[0].last, ticks(0)), ("v1", 2, 2, vec![(2, 400), (3, 4000), (4, 9000)]));
        assert_eq!((l[1].version.as_str(), l[1].runs, ticks(1)), ("v2", 1, vec![(2, 300), (3, 3000)]));
        assert_eq!(l[2].speedrun_mod.as_deref(), Some("screepsmod-server-speedrun"));
    }

    #[test]
    fn matrix_over_versions() {
        let all = vec![
            e("smoke", Some("mine:a"), "v1", 1, false, None),
            e("smoke", Some("mine:a"), "v2", 5, true, None),
            e("raid", Some("mine:a"), "v2", 6, true, Some(300.0)),
            e("smoke", Some("mine:b"), "z", 7, true, None),
            e("old", Some("mine:a"), "v0", 0, true, None),
        ];
        let m = matrix(&all, "mine:a", 2);
        assert_eq!(m.versions, ["v2", "v1"]);
        let names: Vec<&str> = m.rows.iter().map(|r| r.test.as_str()).collect();
        assert_eq!(names, ["old", "raid", "smoke"]);
        // "old" only ran with v0, which is not among the two newest versions.
        assert_eq!(m.rows[0].cells, [None, None]);
        assert_eq!(m.rows[1].cells[0].as_ref().unwrap().best, Some(300.0));
        let smoke = &m.rows[2].cells;
        assert!(smoke[0].as_ref().unwrap().last_ok && !smoke[1].as_ref().unwrap().last_ok);
        let seen = bots(&all);
        assert_eq!(seen.iter().map(|s| s.bot.as_str()).collect::<Vec<_>>(), ["mine:b", "mine:a"]);
        assert_eq!(seen[1].results, 4);
    }

    #[test]
    fn reports_and_scores_as_entries() {
        let text = r#"{"scenario":"s","file":"f","profile":"p","started":9,"git":null,"bot":"mybot abc1234","ticks_run":40,
            "seconds":3,"ended_by":"stop: done","ok":true,"checks":[],"samples":[],"events":[],"error":null}"#;
        let old: Report = serde_json::from_str(text).unwrap();
        let x = from_report(&old).remove(0);
        assert_eq!((x.bot.as_deref(), x.label.as_str(), x.version.as_str(), x.value), (None, "mybot", "abc1234", Some(40.0)));
        let mut new = old.clone();
        new.played = Some(scenario::Played { key: "mine:mybot".into(), label: "mybot".into(), version: "def".into() });
        new.ended_by = "ticks".into();
        let y = from_report(&new).remove(0);
        assert_eq!((y.bot.as_deref(), y.value), (Some("mine:mybot"), None));
        // A duel as a scenario: one result per bot.
        let mut duel_report = new.clone();
        duel_report.place = Place::Bench;
        duel_report.runs = vec![];
        duel_report.duel = Some(scenario::DuelScore { a: 1, b: 2, draws: 0 });
        duel_report.opponent = Some(scenario::Played { key: "bot:tooangel".into(), label: "TooAngel".into(), version: "1.5".into() });
        let two = from_report(&duel_report);
        assert_eq!(two.len(), 2);
        assert_eq!((two[0].kind, two[0].ok, two[0].note.as_str()), (TestKind::Duel, false, "lost 1–2 against TooAngel 1.5"));
        assert_eq!((two[1].bot.as_deref(), two[1].ok, two[1].note.as_str()), (Some("bot:tooangel"), true, "won 2–1 against mybot def"));
        // A benchmark as a scenario: its value is the median the report keeps.
        let mut bench = new.clone();
        bench.place = Place::Bench;
        bench.runs = vec![scenario::RunOutcome { rooms: vec![], ok: true, ticks: 10, ended_by: "stop: RCL".into(), value: Some(10.0), winner: None, seconds: 1, error: None, splits: vec![] }];
        bench.value = Some(4200.0);
        let b = from_report(&bench).remove(0);
        assert_eq!((b.kind, b.value), (TestKind::Benchmark, Some(4200.0)));
        let score: Score = serde_json::from_value(serde_json::json!({
            "benchmark": "rcl4", "contender": { "kind": "bot", "id": "tooangel" }, "label": "TooAngel", "version": "1.2",
            "room": "W1N1", "target_rcl": 4, "median": 4000, "date": 3, "tick_duration": null,
            "runs": [{ "ticks_to": { "4": 4000 }, "reached": true, "ticks_run": 4000, "seconds": 9, "error": null }]
        }))
        .unwrap();
        let d = DuelResult {
            duel: "duel-near".into(),
            a: duel::Side { contender: Contender::Mine("mybot".into()), label: "mybot".into(), version: "abc".into() },
            b: duel::Side { contender: Contender::Bot("tooangel".into()), label: "TooAngel".into(), version: "1.5".into() },
            runs: vec![],
            wins_a: 2,
            wins_b: 1,
            draws: 1,
            date: 5,
            tick_duration: None,
        };
        let [da, db] = from_duel(&d);
        assert_eq!((da.bot.as_deref(), da.ok, da.note.as_str()), (Some("mine:mybot"), true, "won 2–1 (1 drawn) against TooAngel 1.5"));
        assert_eq!((db.bot.as_deref(), db.ok, db.note.as_str()), (Some("bot:tooangel"), false, "lost 1–2 (1 drawn) against mybot abc"));
        let z = from_score(&score);
        assert_eq!((z.bot.as_deref(), z.ok, z.value, z.note.as_str()), (Some("bot:tooangel"), true, Some(4000.0), "1/1 runs reached RCL 4"));
    }
}
