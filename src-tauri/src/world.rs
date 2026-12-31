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

/// Who kept turning up in the player's rooms (seen by the monitor while voice watches the profile), most first.
#[tauri::command]
#[specta::specta]
pub fn rivals_get(name: String) -> CmdResult<Vec<stillsuit_core::rivals::Rival>> {
    let (name, _) = profile(Some(&name))?;
    Ok(stillsuit_core::rivals::Rivals::load(&name).ranked())
}

#[derive(Serialize, specta::Type)]
pub struct DiaryView {
    /// What happened, oldest first.
    entries: Vec<stillsuit_core::diary::DiaryEntry>,
    /// The History tab's values over the same days (`gcl`, `rooms`, `storage_energy`, `creeps`, `cpu`, on the MMO
    /// also `cpu@<shard>`): (unix seconds, value).
    values: std::collections::BTreeMap<String, Vec<(i64, f64)>>,
}

/// The diary of the last `days` days: its entries and the recorded values to tell each day by.
#[tauri::command]
#[specta::specta]
pub fn diary_get(app: AppHandle, name: String, days: u32) -> CmdResult<DiaryView> {
    let (name, p) = profile(Some(&name))?;
    let since = crate::history::now() - days.min(60) as i64 * 86_400;
    let mut metrics: Vec<String> = ["gcl", "rooms", "storage_energy", "creeps", "cpu"].iter().map(|s| s.to_string()).collect();
    // On the MMO the CPU is recorded per shard: the profile's start shard's.
    if let Some(sh) = &p.shard {
        metrics.push(crate::history::metric("cpu", Some(sh)));
    }
    Ok(DiaryView {
        entries: stillsuit_core::diary::Diary::load(&name).since(since),
        values: app.state::<crate::history::Recorder>().since(&name, &metrics, since),
    })
}

#[derive(Serialize, specta::Type)]
pub struct BotTexts {
    /// The bot they come from, and the file.
    bot: String,
    path: String,
    /// The file's content (see docs/PERSONALITIES.md).
    texts: serde_json::Value,
}

