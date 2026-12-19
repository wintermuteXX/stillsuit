//! The empire, the world map, acting in a room, the official stats and shards.

use serde::Serialize;
use stillsuit_core::profile::Profiles;
use stillsuit_core::profile::Auth;
use tauri::{AppHandle, Emitter, Manager, State};
use crate::{err, CmdResult, profile, AppState, session_on, session};

// ---- empire ----

/// A summary of every own room of the profile's player, one part per shard with rooms (one part on private servers).
#[tauri::command]
#[specta::specta]
pub async fn empire_get(state: State<'_, AppState>, name: String) -> CmdResult<Vec<stillsuit_core::empire::Empire>> {
    let (name, p) = profile(Some(&name))?;
    let s = session(&state, &name, &p, false).await?;
    stillsuit_core::empire::load_all(&s).await.map_err(err)
}

/// The player's global power level and power creeps.
#[tauri::command]
#[specta::specta]
pub async fn power_get(state: State<'_, AppState>, name: String) -> CmdResult<stillsuit_core::power::PowerView> {
    let (name, p) = profile(Some(&name))?;
    let s = session(&state, &name, &p, false).await?;
    stillsuit_core::power::load(&s).await.map_err(err)
}

// ---- world map ----

#[derive(Serialize, specta::Type)]
pub struct WorldInfo {
    shard: Option<String>,
    /// Size in rooms.
    width: i64,
    height: i64,
    username: String,
    /// The player's id: the live map names players by id.
    user_id: String,
    /// The player's rooms on the shard, to start the map at.
    own: Vec<String>,
}

/// What the world map needs to start: the world's size, who the player is and where their rooms are.
#[tauri::command]
#[specta::specta]
pub async fn world_info(state: State<'_, AppState>, name: String, shard: Option<String>) -> CmdResult<WorldInfo> {
    let (name, p) = profile(Some(&name))?;
    let s = session(&state, &name, &p, false).await?;
    let s = s.on_shard(shard);
    let q = s.shard.as_deref().map(|x| format!("?shard={x}")).unwrap_or_default();
    let size = s.get(&format!("/api/game/world-size{q}")).await.map_err(err)?;
    let me = s.me().await.map_err(err)?;
    let rooms = s.get(&format!("/api/user/rooms?id={}", me.id)).await.map_err(err)?;
    Ok(WorldInfo {
        own: stillsuit_core::empire::own_rooms(&rooms, s.shard.as_deref()),
        shard: s.shard.clone(),
        width: size["width"].as_i64().unwrap_or(0),
        height: size["height"].as_i64().unwrap_or(0),
        username: me.username,
        user_id: me.id,
    })
}

/// One block of 20 × 20 rooms of the map (kept 15 minutes; `fresh` asks again).
#[tauri::command]
#[specta::specta]
pub async fn world_block(state: State<'_, AppState>, name: String, shard: Option<String>, bx: i32, by: i32, fresh: bool) -> CmdResult<Vec<stillsuit_core::worldmap::MapRoom>> {
    let (name, p) = profile(Some(&name))?;
    let s = session(&state, &name, &p, false).await?;
    let s = s.on_shard(shard);
    stillsuit_core::worldmap::block(&s, bx, by, fresh).await.map_err(err)
}

/// Sources and the like of one room (read once per session).
#[tauri::command]
#[specta::specta]
pub async fn world_room(state: State<'_, AppState>, name: String, shard: Option<String>, room: String) -> CmdResult<stillsuit_core::worldmap::RoomFacts> {
    let (name, p) = profile(Some(&name))?;
    let s = session(&state, &name, &p, false).await?;
    let s = s.on_shard(shard);
    stillsuit_core::worldmap::room_facts(&s, &room).await.map_err(err)
}

/// A player's World and Power rank this season (kept 5 minutes).
#[tauri::command]
#[specta::specta]
pub async fn world_ranks(state: State<'_, AppState>, name: String, username: String) -> CmdResult<stillsuit_core::worldmap::Ranks> {
    let (name, p) = profile(Some(&name))?;
    let s = session(&state, &name, &p, false).await?;
    stillsuit_core::worldmap::ranks(&s, &username).await.map_err(err)
}

// ---- the live map ----

/// The world map's live connection: which profile and shard it serves, and its control.
#[derive(Default)]
pub struct LiveMap(tokio::sync::Mutex<Option<(String, Option<String>, stillsuit_core::livemap::MapControl)>>);

/// One room's map at one tick, for the world map (`world-live`); or, with `error`, the connection closed.
#[derive(Clone, Serialize, specta::Type)]
pub struct LiveRoom {
    profile: String,
    room: Option<String>,
    map: Option<stillsuit_core::livemap::RoomMap>,
    error: Option<String>,
}

