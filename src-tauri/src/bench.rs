//! Bots in the app: the catalogue with fetch/remove, and the benchmark server (start, stop, status). Benchmarks and
//! duels are scenarios now (`place = "bench"`) and run like any scenario. One fetch at a time.

use serde::Serialize;
use stillsuit_core::{
    api::Api,
    benchmark,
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
pub struct BenchServerView {
    pub url: String,
    pub up: bool,
}

#[tauri::command]

#[specta::specta]
pub async fn bench_server_status() -> R<BenchServerView> {
    Ok(BenchServerView { url: benchmark::bench_url(), up: Api::new(&benchmark::bench_url()).version().await.is_ok() })
}

#[tauri::command]

#[specta::specta]
pub async fn bench_server(app: AppHandle, up: bool) -> R<()> {
    if up {
        let emitter = app.clone();
        benchmark::ensure_running(&Keyring, None, |l| {
            let _ = emitter.emit("bench-log", Line { topic: "server".into(), line: l.to_string() });
        })
        .await
        .map(|_| ())
        .map_err(err)
    } else {
        tauri::async_runtime::spawn_blocking(benchmark::stop_server).await.map_err(err)?.map_err(err)
    }
}
