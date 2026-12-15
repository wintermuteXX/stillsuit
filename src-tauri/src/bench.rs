//! Bots and benchmarks in the app: the catalogue with fetch/remove, the benchmark server, runs with live log
//! lines, and the highscore lists. One fetch and one benchmark at a time.

use std::sync::Arc;

use serde::Serialize;
use stillsuit_core::{
    api::Api,
    benchmark::{self, BenchmarkSpec, Contender, Score},
    bots::{self, BotEntry, Installed},
    secrets::Keyring,
};
use tauri::{AppHandle, Emitter, State};
use tokio::sync::Mutex;

type R<T> = Result<T, String>;

/// An error for the UI, also written to the log file (Settings → Diagnostics).
fn err(e: impl std::fmt::Display) -> String {
    let m = e.to_string();
    stillsuit_core::diag::log("error", &m);
    m
}

#[derive(Default)]
pub struct BenchState {
    fetching: Mutex<Option<String>>,
    running: Mutex<Option<String>>,
}

#[derive(Serialize, specta::Type)]
pub struct BotView {
    pub entry: BotEntry,
    pub version: String,
    pub copyleft: bool,
    pub needs_docker: bool,
    /// Added by the user (can be removed from the list again).
    pub user: bool,
    pub installed: Option<Installed>,
}

#[tauri::command]

#[specta::specta]
pub fn bots_list() -> Vec<BotView> {
    let user = bots::user_ids();
    bots::catalogue()
        .into_iter()
        .map(|e| BotView {
            version: e.version(),
            copyleft: e.copyleft(),
            needs_docker: e.needs_docker(),
            user: user.contains(&e.id),
            installed: bots::installed(&e.id),
            entry: e,
        })
        .collect()
}

/// Works out a catalogue entry from a folder path or a web address (not saved yet).
#[tauri::command]
#[specta::specta]
pub async fn bot_detect(input: String) -> R<BotEntry> {
    bots::detect(&input).await.map_err(err)
}

/// Saves a user entry to `<config>/bots/<id>.toml`.
#[tauri::command]
#[specta::specta]
pub fn bot_save(entry: BotEntry) -> R<String> {
    bots::save_user(&entry).map(|p| p.display().to_string()).map_err(err)
}

/// Removes a user entry from the list (and its fetched code).
#[tauri::command]
#[specta::specta]
pub fn bot_delete_entry(id: String) -> R<()> {
    if !bots::user_ids().contains(&id) {
        return Err(format!("{id} is a shipped bot; only bots you added can be removed from the list"));
    }
    bots::remove_user(&id).map_err(err)
}

#[derive(Clone, Serialize, specta::Type)]
#[serde(rename = "BenchLine")] // its name in the UI bindings (another type has the same)
struct Line {
    topic: String,
    line: String,
}

#[tauri::command]

#[specta::specta]
pub async fn bot_get(app: AppHandle, st: State<'_, BenchState>, id: String) -> R<Installed> {
    let entry = bots::find(&id).map_err(err)?;
    {
        let mut f = st.fetching.lock().await;
        if let Some(other) = f.as_ref() {
            return Err(format!("{other} is still being fetched"));
        }
        *f = Some(id.clone());
    }
    let emitter = app.clone();
    let topic = id.clone();
    let r = bots::fetch(&entry, move |l| {
        let _ = emitter.emit("bot-log", Line { topic: topic.clone(), line: l.to_string() });
    })
    .await
    .map_err(err);
    *st.fetching.lock().await = None;
    r
}

#[tauri::command]

#[specta::specta]
pub fn bot_remove(id: String) -> R<()> {
    bots::remove(&id).map_err(err)
}

#[derive(Serialize, specta::Type)]
pub struct BenchView {
    pub spec: BenchmarkSpec,
    pub best: Option<Score>,
    pub results: usize,
}

#[tauri::command]

#[specta::specta]
pub fn bench_list() -> Vec<BenchView> {
    benchmark::list()
        .into_iter()
        .map(|spec| {
            let all = benchmark::highscores(&spec.name);
            BenchView { best: all.iter().find(|s| s.median.is_some()).cloned(), results: all.len(), spec }
        })
        .collect()
}

#[tauri::command]

#[specta::specta]
pub fn bench_scores(name: String) -> Vec<Score> {
    benchmark::highscores(&name)
}

