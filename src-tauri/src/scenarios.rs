//! Scenarios in the app: list, run one at a time with live log lines, show and compare reports.

use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

use serde::Serialize;
use stillsuit_core::{
    profile::Profiles,
    scenario::{self, Report},
    secrets::Keyring,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Mutex;

#[derive(Default)]
pub struct ScenarioRunner {
    running: Mutex<Option<String>>,
}

#[derive(Serialize, specta::Type)]
pub struct ScenarioItem {
    pub name: String,
    pub about: String,
    pub path: String,
    pub ticks: u64,
    /// A bot plays (your player, or players with `code = "@profile"`): the run needs one picked.
    pub needs_bot: bool,
    /// In the world, a benchmark (on the benchmark server, a measured value) or a duel (needs a second bot).
    pub kind: stillsuit_core::results::TestKind,
    /// How often it runs (bench).
    pub runs: u8,
    /// Where it plays: the rooms it names. On the bench the rooms chosen for `@room1..` at the first run, or the
    /// placeholders before that (`rooms_chosen` false).
    pub rooms: Vec<String>,
    pub rooms_chosen: bool,
    /// Uploads that bot as your player's code first.
    pub deploy: bool,
    /// Puts the world back after a run (`restore = true`), unless the run says otherwise.
    pub restore: bool,
    /// In your own folder (the app may change it).
    pub editable: bool,
    /// One of the examples shipped with STILLSUIT (read only; one of yours with its name replaces it).
    pub shipped: bool,
    /// The server mods it asks for on the benchmark server (none: whatever the server has).
    pub mods: Option<Vec<String>>,
    /// By the rules of the community's speedruns, and comparable with the ranking on speedrun.com (room W7N3).
    pub speedrun: bool,
    pub ranked: bool,
    /// The room level a speedrun runs to; another one can be picked for a run.
    pub goal: Option<u8>,
    /// What it asks at Run, each with the answer of the run before (or its default).
    pub asks: Vec<ScenarioAsk>,
    pub error: Option<String>,
    pub last: Option<Report>,
}

#[derive(Serialize, specta::Type)]
pub struct ScenarioAsk {
    pub name: String,
    pub question: String,
    pub value: String,
    pub optional: bool,
}

fn asks_of(s: &scenario::Scenario) -> Vec<ScenarioAsk> {
    let mut before = stillsuit_core::placeholders::answers(s);
    s.asks.iter().map(|a| ScenarioAsk { value: before.remove(&a.name).unwrap_or_default(), name: a.name.clone(), question: a.question.clone(), optional: a.optional }).collect()
}

#[derive(Clone, Serialize, specta::Type)]
struct LogLine {
    scenario: String,
    line: String,
}

fn is_own(path: &std::path::Path) -> bool {
    let own = scenario::own_dir();
    let own = own.canonicalize().unwrap_or(own);
    path.canonicalize().map(|p| p.parent() == Some(own.as_path())).unwrap_or(false)
}

/// The listed scenarios; `bot` (`mine:<name>` / `bot:<id>`): `last` is that bot's last run where a bot plays.
fn items(bot: Option<&str>) -> Vec<ScenarioItem> {
    let mut seen = std::collections::HashSet::new();
    scenario::list(&[])
        .into_iter()
        .filter_map(|l| {
            let path_text = l.path.canonicalize().unwrap_or(l.path.clone()).display().to_string();
            let editable = is_own(&l.path);
            match l.scenario {
                Ok(s) => seen.insert(s.name.clone()).then(|| ScenarioItem {
                    needs_bot: scenario::needs_bot(&s),
                    kind: stillsuit_core::results::kind_of(s.place, s.duel),
                    runs: s.runs,
                    rooms_chosen: s.place != scenario::Place::Bench || stillsuit_core::bench_run::kept_rooms(&s.name).is_some(),
                    rooms: match s.place {
                        scenario::Place::Bench => stillsuit_core::bench_run::kept_rooms(&s.name).unwrap_or_else(|| scenario::rooms_of(&s)),
                        scenario::Place::World => scenario::rooms_of(&s),
                    },
                    editable,
                    shipped: l.shipped,
                    last: match bot {
                        Some(b) if scenario::needs_bot(&s) => scenario::reports_of(&s.name, b).pop(),
                        _ => scenario::load_reports(&s.name).pop(),
                    },
                    ranked: s.speedrun && scenario::rooms_of(&s) == [stillsuit_core::speedrun::ROOM],
                    speedrun: s.speedrun,
                    goal: scenario::goal_of(&s),
                    asks: asks_of(&s),
                    mods: s.mods,
                    name: s.name,
                    about: s.about,
                    path: path_text,
                    ticks: s.ticks,
                    deploy: s.deploy,
                    restore: s.restore,
                    error: None,
                }),
                Err(e) => Some(ScenarioItem {
                    name: l.path.file_stem().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(),
                    about: String::new(),
                    path: path_text,
                    ticks: 0,
                    needs_bot: false,
                    kind: stillsuit_core::results::TestKind::Scenario,
                    runs: 1,
                    rooms: vec![],
                    rooms_chosen: false,
                    deploy: false,
                    restore: false,
                    editable,
                    shipped: l.shipped,
                    mods: None,
                    speedrun: false,
                    ranked: false,
                    goal: None,
                    asks: vec![],
                    error: Some(e.to_string()),
                    last: None,
                }),
            }
        })
        .collect()
}

#[tauri::command]

#[specta::specta]
pub fn scenario_list(bot: Option<String>) -> Vec<ScenarioItem> {
    items(bot.as_deref().filter(|b| !b.is_empty()))
}

#[tauri::command]

#[specta::specta]
/// The last ten runs of a scenario; with `bot`, only that bot's.
pub fn scenario_reports(name: String, bot: Option<String>) -> Vec<Report> {
    let mut r = match bot.filter(|b| !b.is_empty()) {
        Some(b) => scenario::reports_of(&name, &b),
        None => scenario::load_reports(&name),
    };
    let keep = r.len().saturating_sub(10);
    r.drain(..keep);
    r
}

#[tauri::command]

#[specta::specta]
pub async fn scenario_running(runner: State<'_, ScenarioRunner>) -> Result<Option<String>, String> {
    Ok(runner.running.lock().await.clone())
}

/// Ends the run going on; its report is kept, with what it reached.
#[tauri::command]
#[specta::specta]
pub fn scenario_stop() {
    scenario::stop();
}

/// Runs a listed scenario (the UI can only pick files from the list, not any path).
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
pub async fn scenario_run(
    app: AppHandle,
    runner: State<'_, ScenarioRunner>,
    path: String,
    profile: Option<String>,
    bot: Option<String>,
    opponent: Option<String>,
    restore: Option<bool>,
    speedrun_mod: Option<String>,
    goal: Option<u8>,
    answers: Option<BTreeMap<String, String>>,
) -> Result<Report, String> {
    let parse = |b: Option<String>| b.filter(|b| !b.is_empty()).map(|b| stillsuit_core::mybots::BotRef::parse(&b)).transpose().map_err(|e| e.to_string());
    let (bot, opponent) = (parse(bot)?, parse(opponent)?);
    let item = items(None).into_iter().find(|i| i.path == path).ok_or("unknown scenario file")?;
    if let Some(e) = item.error {
        return Err(e);
    }
    {
        let mut running = runner.running.lock().await;
        if let Some(other) = running.as_ref() {
            return Err(format!("scenario {other} is still running"));
        }
        *running = Some(item.name.clone());
    }
    let result = async {
        let profiles = Profiles::load().map_err(|e| e.to_string())?;
        // Bench scenarios run on the benchmark server; the profile is only needed in the world.
        let (name, p) = match profiles.resolve(profile.as_deref()) {
            Ok((n, p)) => (n.to_string(), p.clone()),
            Err(_) if item.kind != stillsuit_core::results::TestKind::Scenario => ("bench".to_string(), stillsuit_core::profile::Profile::local_default()),
            Err(e) => return Err(e.to_string()),
        };
        let emitter = app.clone();
        let scenario_name = item.name.clone();
        let on_bench = item.kind != stillsuit_core::results::TestKind::Scenario;
        scenario::run(&PathBuf::from(&path), &name, &p, bot, opponent, restore, scenario::BenchOptions { speedrun_mod, goal }, &answers.unwrap_or_default(), Arc::new(Keyring), move |line| {
            // The bot's player was just made (again): the old session is void, and the app shows the run as this player.
            if on_bench && line.starts_with("player ") && line.contains(": @profile ") {
                let app = emitter.clone();
                let room = line.split(" in ").nth(1).and_then(|r| r.split(',').next()).unwrap_or_default().to_string();
                tauri::async_runtime::spawn(async move {
                    app.state::<crate::AppState>().sessions.forget("bench").await;
                    let _ = app.emit("bench-player", room);
                });
            }
            let _ = emitter.emit("scenario-log", LogLine { scenario: scenario_name.clone(), line: line.to_string() });
        })
        .await
        .map_err(|e| e.to_string())
    }
    .await;
    *runner.running.lock().await = None;
    result
}

// ---- making and editing ----

use crate::{err, CmdResult as R};

/// A listed scenario file, or a file next to one (its test code); nothing else is read.
fn readable(path: &str) -> R<PathBuf> {
    let p = PathBuf::from(path).canonicalize().map_err(|e| format!("{path}: {e}"))?;
    let dirs: Vec<PathBuf> = [scenario::own_dir(), scenario::shipped_dir()].into_iter().filter_map(|d| d.canonicalize().ok()).collect();
    let ext_ok = p.extension().is_some_and(|e| e == "toml" || e == "js");
    if ext_ok && p.parent().is_some_and(|d| dirs.iter().any(|x| x == d)) {
        Ok(p)
    } else {
        Err(format!("{path} is not a scenario file"))
    }
}

#[derive(Serialize, specta::Type)]
pub struct ScenarioFile {
    pub path: String,
    /// The bare file name (`x.toml`).
    pub file: String,
    pub text: String,
    pub editable: bool,
    /// For a scenario: its test code files, and whether each exists next to it.
    pub code: Vec<(String, bool)>,
}

/// Reads a scenario file or its test code.
#[tauri::command]
#[specta::specta]
pub fn scenario_read(path: String) -> R<ScenarioFile> {
    let p = readable(&path)?;
    let text = std::fs::read_to_string(&p).map_err(err)?;
    let dir = p.parent().map(PathBuf::from).unwrap_or_default();
    let code = scenario::code_files(&text).into_iter().map(|c| { let e = dir.join(&c).exists(); (c, e) }).collect();
    Ok(ScenarioFile {
        editable: is_own(&p),
        file: p.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(),
        path: p.display().to_string(),
        text,
        code,
    })
}

/// Checks a scenario's text as the runner would: `None` when it is fine, else what is wrong.
#[tauri::command]
#[specta::specta]
pub fn scenario_check(text: String) -> Option<String> {
    scenario::check_text(&text).err()
}

#[derive(Serialize, specta::Type)]
pub struct Templates {
    names: Vec<String>,
    /// The format in short (shown beside the editor).
    reference: &'static str,
}

#[tauri::command]

#[specta::specta]
pub fn scenario_templates() -> Templates {
    Templates { names: scenario::templates(), reference: scenario::REFERENCE }
}

/// A new scenario of yours: from a template ("empty", "smoke", …) or as a copy of a listed scenario (`from_path`).
#[tauri::command]
#[specta::specta]
pub fn scenario_create(name: String, template: Option<String>, from_path: Option<String>) -> R<String> {
    let name = name.trim().to_string();
    if items(None).iter().any(|i| i.name == name) {
        return Err(format!("a scenario {name} exists already"));
    }
    let (text, dir) = match (template, from_path) {
        (_, Some(p)) => {
            let p = readable(&p)?;
            (std::fs::read_to_string(&p).map_err(err)?, p.parent().map(PathBuf::from))
        }
        (Some(t), None) => (scenario::template(&t).ok_or_else(|| format!("no template {t}"))?.to_string(), None),
        (None, None) => (scenario::EMPTY.to_string(), None),
    };
    scenario::create(&name, &text, dir.as_deref()).map(|p| p.display().to_string()).map_err(err)
}

/// Saves one of your scenario files (bare file name in your folder); returns what the check says for a scenario.
#[tauri::command]
#[specta::specta]
pub fn scenario_save(file: String, text: String) -> R<Option<String>> {
    scenario::save_file(&file, &text).map_err(err)?;
    Ok(if file.ends_with(".toml") { scenario::check_text(&text).err() } else { None })
}

/// Deletes one of your scenario files; its reports stay.
#[tauri::command]
#[specta::specta]
pub fn scenario_delete(file: String) -> R<()> {
    scenario::delete_file(&file).map_err(err)
}

/// Opens your scenario folder in the file manager.
#[tauri::command]
#[specta::specta]
pub fn scenario_open_folder(app: AppHandle) -> R<()> {
    use tauri_plugin_opener::OpenerExt;
    let dir = scenario::own_dir();
    std::fs::create_dir_all(&dir).map_err(err)?;
    if let Some(done) = stillsuit_core::proc::open_from_appimage(&dir.display().to_string()) {
        return done.map_err(err);
    }
    app.opener().open_path(dir.display().to_string(), None::<&str>).map_err(err)
}

/// The worldwide speedrun ranking (RCL 5 in W7N3) from speedrun.com, asked for only when a speedrun is opened.
#[tauri::command]
#[specta::specta]
pub async fn speedrun_board() -> R<Vec<stillsuit_core::speedrun::BoardRun>> {
    stillsuit_core::speedrun::board().await.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scenario_files_from_making_to_deleting() {
        let dirs = crate::test_dirs();
        let path = scenario_create("mine".into(), Some("tower-target".into()), None).unwrap();
        assert!(scenario_create("mine".into(), None, None).unwrap_err().contains("exists already"));
        let f = scenario_read(path.clone()).unwrap();
        assert!(f.editable && f.file == "mine.toml" && f.code.iter().all(|(_, there)| *there), "its test code comes along: {:?}", f.code);
        assert_eq!(scenario_check(f.text.clone()), None);
        assert_eq!(scenario_save(f.file.clone(), f.text).unwrap(), None);
        assert!(scenario_save(f.file.clone(), "name = 1".into()).unwrap().is_some(), "saved, and said what is wrong");

        // The shipped ones are read, not changed.
        let shipped = scenario::shipped_dir().join("smoke.toml");
        assert!(!scenario_read(shipped.display().to_string()).unwrap().editable);
        // Nothing beside the scenario folders is read, however the path is written.
        let secret = dirs.config.path().join("profiles.toml");
        std::fs::write(&secret, "").unwrap();
        assert!(scenario_read(secret.display().to_string()).is_err());
        assert!(scenario_read(scenario::own_dir().join("../profiles.toml").display().to_string()).is_err());

        scenario_delete(f.file).unwrap();
        assert!(scenario_read(path).is_err());
    }
}
