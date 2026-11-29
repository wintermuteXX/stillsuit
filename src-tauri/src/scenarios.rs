//! Scenarios in the app: list, run one at a time with live log lines, show and compare reports.

use std::{path::PathBuf, sync::Arc};

use serde::Serialize;
use stillsuit_core::{
    profile::Profiles,
    scenario::{self, Report},
    secrets::Keyring,
};
use tauri::{AppHandle, Emitter, State};
use tokio::sync::Mutex;

#[derive(Default)]
pub struct ScenarioRunner {
    running: Mutex<Option<String>>,
}

#[derive(Serialize)]
pub struct ScenarioItem {
    pub name: String,
    pub about: String,
    pub path: String,
    pub ticks: u64,
    pub error: Option<String>,
    pub last: Option<Report>,
}

#[derive(Clone, Serialize)]
struct LogLine {
    scenario: String,
    line: String,
}

/// The config folder, plus `scenarios/` of the working copy when the app runs from it (development).
fn extra_dirs() -> Vec<PathBuf> {
    ["scenarios", "../scenarios"].into_iter().map(PathBuf::from).filter(|p| p.is_dir()).collect()
}

fn items() -> Vec<ScenarioItem> {
    let mut seen = std::collections::HashSet::new();
    scenario::list(&extra_dirs())
        .into_iter()
        .filter_map(|(path, s)| {
            let path_text = path.canonicalize().unwrap_or(path.clone()).display().to_string();
            match s {
                Ok(s) => seen.insert(s.name.clone()).then(|| ScenarioItem {
                    last: scenario::load_reports(&s.name).pop(),
                    name: s.name,
                    about: s.about,
                    path: path_text,
                    ticks: s.ticks,
                    error: None,
                }),
                Err(e) => Some(ScenarioItem {
                    name: path.file_stem().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(),
                    about: String::new(),
                    path: path_text,
                    ticks: 0,
                    error: Some(e.to_string()),
                    last: None,
                }),
            }
        })
        .collect()
}

#[tauri::command]
pub fn scenario_list() -> Vec<ScenarioItem> {
    items()
}

#[tauri::command]
pub fn scenario_init() -> Result<usize, String> {
    scenario::init_examples().map(|w| w.len()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn scenario_reports(name: String) -> Vec<Report> {
    let mut r = scenario::load_reports(&name);
    let keep = r.len().saturating_sub(10);
    r.drain(..keep);
    r
}

#[tauri::command]
pub async fn scenario_running(runner: State<'_, ScenarioRunner>) -> Result<Option<String>, String> {
    Ok(runner.running.lock().await.clone())
}

/// Runs a listed scenario (the UI can only pick files from the list, not any path).
#[tauri::command]
pub async fn scenario_run(app: AppHandle, runner: State<'_, ScenarioRunner>, path: String, profile: Option<String>) -> Result<Report, String> {
    let item = items().into_iter().find(|i| i.path == path).ok_or("unknown scenario file")?;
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
        let (name, p) = profiles.resolve(profile.as_deref()).map_err(|e| e.to_string())?;
        let emitter = app.clone();
        let scenario_name = item.name.clone();
        scenario::run(&PathBuf::from(&path), &name, p, Arc::new(Keyring), move |line| {
            let _ = emitter.emit("scenario-log", LogLine { scenario: scenario_name.clone(), line: line.to_string() });
        })
        .await
        .map_err(|e| e.to_string())
    }
    .await;
    *runner.running.lock().await = None;
    result
}