/// The creep personality texts the profile's bot brings along (`stillsuit.personalities.json`), if it has any.
#[tauri::command]
#[specta::specta]
pub fn personalities_get(name: String) -> CmdResult<Option<BotTexts>> {
    let (name, p) = profile(Some(&name))?;
    Ok(stillsuit_core::personalities::for_profile(&name, &p)
        .map_err(err)?
        .map(|(bot, path, texts)| BotTexts { bot, path: path.display().to_string(), texts }))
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
    let size = s.get(&stillsuit_core::api::with_shard("/api/game/world-size", s.shard.as_deref())).await.map_err(err)?;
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

/// One block of 20 × 20 rooms of the map (kept 12 hours on official servers, else 15 minutes; `fresh` asks again).
#[tauri::command]
#[specta::specta]
pub async fn world_block(state: State<'_, AppState>, name: String, shard: Option<String>, bx: i32, by: i32, fresh: bool) -> CmdResult<stillsuit_core::worldmap::MapBlock> {
    let (name, p) = profile(Some(&name))?;
    let s = session(&state, &name, &p, false).await?;
    let s = s.on_shard(shard);
    stillsuit_core::worldmap::block(&s, bx, by, fresh).await.map_err(err)
}

/// Forgets everything kept for the map of this profile's shard, so it is built as on the first start.
#[tauri::command]
#[specta::specta]
pub async fn world_reset(name: String, shard: Option<String>) -> CmdResult<()> {
    let (_, p) = profile(Some(&name))?;
    crate::kept_badges().lock().unwrap().clear();
    stillsuit_core::worldmap::reset(&p.url, shard.as_deref()).await.map_err(err)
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

/// How many sources the rooms of the map have, as far as kept (official servers only).
#[tauri::command]
#[specta::specta]
pub async fn world_sources(name: String, shard: Option<String>) -> CmdResult<std::collections::BTreeMap<String, u8>> {
    let (_, p) = profile(Some(&name))?;
    Ok(stillsuit_core::worldmap::sources(&p.url, shard.as_deref()).await)
}

/// Keeps how many sources these rooms have, as the live map told.
#[tauri::command]
#[specta::specta]
pub async fn world_sources_keep(name: String, shard: Option<String>, found: std::collections::BTreeMap<String, u8>) -> CmdResult<()> {
    let (_, p) = profile(Some(&name))?;
    stillsuit_core::worldmap::keep_sources(&p.url, shard.as_deref(), &found).await.map_err(err)
}

/// The players on the part of the map read so far, for the map's search.
#[tauri::command]
#[specta::specta]
pub async fn world_players(name: String, shard: Option<String>) -> CmdResult<Vec<stillsuit_core::players::KnownPlayer>> {
    let (_, p) = profile(Some(&name))?;
    let read = tauri::async_runtime::spawn_blocking(move || stillsuit_core::players::known(&stillsuit_core::worldmap::kept_blocks(&p.url, shard.as_deref())));
    read.await.map_err(err)
}

/// A player by name with their rooms on every shard, asked from the server; none if nobody is called so.
#[tauri::command]
#[specta::specta]
pub async fn world_player(state: State<'_, AppState>, name: String, username: String) -> CmdResult<Option<stillsuit_core::players::Player>> {
    let (name, p) = profile(Some(&name))?;
    let s = session(&state, &name, &p, false).await?;
    stillsuit_core::players::find(&s, &username).await.map_err(err)
}

// ---- the live map ----

type RoomStates = std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, stillsuit_core::fishbowl::RoomState>>>;

/// The world map's live connection: which profile and shard it serves, its control, and the rooms followed in full.
struct LiveConn {
    profile: String,
    login: crate::sessions::LoginOf,
    shard: Option<String>,
    ctl: stillsuit_core::livemap::MapControl,
    states: RoomStates,
}

#[derive(Default)]
pub struct LiveMap(tokio::sync::Mutex<Option<LiveConn>>);

/// One room's map at one tick, for the world map (`world-live`); or, with `error`, the connection closed.
#[derive(Clone, Serialize, specta::Type)]
pub struct LiveRoom {
    profile: String,
    room: Option<String>,
    map: Option<stillsuit_core::livemap::RoomMap>,
    error: Option<String>,
}

/// A room followed in full, for the world map (`world-room`): its objects as the map draws them (see
/// `livemap::slim`) and the names of their owners by id.
#[derive(Clone, Serialize, specta::Type)]
pub struct LiveRoomObjects {
    profile: String,
    room: String,
    objects: Vec<serde_json::Value>,
    users: std::collections::BTreeMap<String, String>,
}

/// Follows these rooms live (`roomMap2`, at most 256) and `detail` of them in full (at most 36); their maps come as
/// `world-live` events, the full ones as `world-room`. No rooms: closes.
#[tauri::command]
#[specta::specta]
pub async fn world_live(app: AppHandle, state: State<'_, AppState>, live: State<'_, LiveMap>, name: String, shard: Option<String>, rooms: Vec<String>, detail: Vec<String>) -> CmdResult<()> {
    use stillsuit_core::{fishbowl::RoomState, livemap::{self, MapFrame}};
    let mut cur = live.0.lock().await;
    if rooms.is_empty() {
        *cur = None;
        return Ok(());
    }
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    let login = crate::sessions::LoginOf::new(&name, &p);
    let same = matches!(&*cur, Some(c) if c.profile == name && c.shard == s.shard && c.login == login);
    if !same {
        *cur = None;
        let (ctl, mut rx) = livemap::connect(&p.url, &s.token().await.map_err(err)?, s.shard.as_deref()).await.map_err(err)?;
        let states = RoomStates::default();
        let (app2, who, shard2, states2) = (app.clone(), name.clone(), s.shard.clone(), states.clone());
        tauri::async_runtime::spawn(async move {
            while let Some(f) = rx.recv().await {
                match f {
                    MapFrame::Data { room, map } => {
                        let _ = app2.emit("world-live", LiveRoom { profile: who.clone(), room: Some(room), map: Some(map), error: None });
                    }
                    MapFrame::Room { room, data } => {
                        let ev = {
                            let mut st = states2.lock().unwrap();
                            // Only rooms still followed in full (a frame may come after the room was let go).
                            let Some(rs) = st.get_mut(&room) else { continue };
                            rs.apply(&data);
                            LiveRoomObjects {
                                profile: who.clone(),
                                room: room.clone(),
                                objects: rs.objects.values().filter_map(livemap::slim).collect(),
                                users: rs.users.iter().filter_map(|(id, u)| Some((id.clone(), u["username"].as_str()?.to_string()))).collect(),
                            }
                        };
                        let _ = app2.emit("world-room", ev);
                    }
                    MapFrame::Disconnected { reason } => {
                        // Closed: forget it, so the next call connects anew.
                        let live = app2.state::<LiveMap>();
                        let mut cur = live.0.lock().await;
                        if matches!(&*cur, Some(c) if c.profile == who && c.shard == shard2) {
                            *cur = None;
                        }
                        let _ = app2.emit("world-live", LiveRoom { profile: who.clone(), room: None, map: None, error: Some(reason) });
                    }
                }
            }
        });
        *cur = Some(LiveConn { profile: name, login, shard: s.shard.clone(), ctl, states });
    }
    let c = cur.as_mut().expect("connected above");
    let detail: Vec<String> = detail.into_iter().take(livemap::MAX_DETAIL).collect();
    {
        // A room taken up starts empty (its first frame has everything); one let go is forgotten.
        let mut st = c.states.lock().unwrap();
        st.retain(|r, _| detail.contains(r));
        for r in &detail {
            st.entry(r.clone()).or_insert_with(|| RoomState::new(r));
        }
    }
    c.ctl.follow(&rooms).await.map_err(err)?;
    c.ctl.detail(&detail, livemap::MAX_DETAIL).await.map_err(err)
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