#[derive(Serialize, specta::Type)]
pub struct BenchServerView {
    pub url: String,
    pub up: bool,
    pub running: Option<String>,
}

#[tauri::command]

#[specta::specta]
pub async fn bench_server_status(st: State<'_, BenchState>) -> R<BenchServerView> {
    Ok(BenchServerView {
        url: benchmark::bench_url(),
        up: Api::new(&benchmark::bench_url()).version().await.is_ok(),
        running: st.running.lock().await.clone(),
    })
}

#[tauri::command]

#[specta::specta]
pub async fn bench_server(app: AppHandle, up: bool) -> R<()> {
    if up {
        let emitter = app.clone();
        benchmark::ensure_running(&Keyring, |l| {
            let _ = emitter.emit("bench-log", Line { topic: "server".into(), line: l.to_string() });
        })
        .await
        .map(|_| ())
        .map_err(err)
    } else {
        tauri::async_runtime::spawn_blocking(benchmark::stop_server).await.map_err(err)?.map_err(err)
    }
}

/// Runs a benchmark for each contender in turn (bot ids, or `@profile:<name>`).
#[tauri::command]
#[specta::specta]
pub async fn bench_run(app: AppHandle, st: State<'_, BenchState>, name: String, contenders: Vec<String>) -> R<Vec<Score>> {
    let spec = benchmark::find(&name).map_err(err)?;
    let parsed: Vec<Contender> = contenders.iter().map(|c| Contender::parse(c)).collect::<Result<_, _>>().map_err(err)?;
    if parsed.is_empty() {
        return Err("choose at least one bot or own code".into());
    }
    {
        let mut r = st.running.lock().await;
        if let Some(other) = r.as_ref() {
            return Err(format!("benchmark {other} is still running"));
        }
        *r = Some(name.clone());
    }
    let mut scores = Vec::new();
    let mut failure = None;
    for c in parsed {
        let emitter = app.clone();
        let topic = c.key();
        let res = benchmark::run(&spec, &c, Arc::new(Keyring), move |l| {
            let _ = emitter.emit("bench-log", Line { topic: topic.clone(), line: l.to_string() });
        })
        .await;
        match res {
            Ok(s) => scores.push(s),
            Err(e) => {
                failure = Some(format!("{}: {e}", c.key()));
                break;
            }
        }
    }
    *st.running.lock().await = None;
    let _ = app.emit("bench-done", &name);
    match failure {
        Some(f) if scores.is_empty() => Err(f),
        Some(f) => {
            let _ = app.emit("bench-log", Line { topic: "error".into(), line: f });
            Ok(scores)
        }
        None => Ok(scores),
    }
}

// ---- duels (on the benchmark server too, so one at a time with benchmarks) ----

/// The duels: shipped ones and `<config>/duels/*.toml`.
#[tauri::command]
#[specta::specta]
pub fn duel_list() -> Vec<stillsuit_core::duel::DuelSpec> {
    stillsuit_core::duel::list()
}

/// The results of a duel, newest first.
#[tauri::command]
#[specta::specta]
pub fn duel_results(name: String) -> Vec<stillsuit_core::duel::DuelResult> {
    let mut r = stillsuit_core::duel::results(&name);
    r.reverse();
    r
}

/// Runs a duel between two bots (`mine:<name>` / `bot:<id>`); its lines come as `bench-log` events (topic "duel").
#[tauri::command]
#[specta::specta]
pub async fn duel_run(app: AppHandle, st: State<'_, BenchState>, name: String, a: String, b: String) -> R<stillsuit_core::duel::DuelResult> {
    let spec = stillsuit_core::duel::find(&name).map_err(err)?;
    let (ca, cb) = (Contender::parse(&a).map_err(err)?, Contender::parse(&b).map_err(err)?);
    {
        let mut r = st.running.lock().await;
        if let Some(other) = r.as_ref() {
            return Err(format!("{other} is still running on the benchmark server"));
        }
        *r = Some(name.clone());
    }
    let emitter = app.clone();
    let res = stillsuit_core::duel::run(&spec, &ca, &cb, Arc::new(Keyring), move |l| {
        let _ = emitter.emit("bench-log", Line { topic: "duel".into(), line: l.to_string() });
    })
    .await;
    *st.running.lock().await = None;
    let _ = app.emit("bench-done", &name);
    res.map_err(err)
}
