//! Scenarios, benchmarks and duels: running them, their reports and results.

use std::{path::PathBuf, process::ExitCode};

use anyhow::{bail, Result};
use stillsuit_core::{
    paths,
    profile::{Profile, Profiles},
    scenario,
    secrets::Keyring,
};

use crate::{ago, args::ScenarioCmd};

pub fn scenario_dirs() -> Vec<PathBuf> {
    vec![PathBuf::from("scenarios")]
}

/// A path, or the name of a scenario in the known folders.
pub fn find_scenario(arg: &str) -> Result<PathBuf> {
    let p = PathBuf::from(arg);
    if p.is_file() {
        return Ok(p);
    }
    scenario::list(&scenario_dirs())
        .into_iter()
        .find(|l| l.scenario.as_ref().map(|s| s.name == arg).unwrap_or(false) || l.path.file_stem().is_some_and(|f| f == arg))
        .map(|l| l.path)
        .ok_or_else(|| anyhow::anyhow!("no scenario {arg:?} (try `stillsuit scenario list`)"))
}

pub fn value_text(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

pub fn results_cmd(bot: Option<String>, test: Option<String>) -> Result<ExitCode> {
    use stillsuit_core::results;
    let extra = scenario_dirs();
    let ticks = |v: Option<f64>| v.map(num).unwrap_or_default();
    if let Some(b) = bot {
        let key = stillsuit_core::mybots::BotRef::parse(&b)?.key();
        let m = results::matrix(&results::all(&extra), &key, 6);
        if m.rows.is_empty() {
            println!("No results for {key}.");
            return Ok(ExitCode::SUCCESS);
        }
        println!("{} ({key})", m.label);
        print!("{:28}", "");
        for v in &m.versions {
            print!(" {v:>14}");
        }
        println!();
        for r in &m.rows {
            print!("{:28}", format!("{} ({:?})", r.test, r.kind).to_lowercase());
            for c in &r.cells {
                let text = match c {
                    None => "—".to_string(),
                    Some(c) => {
                        let rate = if c.runs == 1 { (if c.passed == 1 { "PASS" } else { "FAIL" }).to_string() } else { format!("{}/{}", c.passed, c.runs) };
                        c.best.map(|b| format!("{rate} {}", num(b))).unwrap_or(rate)
                    }
                };
                print!(" {text:>14}");
            }
            println!();
        }
    } else if let Some(name) = test {
        let found = results::tests(&extra).into_iter().find(|t| t.name == name).ok_or_else(|| anyhow::anyhow!("no scenario {name}"))?;
        let b = results::board(results::of_test(&found.name));
        println!("{} ({:?}): {}", found.name, found.kind, found.about);
        let levels = results::levels(&scenario::load_reports(&found.name));
        if !levels.is_empty() {
            println!("ticks to each room level:");
            println!("     {:20} {:12} {}", "", "", (2..=8).map(|r| format!("{:>9}", format!("RCL {r}"))).collect::<String>());
            for (i, r) in levels.iter().enumerate() {
                let cells = (2..=8).map(|rcl| format!("{:>9}", r.levels.iter().find(|l| l.rcl == rcl).map(|l| l.tick.to_string()).unwrap_or("—".into()))).collect::<String>();
                println!("{:>3}. {:20} {:12} {cells}", i + 1, r.label, r.version);
            }
            println!();
        }
        for (i, r) in b.rows.iter().enumerate() {
            println!("{:>3}. {:20} {:12} {:>3}/{:<3} {:>12}  {}", i + 1, r.label, r.version, r.passed, r.runs, ticks(r.best), ago(r.last.date));
        }
        if !b.history.is_empty() {
            println!("\nhistory:");
        }
        for e in b.history.iter().take(20) {
            println!("  {:12} {:20} {:12} {} {:>12}  {}", ago(e.date), e.label, e.version, if e.ok { "PASS" } else { "FAIL" }, ticks(e.value), e.note);
        }
    } else {
        let all = results::all(&extra);
        println!("bots:");
        for b in results::bots(&all) {
            println!("  {:24} {:20} {:>4} results, last {}", b.bot, b.label, b.results, ago(b.last));
        }
        let ranking = results::duel_ranking(&extra);
        if !ranking.is_empty() {
            println!("duels (Elo):");
        }
        for (i, r) in ranking.iter().enumerate() {
            println!("  {:>3}. {:20} {:12} {:>5.0} ({:+.0})  won {}, lost {}, drawn {}, last {}", i + 1, r.label, r.version, r.rating, r.change, r.won, r.lost, r.drawn, ago(r.last));
        }
        println!("tests:");
        for t in results::tests(&extra) {
            println!("  {:24} {:10} {:>4} results", t.name, format!("{:?}", t.kind).to_lowercase(), t.results);
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// A scenario's runs, oldest first; with `bot`, only that bot's.
pub fn runs_of(name: &str, bot: Option<&str>) -> Result<Vec<scenario::Report>> {
    Ok(match bot {
        Some(b) => scenario::reports_of(name, &stillsuit_core::mybots::BotRef::parse(b)?.key()),
        None => scenario::load_reports(name),
    })
}

/// A value without needless decimals.
pub fn num(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 { format!("{}", v as i64) } else { format!("{v:.2}") }
}

pub fn print_report(r: &scenario::Report) {
    let commit = r.git.as_ref().map(|g| format!("{}{} {}", g.commit, if g.dirty { "+" } else { "" }, g.subject)).unwrap_or_else(|| "no git".into());
    println!("{} {}  (started {}, {} ticks in {} s, ended by {})", if r.ok { "PASS" } else { "FAIL" }, r.scenario, ago(r.started), r.ticks_run, r.seconds, r.ended_by);
    println!("  code: {commit}");
    if let Some(p) = &r.played {
        println!("  played by: {} {} ({})", p.label, p.version, p.key);
    } else if let Some(b) = &r.bot {
        println!("  played by: {b}");
    }
    if let Some(o) = &r.opponent {
        println!("  against: {} {} ({})", o.label, o.version, o.key);
    }
    if r.runs.len() > 1 || r.duel.is_some() {
        for (i, run) in r.runs.iter().enumerate() {
            let how = match (run.error.as_deref(), run.winner.as_deref()) {
                (Some(e), _) => format!("error: {e}"),
                (_, Some(w)) => format!("{} won", w.to_uppercase()),
                _ if r.duel.is_some() => "draw".into(),
                _ => (if run.ok { "passed" } else { "failed" }).into(),
            };
            println!("  run {}: {how} ({}, {} ticks{}) in {}", i + 1, run.ended_by, run.ticks, run.value.map(|v| format!(", value {}", num(v))).unwrap_or_default(), run.rooms.join(", "));
        }
    }
    for run in r.runs.iter().filter(|x| !x.splits.is_empty()) {
        for s in &run.splits {
            let stats = s.stats.map(|x| format!("  (extensions {}, spawn use {:.0} %, CPU/tick {:.1}, code errors {})", x.extensions, x.spawn_use * 100.0, x.cpu, x.errors)).unwrap_or_default();
            println!("  RCL {} at {}{stats}", s.rcl, s.tick);
        }
    }
    for (what, value) in &r.filled {
        println!("  {}: {}", stillsuit_core::placeholders::about(what), if value.is_empty() { "—" } else { value });
    }
    if !r.mods.is_empty() {
        println!("  server mods: {}", r.mods.join(", "));
    }
    if let Some(v) = r.value {
        println!("  value: {} ({} is better)", num(v), if r.better == scenario::Better::Lower { "lower" } else { "higher" });
    }
    for c in &r.checks {
        println!("  {} {:24} {:>10}   expected {}", if c.ok { "✔" } else { "✘" }, c.name, value_text(&c.value), c.expect);
    }
    if let Some(e) = &r.error {
        println!("  error: {e}");
    }
    if let Some(s) = &r.restored {
        println!("  world put back to snapshot {s}");
    }
    let errors: Vec<_> = r.events.iter().filter(|e| e.kind == "error").collect();
    if !errors.is_empty() {
        println!("  {} code errors, first at tick {}: {}", errors.len(), errors[0].tick, errors[0].text.lines().next().unwrap_or(""));
    }
}

pub async fn scenario_cmd(action: ScenarioCmd) -> Result<ExitCode> {
    match action {
        ScenarioCmd::List => {
            for l in scenario::list(&scenario_dirs()) {
                let path = if l.shipped { "(shipped with STILLSUIT)".to_string() } else { l.path.display().to_string() };
                match l.scenario {
                    Ok(s) => {
                        let last = scenario::load_reports(&s.name).pop().map(|r| format!("last: {} {}", if r.ok { "PASS" } else { "FAIL" }, ago(r.started))).unwrap_or_default();
                        println!("{:18} {:50} {last}\n{:18} {path}", s.name, s.about, "");
                    }
                    Err(e) => println!("{path:18} invalid: {e}"),
                }
            }
        }
        ScenarioCmd::World => {
            for r in stillsuit_core::speedrun::board().await? {
                println!("{:>3}  {:24} {:>6} ticks  {}", r.place, r.player, r.ticks, r.date.unwrap_or_default());
            }
            println!("{}", stillsuit_core::speedrun::BOARD_PAGE);
        }
        ScenarioCmd::Init => {
            let written = scenario::init_examples()?;
            for p in &written {
                println!("wrote {}", p.display());
            }
            if written.is_empty() {
                println!("examples already there: {}", paths::config_dir().join("scenarios").display());
            }
        }
        ScenarioCmd::Run { scenario: arg, profile, bot, opponent, restore, keep_world, speedrun_mod, goal, set } => {
            let bot = bot.map(|b| stillsuit_core::mybots::BotRef::parse(&b)).transpose()?;
            let opponent = opponent.map(|b| stillsuit_core::mybots::BotRef::parse(&b)).transpose()?;
            let path = find_scenario(&arg)?;
            let profiles = Profiles::load()?;
            let s = scenario::Scenario::load(&path)?;
            let (name, p) = if s.place == scenario::Place::Bench {
                // On the benchmark server; no profile of yours is used.
                ("bench".to_string(), profiles.resolve(profile.as_deref()).map(|(_, p)| p.clone()).unwrap_or_else(|_| Profile::local_default()))
            } else {
                let (n, p) = profiles.resolve(profile.as_deref())?;
                (n.to_string(), p.clone())
            };
            println!("scenario {} on {name}: {}", s.name, s.about);
            let mut answers = std::collections::BTreeMap::new();
            for a in &set {
                let (k, v) = a.split_once('=').ok_or_else(|| anyhow::anyhow!("--set {a:?}: NAME=VALUE"))?;
                answers.insert(k.trim().to_string(), v.to_string());
            }
            let before = stillsuit_core::placeholders::answers(&s);
            if std::io::IsTerminal::is_terminal(&std::io::stdin()) {
                for a in s.asks.iter().filter(|a| !answers.contains_key(&a.name)).collect::<Vec<_>>() {
                    eprint!("{} [{}] ", a.question, before[&a.name]);
                    let mut line = String::new();
                    std::io::stdin().read_line(&mut line)?;
                    if !line.trim().is_empty() {
                        answers.insert(a.name.clone(), line.trim().to_string());
                    }
                }
            }
            // Ctrl+C ends the run and keeps what it reached; a second one ends the program.
            tokio::spawn(async {
                let _ = tokio::signal::ctrl_c().await;
                println!("  stopping (Ctrl+C again: at once)…");
                scenario::stop();
                let _ = tokio::signal::ctrl_c().await;
                // Not in the middle of a pause: the server would stand still.
                stillsuit_core::pause::release_held();
                std::process::exit(130);
            });
            let r = scenario::run(&path, &name, &p, bot, opponent, (restore || keep_world).then_some(restore), scenario::BenchOptions { speedrun_mod, goal }, &answers, std::sync::Arc::new(Keyring), |line| println!("  {line}")).await?;
            println!();
            print_report(&r);
            return Ok(if r.ok { ExitCode::SUCCESS } else { ExitCode::FAILURE });
        }
        ScenarioCmd::Report { scenario: name, bot } => {
            let r = runs_of(&name, bot.as_deref())?.pop().ok_or_else(|| anyhow::anyhow!("no reports for {name}"))?;
            print_report(&r);
        }
        ScenarioCmd::Compare { scenario: name, bot } => {
            let reports = runs_of(&name, bot.as_deref())?;
            let [.., a, b] = reports.as_slice() else { bail!("{name} needs at least two runs to compare") };
            let col = |r: &scenario::Report| r.played.as_ref().map(|p| format!("{} {}", p.label, p.version)).or_else(|| r.git.as_ref().map(|g| format!("{}{}", g.commit, if g.dirty { "+" } else { "" }))).or_else(|| r.bot.clone()).unwrap_or_else(|| ago(r.started));
            println!("{:26} {:>18} {:>18}", name, col(a), col(b));
            println!("{:26} {:>18} {:>18}", "result", if a.ok { "PASS" } else { "FAIL" }, if b.ok { "PASS" } else { "FAIL" });
            println!("{:26} {:>18} {:>18}", "ticks", a.ticks_run, b.ticks_run);
            println!("{:26} {:>18} {:>18}", "ended by", a.ended_by, b.ended_by);
            for c in &a.checks {
                let other = b.checks.iter().find(|x| x.name == c.name);
                let fmt = |x: &scenario::CheckResult| format!("{} {}", value_text(&x.value), if x.ok { "✔" } else { "✘" });
                println!("{:26} {:>18} {:>18}", c.name, fmt(c), other.map(fmt).unwrap_or_else(|| "—".into()));
            }
            let errs = |r: &scenario::Report| r.events.iter().filter(|e| e.kind == "error").count();
            println!("{:26} {:>18} {:>18}", "(error events)", errs(a), errs(b));
        }
    }
    Ok(ExitCode::SUCCESS)
}
