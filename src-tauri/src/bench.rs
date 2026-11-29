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

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Default)]
pub struct BenchState {
    fetching: Mutex<Option<String>>,
    running: Mutex<Option<String>>,
}

#[derive(Serialize)]
pub struct BotView {
    pub entry: BotEntry,
    pub version: String,
    pub copyleft: bool,
    pub installed: Option<Installed>,
}

#[tauri::command]
pub fn bots_list() -> Vec<BotView> {
    bots::catalogue()
        .into_iter()
        .map(|e| BotView { version: e.version(), copyleft: e.copyleft(), installed: bots::installed(&e.id), entry: e })
        .collect()
}

#[derive(Clone, Serialize)]
struct Line {
    topic: String,
    line: String,
}

#[tauri::command]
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
    let r = tauri::async_runtime::spawn_blocking(move || {
        bots::fetch(&entry, |l| {
            let _ = emitter.emit("bot-log", Line { topic: topic.clone(), line: l.to_string() });
        })
    })
    .await
    .map_err(err)
    .and_then(|r| r.map_err(err));
    *st.fetching.lock().await = None;
    r
}

#[tauri::command]
pub fn bot_remove(id: String) -> R<()> {
    bots::remove(&id).map_err(err)
}

#[derive(Serialize)]
pub struct BenchView {
    pub spec: BenchmarkSpec,
    pub best: Option<Score>,
    pub results: usize,
}

#[tauri::command]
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
pub fn bench_scores(name: String) -> Vec<Score> {
    benchmark::highscores(&name)
}

#[derive(Serialize)]
pub struct ServerView {
    pub url: String,
    pub up: bool,
    pub running: Option<String>,
}

#[tauri::command]
pub async fn bench_server_status(st: State<'_, BenchState>) -> R<ServerView> {
    Ok(ServerView {
        url: benchmark::BENCH_URL.into(),
        up: Api::new(benchmark::BENCH_URL).version().await.is_ok(),
        running: st.running.lock().await.clone(),
    })
}

#[tauri::command]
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
