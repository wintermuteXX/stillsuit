//! Memory and memory segments of the player, and the memory of objects for the room view.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;
use serde::Serialize;
use tauri::{State, AppHandle, Emitter};
use crate::{err, CmdResult, profile, AppState, session_on, show_main, Fishbowl};

// ---- memory ----

/// Memory at `path` of the profile's player (all of it for an empty path).
#[tauri::command]
#[specta::specta]
pub async fn memory_get(state: State<'_, AppState>, name: String, path: String, shard: Option<String>) -> CmdResult<serde_json::Value> {
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    stillsuit_core::memory::read(&s, path.trim()).await.map_err(err)
}

// ---- an object's memory, for the room view ----

#[derive(Serialize, specta::Type)]
pub struct MemoryEntry {
    path: String,
    value: serde_json::Value,
}

#[derive(Serialize, specta::Type)]
pub struct ObjectMemory {
    /// Where the paths come from: "setting", "bot" or "game".
    source: &'static str,
    /// The templates used (to show when nothing is there).
    templates: Vec<String>,
    entries: Vec<MemoryEntry>,
}

fn memory_cache() -> &'static std::sync::Mutex<HashMap<String, (std::time::Instant, serde_json::Value)>> {
    static C: OnceLock<std::sync::Mutex<HashMap<String, (std::time::Instant, serde_json::Value)>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// The memory of a room object (or the room): its paths from the profile's setting, the bot or the game, filled in
/// with `vars` (name, id, room, type) and read. The MMO allows few memory reads, so a read is kept 30 seconds
/// (`fresh` reads again).
#[tauri::command]
#[specta::specta]
pub async fn object_memory(
    state: State<'_, AppState>,
    fb: State<'_, Fishbowl>,
    name: String,
    shard: Option<String>,
    kind: String,
    vars: std::collections::BTreeMap<String, String>,
    fresh: bool,
) -> CmdResult<ObjectMemory> {
    use stillsuit_core::{fishbowl::FishbowlConfig, memory};
    if !memory::KINDS.contains(&kind.as_str()) {
        return Err(format!("no memory kind {kind:?}"));
    }
    let (name, p) = profile(Some(&name))?;
    let cfg = FishbowlConfig::load(&name).unwrap_or_default();
    let bot = fb.declared_memory(&name).await;
    let (templates, source) = memory::templates(&kind, cfg.memory_paths.get(&kind).map(String::as_str), bot.get(&kind).map(String::as_str));
    let paths: Vec<String> = templates.iter().filter_map(|t| memory::fill(t, &vars)).collect();
    let mut entries = Vec::new();
    if !paths.is_empty() {
        let s = session_on(&state, &name, &p, shard.clone()).await?;
        for path in paths {
            let key = format!("{}|{}|{path}", s.id(), shard.as_deref().unwrap_or(""));
            let kept = memory_cache().lock().unwrap().get(&key).filter(|(t, _)| !fresh && t.elapsed() < Duration::from_secs(30)).map(|(_, v)| v.clone());
            let value = match kept {
                Some(v) => v,
                None => {
                    let v = memory::read(&s, &path).await.map_err(err)?;
                    memory_cache().lock().unwrap().insert(key, (std::time::Instant::now(), v.clone()));
                    v
                }
            };
            entries.push(MemoryEntry { path, value });
        }
    }
    Ok(ObjectMemory { source, templates, entries })
}

/// The object kinds that have memory paths for a profile (setting, bot or game), so the room view offers memory
/// only where there is a place to look.
#[tauri::command]
#[specta::specta]
pub async fn memory_kinds(fb: State<'_, Fishbowl>, name: String) -> CmdResult<Vec<String>> {
    use stillsuit_core::{fishbowl::FishbowlConfig, memory};
    let (name, _) = profile(Some(&name))?;
    let cfg = FishbowlConfig::load(&name).unwrap_or_default();
    let bot = fb.declared_memory(&name).await;
    Ok(memory::KINDS
        .iter()
        .filter(|k| !memory::templates(k, cfg.memory_paths.get(**k).map(String::as_str), bot.get(**k).map(String::as_str)).0.is_empty())
        .map(|k| k.to_string())
        .collect())
}

/// Shows a memory path in the Memory tab of the main window (from the room view, also its own window).
#[tauri::command]
#[specta::specta]
pub fn open_memory(app: AppHandle, name: String, shard: Option<String>, path: String) -> CmdResult<()> {
    app.emit("open-memory", serde_json::json!({ "profile": name, "shard": shard, "path": path })).map_err(err)?;
    show_main(&app);
    Ok(())
}

/// Shows one of the player's power creeps in the Power creeps tab of the main window (from the room view, also its own
/// window).
#[tauri::command]
#[specta::specta]
pub fn open_power_creep(app: AppHandle, name: String, creep: String) -> CmdResult<()> {
    app.emit("open-power-creep", serde_json::json!({ "profile": name, "creep": creep })).map_err(err)?;
    show_main(&app);
    Ok(())
}

/// Sets a memory path, or deletes it when `value` is absent. Acts in the player's next tick.
#[tauri::command]
#[specta::specta]
pub async fn memory_set(state: State<'_, AppState>, name: String, path: String, value: Option<serde_json::Value>, shard: Option<String>) -> CmdResult<()> {
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    stillsuit_core::memory::write(&s, path.trim(), value.as_ref()).await.map_err(err)
}

#[tauri::command]

#[specta::specta]
pub async fn segment_get(state: State<'_, AppState>, name: String, segment: u8, shard: Option<String>) -> CmdResult<Option<String>> {
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    stillsuit_core::memory::segment_read(&s, segment).await.map_err(err)
}

#[tauri::command]

#[specta::specta]
pub async fn segment_set(state: State<'_, AppState>, name: String, segment: u8, data: String, shard: Option<String>) -> CmdResult<()> {
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    stillsuit_core::memory::segment_write(&s, segment, &data).await.map_err(err)
}