/// Follows these rooms live (`roomMap2`, at most 256); their maps come as `world-live` events. No rooms: closes.
#[tauri::command]
#[specta::specta]
pub async fn world_live(app: AppHandle, state: State<'_, AppState>, live: State<'_, LiveMap>, name: String, shard: Option<String>, rooms: Vec<String>) -> CmdResult<()> {
    let mut cur = live.0.lock().await;
    if rooms.is_empty() {
        *cur = None;
        return Ok(());
    }
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    let same = matches!(&*cur, Some((n, sh, _)) if *n == name && *sh == s.shard);
    if !same {
        *cur = None;
        let (ctl, mut rx) = stillsuit_core::livemap::connect(&p.url, &s.token, s.shard.as_deref()).await.map_err(err)?;
        let (app2, who, shard2) = (app.clone(), name.clone(), s.shard.clone());
        tauri::async_runtime::spawn(async move {
            use stillsuit_core::livemap::MapFrame;
            while let Some(f) = rx.recv().await {
                let ev = match f {
                    MapFrame::Data { room, map } => LiveRoom { profile: who.clone(), room: Some(room), map: Some(map), error: None },
                    MapFrame::Disconnected { reason } => {
                        // Closed: forget it, so the next call connects anew.
                        let live = app2.state::<LiveMap>();
                        let mut cur = live.0.lock().await;
                        if matches!(&*cur, Some((n, sh, _)) if *n == who && *sh == shard2) {
                            *cur = None;
                        }
                        LiveRoom { profile: who.clone(), room: None, map: None, error: Some(reason) }
                    }
                };
                let _ = app2.emit("world-live", ev);
            }
        });
        *cur = Some((name, s.shard.clone(), ctl));
    }
    let (_, _, ctl) = cur.as_mut().expect("connected above");
    ctl.follow(&rooms).await.map_err(err)
}

// ---- acting in a room ----

/// A room action by hand (flag, construction site, safe mode, unclaim, destroy, suicide, first spawn, respawn).
/// Intents act in the next tick.
#[tauri::command]
#[specta::specta]
pub async fn room_action(state: State<'_, AppState>, name: String, shard: Option<String>, action: stillsuit_core::actions::RoomAction) -> CmdResult<()> {
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    stillsuit_core::actions::run(&s, &action).await.map(|_| ()).map_err(err)
}

/// "normal", "lost" or "empty" (no spawn yet).
#[tauri::command]
#[specta::specta]
pub async fn world_status(state: State<'_, AppState>, name: String, shard: Option<String>) -> CmdResult<String> {
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    stillsuit_core::actions::world_status(&s).await.map_err(err)
}

/// A free flag name from the server.
#[tauri::command]
#[specta::specta]
pub async fn flag_name(state: State<'_, AppState>, name: String, shard: Option<String>) -> CmdResult<String> {
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    stillsuit_core::actions::flag_name(&s).await.map_err(err)
}

// ---- official stats ----

/// One of the server's own statistics per room over 8, 180 or 1440 minutes a value (kept 5 minutes; `fresh` asks again).
#[tauri::command]
#[specta::specta]
pub async fn overview_get(state: State<'_, AppState>, name: String, interval: u32, stat: String, fresh: bool) -> CmdResult<stillsuit_core::overview::Overview> {
    let (name, p) = profile(Some(&name))?;
    let s = session(&state, &name, &p, false).await?;
    stillsuit_core::overview::load(&s, interval, &stat, fresh).await.map_err(err)
}

// ---- shards ----

#[derive(Serialize, specta::Type)]
pub struct ShardsView {
    /// The shard things start on (the profile's, or the one with the most rooms); none on private servers.
    start: Option<String>,
    shards: Vec<stillsuit_core::shards::ShardUse>,
}

/// The profile's shards (MMO): rooms, CPU, whether in use, colour. Empty on private servers.
#[tauri::command]
#[specta::specta]
pub async fn shards_get(state: State<'_, AppState>, name: String) -> CmdResult<ShardsView> {
    let (name, p) = profile(Some(&name))?;
    if p.auth == Auth::None {
        return Ok(ShardsView { start: None, shards: vec![] });
    }
    let s = session(&state, &name, &p, false).await?;
    let shards = stillsuit_core::shards::detect(&s, &p.shard_colors).await.map_err(err)?;
    Ok(ShardsView { start: if shards.is_empty() { None } else { s.shard.clone() }, shards })
}

/// Sets a shard's colour (`#rrggbb`), or goes back to the palette's with none.
#[tauri::command]
#[specta::specta]
pub fn shard_color_set(name: String, shard: String, color: Option<String>) -> CmdResult<()> {
    let mut all = Profiles::load().map_err(err)?;
    let p = all.profiles.get_mut(&name).ok_or_else(|| format!("no profile {name}"))?;
    match color {
        Some(c) if stillsuit_core::shards::valid_color(&c) => {
            p.shard_colors.insert(shard, c.to_lowercase());
        }
        Some(c) => return Err(format!("not a colour: {c}")),
        None => {
            p.shard_colors.remove(&shard);
        }
    }
    all.save().map_err(err)
}
