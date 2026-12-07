//! STILLSUIT desktop app: tray, control window and the fixed list of commands the UI may call.
//! All server access, Docker control and secrets stay in Rust (stillsuit-core); the UI runs no shell commands.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bench;
mod fishbowl;
mod history;
mod scenarios;
mod setup;
mod update;
mod voice;

use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
    time::Duration,
};

use serde::Serialize;
use stillsuit_core::{
    api::Api,
    doctor::{self, Check, RealSystem},
    events::{from_console_line, Event, Source},
    profile::{Auth, Kind, Profile, Profiles},
    secrets::Keyring,
    server,
    session::{Session, UserInfo},
    socket::{self, SocketEvent},
};
use tauri::{
    async_runtime::{self, JoinHandle},
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, State, WindowEvent, Wry,
};
use fishbowl::{Fishbowl, FishbowlStatus};
use voice::{VoiceRuntime, VoiceView};

/// The tray's "Mute voice" entry, kept to mirror mute changes made in the window.
struct MuteItem(CheckMenuItem<Wry>);
use tauri_plugin_notification::NotificationExt;
use tokio::sync::Mutex;

const TRAY_ID: &str = "main";
const WATCH_EVERY: Duration = Duration::from_secs(15);

#[derive(Default)]
struct AppState {
    /// Signed-in sessions per profile, reused so the server does not see a login every poll.
    sessions: Mutex<HashMap<String, Arc<Session>>>,
    console: Mutex<Option<JoinHandle<()>>>,
}

type CmdResult<T> = Result<T, String>;

/// An error for the UI, also written to the log file (Settings → Diagnostics).
fn err(e: impl std::fmt::Display) -> String {
    let m = e.to_string();
    stillsuit_core::diag::log("error", &m);
    m
}

fn profile(name: Option<&str>) -> CmdResult<(String, Profile)> {
    let profiles = Profiles::load().map_err(err)?;
    let (n, p) = profiles.resolve(name).map_err(err)?;
    Ok((n, p.clone()))
}

async fn session(state: &AppState, name: &str, p: &Profile, fresh: bool) -> CmdResult<Arc<Session>> {
    let mut sessions = state.sessions.lock().await;
    if !fresh {
        if let Some(s) = sessions.get(name) {
            return Ok(s.clone());
        }
    }
    let s = Arc::new(Session::open(name, p, &Keyring).await.map_err(err)?);
    sessions.insert(name.to_string(), s.clone());
    Ok(s)
}

/// The profile's session, aimed at `shard` when one is given (MMO), else at its start shard.
async fn session_on(state: &AppState, name: &str, p: &Profile, shard: Option<String>) -> CmdResult<Arc<Session>> {
    let s = session(state, name, p, false).await?;
    Ok(match shard.filter(|sh| !sh.is_empty()) {
        Some(sh) => Arc::new(s.on_shard(Some(sh))),
        None => s,
    })
}

// ---- profiles ----

#[derive(Serialize)]
struct ProfileView {
    name: String,
    kind: Kind,
    url: String,
    shard: Option<String>,
    branch: String,
    login: bool,
    local: bool,
    is_default: bool,
}

#[tauri::command]
fn profiles() -> CmdResult<Vec<ProfileView>> {
    let all = Profiles::load().map_err(err)?;
    Ok(all
        .profiles
        .iter()
        .map(|(name, p)| ProfileView {
            name: name.clone(),
            kind: p.kind,
            url: p.url.clone(),
            shard: p.shard.clone(),
            branch: p.branch.clone(),
            login: p.auth != Auth::None,
            local: p.kind == Kind::Local,
            is_default: all.default.as_deref() == Some(name),
        })
        .collect())
}

// ---- status ----

#[derive(Serialize, Default)]
struct Status {
    reachable: bool,
    error: Option<String>,
    protocol: Option<u64>,
    users: Option<u64>,
    mods: Vec<String>,
    tick_ms: Option<f64>,
    user: Option<UserInfo>,
    login_error: Option<String>,
}

async fn public_status(p: &Profile) -> Status {
    let api = Api::new(&p.url);
    let mut s = Status::default();
    match api.version().await {
        Ok(v) => {
            s.reachable = true;
            s.protocol = v.protocol;
            s.users = v.users;
            s.mods = v.features.into_iter().filter(|f| f.starts_with("screepsmod-")).collect();
        }
        Err(e) => {
            s.error = Some(e.to_string());
            return s;
        }
    }
    if let Ok(ticks) = api.shard_ticks().await {
        let t = match &p.shard {
            Some(sh) => ticks.iter().find(|t| t.shard.as_deref() == Some(sh.as_str())),
            None => ticks.first(),
        };
        s.tick_ms = t.map(|t| t.tick_ms);
    }
    s
}

#[tauri::command]
async fn status(state: State<'_, AppState>, name: String) -> CmdResult<Status> {
    let (name, p) = profile(Some(&name))?;
    let mut s = public_status(&p).await;
    if s.reachable && p.auth != Auth::None {
        // One retry with a fresh login: tokens of private servers expire.
        for fresh in [false, true] {
            match session(&state, &name, &p, fresh).await {
                Ok(sess) => match sess.me().await {
                    Ok(u) => {
                        s.user = Some(u);
                        s.login_error = None;
                        break;
                    }
                    Err(e) => s.login_error = Some(e.to_string()),
                },
                Err(e) => {
                    s.login_error = Some(e);
                    break;
                }
            }
        }
    }
    Ok(s)
}

#[tauri::command]
async fn run_doctor(name: String) -> CmdResult<Vec<Check>> {
    let (name, p) = profile(Some(&name))?;
    Ok(doctor::run(&name, &p, &Keyring, &RealSystem).await)
}

// ---- server ----

async fn server_action(name: &str, up: bool) -> CmdResult<String> {
    let (name, p) = profile(Some(name))?;
    async_runtime::spawn_blocking(move || {
        if up {
            server::start(&name, &p, &Keyring).map(|_| format!("Server of {name} is starting."))
        } else {
            server::stop(&name, &p).map(|_| format!("Server of {name} stopped; data is kept."))
        }
    })
    .await
    .map_err(err)?
    .map_err(err)
}

#[tauri::command]
async fn server_up(name: String) -> CmdResult<String> {
    server_action(&name, true).await
}

#[tauri::command]
async fn server_down(name: String) -> CmdResult<String> {
    server_action(&name, false).await
}

// ---- market ----

#[derive(Serialize)]
struct MarketView {
    index: Vec<stillsuit_core::market::IndexEntry>,
    my_orders: serde_json::Value,
    credits: Option<f64>,
    money: serde_json::Value,
    /// Older credit changes exist (see `market_money`).
    money_more: bool,
    /// Own rooms on this shard: the terminals a trade can use.
    rooms: Vec<String>,
}

/// The market overview: traded resources, own orders, credits and their history. Answers are reused for a few
/// minutes (the MMO allows 60 market requests an hour each); `fresh` asks again.
#[tauri::command]
async fn market_overview(state: State<'_, AppState>, name: String, fresh: bool, shard: Option<String>) -> CmdResult<MarketView> {
    use stillsuit_core::market;
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    let index = market::index(&s, fresh).await.map_err(err)?;
    let my_orders = market::my_orders(&s, fresh).await.unwrap_or(serde_json::Value::Null);
    let (credits, money, money_more) = market::money(&s, fresh).await.unwrap_or((None, serde_json::Value::Null, false));
    let rooms = match s.me().await {
        Ok(me) => s.get(&format!("/api/user/rooms?id={}", me.id)).await.map(|r| stillsuit_core::empire::own_rooms(&r, s.shard.as_deref())).unwrap_or_default(),
        Err(_) => Vec::new(),
    };
    Ok(MarketView { index, my_orders, credits, money, money_more, rooms })
}

/// A trade by hand (deal, new order, cancel, new price, more amount), run in the console of `shard`; the game's
/// answer comes as a console line. Forgets the kept market answers.
#[tauri::command]
async fn market_trade(state: State<'_, AppState>, name: String, shard: Option<String>, trade: stillsuit_core::market::Trade) -> CmdResult<()> {
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    stillsuit_core::market::trade(&s, &trade).await.map_err(err)
}

/// What the player's terminal in a room holds (for the trade panel's amounts); null without a terminal.
#[tauri::command]
async fn market_terminal(state: State<'_, AppState>, name: String, shard: Option<String>, room: String) -> CmdResult<Option<stillsuit_core::market::Terminal>> {
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    stillsuit_core::market::terminal(&s, &room).await.map_err(err)
}

// ---- settings to another computer (export / import) ----

#[derive(Serialize)]
struct SettingsFile {
    path: String,
    app_version: String,
    created: String,
    changes: Vec<stillsuit_core::settings_io::Change>,
    /// View choices to put into the UI's storage.
    ui: std::collections::BTreeMap<String, String>,
}

fn read_settings(path: &str) -> CmdResult<stillsuit_core::settings_io::Bundle> {
    let meta = std::fs::metadata(path).map_err(err)?;
    if meta.len() > 16 * 1024 * 1024 {
        return Err("this file is too large to be a STILLSUIT settings file".into());
    }
    stillsuit_core::settings_io::parse(&std::fs::read_to_string(path).map_err(err)?).map_err(err)
}

/// Writes the settings to a file the user picks. Returns its path, or nothing when the dialog was cancelled.
#[tauri::command]
async fn settings_export(app: AppHandle, ui: std::collections::BTreeMap<String, String>) -> CmdResult<Option<String>> {
    use tauri_plugin_dialog::DialogExt;
    let b = stillsuit_core::settings_io::export(ui).map_err(err)?;
    let text = serde_json::to_string_pretty(&b).map_err(err)?;
    let name = stillsuit_core::settings_io::file_name();
    let picked = async_runtime::spawn_blocking(move || {
        app.dialog().file().set_title("Export STILLSUIT settings").set_file_name(name).add_filter("STILLSUIT settings", &["json"]).blocking_save_file()
    })
    .await
    .map_err(err)?;
    let Some(f) = picked else { return Ok(None) };
    let path = f.into_path().map_err(err)?;
    std::fs::write(&path, text).map_err(err)?;
    Ok(Some(path.display().to_string()))
}

/// Lets the user pick a settings file and tells what importing it would change (nothing is written yet).
#[tauri::command]
async fn settings_open(app: AppHandle) -> CmdResult<Option<SettingsFile>> {
    use tauri_plugin_dialog::DialogExt;
    let picked = async_runtime::spawn_blocking(move || {
        app.dialog().file().set_title("Import STILLSUIT settings").add_filter("STILLSUIT settings", &["json"]).blocking_pick_file()
    })
    .await
    .map_err(err)?;
    let Some(f) = picked else { return Ok(None) };
    let path = f.into_path().map_err(err)?.display().to_string();
    let b = read_settings(&path)?;
    let changes = stillsuit_core::settings_io::preview(&b);
    Ok(Some(SettingsFile { path, app_version: b.app_version, created: b.created, changes, ui: b.ui }))
}

/// Imports the chosen files of a settings file (read again, checked again). Returns the backup folder of the
/// replaced files, if any.
#[tauri::command]
async fn settings_import(path: String, only: Vec<String>) -> CmdResult<Option<String>> {
    let b = read_settings(&path)?;
    let backup = stillsuit_core::settings_io::apply(&b, &only).map_err(err)?;
    stillsuit_core::diag::log("info", &format!("settings imported: {} file(s)", only.len()));
    Ok(backup.map(|p| p.display().to_string()))
}

#[derive(Serialize)]
struct MoneyPage {
    list: serde_json::Value,
    more: bool,
}

/// An older page of the credit history (page 0 comes with the overview). Each page is one market request.
#[tauri::command]
async fn market_money(state: State<'_, AppState>, name: String, page: u32) -> CmdResult<MoneyPage> {
    let (name, p) = profile(Some(&name))?;
    let s = session(&state, &name, &p, false).await?;
    let (list, more) = stillsuit_core::market::money_page(&s, page, false).await.map_err(err)?;
    Ok(MoneyPage { list, more })
}

#[derive(Serialize)]
struct MarketResource {
    orders: serde_json::Value,
    stats: serde_json::Value,
}

/// One resource: its open orders and daily statistics.
#[tauri::command]
async fn market_resource(state: State<'_, AppState>, name: String, resource: String, fresh: bool, shard: Option<String>) -> CmdResult<MarketResource> {
    use stillsuit_core::market;
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    let orders = market::orders(&s, &resource, fresh).await.map_err(err)?;
    let stats = market::stats(&s, &resource, fresh).await.unwrap_or(serde_json::Value::Null);
    Ok(MarketResource { orders, stats })
}

// ---- rankings (MMO leaderboards) ----

#[derive(Serialize)]
struct RankingsView {
    seasons: Vec<stillsuit_core::leaderboard::Season>,
    season: String,
    username: String,
    /// The player's result this season; `None` when not ranked.
    me: Option<stillsuit_core::leaderboard::Standing>,
    /// The player's results in every season, oldest first.
    history: Vec<stillsuit_core::leaderboard::Standing>,
    /// Where `page` starts (counted from 0): around the player, else at the top.
    offset: u64,
    page: stillsuit_core::leaderboard::Page,
    /// The first ten of the board (the bars are measured against the first).
    top: Vec<stillsuit_core::leaderboard::Entry>,
}

/// A board as it first opens: the seasons, the player's place and history, and the page around that place.
/// `season` `None`: the newest. Answers are reused for 5 minutes; `fresh` asks again.
#[tauri::command]
async fn rankings_get(state: State<'_, AppState>, name: String, mode: String, season: Option<String>, fresh: bool) -> CmdResult<RankingsView> {
    use stillsuit_core::leaderboard as lb;
    let (name, p) = profile(Some(&name))?;
    if p.kind != stillsuit_core::profile::Kind::Mmo {
        return Err("rankings exist on the official MMO only".into());
    }
    let s = session(&state, &name, &p, false).await?;
    let seasons = lb::seasons(&s).await.map_err(err)?;
    let season = match season {
        Some(x) => x,
        None => seasons.first().map(|x| x.id.clone()).ok_or("the server lists no seasons")?,
    };
    let username = s.me().await.map_err(err)?.username;
    let me = lb::standing(&s, &mode, &season, &username, fresh).await.map_err(err)?;
    let history = lb::history(&s, &mode, &username).await.unwrap_or_default();
    // The count comes with a page: read the top first when the place is unknown or near it.
    let mut offset = 0;
    let mut page = lb::page(&s, &mode, &season, 0, fresh).await.map_err(err)?;
    let top = page.entries.iter().take(10).cloned().collect();
    if let Some(m) = &me {
        let o = lb::centred_offset(m.rank, page.count);
        if o > 0 {
            page = lb::page(&s, &mode, &season, o, fresh).await.map_err(err)?;
            offset = o;
        }
    }
    Ok(RankingsView { seasons, season, username, me, history, offset, page, top })
}

/// Another page of a board while scrolling.
#[tauri::command]
async fn rankings_page(state: State<'_, AppState>, name: String, mode: String, season: String, offset: u64) -> CmdResult<stillsuit_core::leaderboard::Page> {
    let (name, p) = profile(Some(&name))?;
    let s = session(&state, &name, &p, false).await?;
    stillsuit_core::leaderboard::page(&s, &mode, &season, offset, false).await.map_err(err)
}

// ---- diagnostics ----

#[derive(Serialize)]
struct DiagView {
    info: stillsuit_core::diag::Diagnostics,
    text: String,
}

/// Version, system, folders, profiles (no secrets) and the last log lines, also as text for a bug report.
#[tauri::command]
fn diag_get(app: AppHandle) -> DiagView {
    let info = stillsuit_core::diag::collect(&app.package_info().version.to_string(), |name| {
        use stillsuit_core::secrets::SecretStore;
        ["password", "token"].iter().any(|w| Keyring.get(&stillsuit_core::secrets::profile_key(name, w)).ok().flatten().is_some())
    });
    let text = stillsuit_core::diag::as_text(&info);
    DiagView { info, text }
}

/// A problem the UI noticed (an uncaught error), for the log file.
#[tauri::command]
fn diag_log(level: String, message: String) {
    let level = if level == "error" || level == "warn" { level } else { "info".into() };
    stillsuit_core::diag::log(&level, &format!("ui: {}", message.chars().take(2000).collect::<String>()));
}

// ---- history ----

/// Recorded values of a profile since `since` (unix seconds), per metric.
#[tauri::command]
fn history_get(recorder: State<'_, history::Recorder>, name: String, metrics: Vec<String>, since: i64) -> std::collections::BTreeMap<String, Vec<(i64, f64)>> {
    recorder.since(&name, &metrics, since)
}

// ---- empire ----

/// A summary of every own room of the profile's player, one part per shard with rooms (one part on private servers).
#[tauri::command]
async fn empire_get(state: State<'_, AppState>, name: String) -> CmdResult<Vec<stillsuit_core::empire::Empire>> {
    let (name, p) = profile(Some(&name))?;
    let s = session(&state, &name, &p, false).await?;
    stillsuit_core::empire::load_all(&s).await.map_err(err)
}

/// The player's global power level and power creeps.
#[tauri::command]
async fn power_get(state: State<'_, AppState>, name: String) -> CmdResult<stillsuit_core::power::PowerView> {
    let (name, p) = profile(Some(&name))?;
    let s = session(&state, &name, &p, false).await?;
    stillsuit_core::power::load(&s).await.map_err(err)
}

// ---- world map ----

#[derive(Serialize)]
struct WorldInfo {
    shard: Option<String>,
    /// Size in rooms.
    width: i64,
    height: i64,
    username: String,
    /// The player's rooms on the shard, to start the map at.
    own: Vec<String>,
}

/// What the world map needs to start: the world's size, who the player is and where their rooms are.
#[tauri::command]
async fn world_info(state: State<'_, AppState>, name: String, shard: Option<String>) -> CmdResult<WorldInfo> {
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
    })
}

/// One block of 20 × 20 rooms of the map (kept 15 minutes; `fresh` asks again).
#[tauri::command]
async fn world_block(state: State<'_, AppState>, name: String, shard: Option<String>, bx: i32, by: i32, fresh: bool) -> CmdResult<Vec<stillsuit_core::worldmap::MapRoom>> {
    let (name, p) = profile(Some(&name))?;
    let s = session(&state, &name, &p, false).await?;
    let s = s.on_shard(shard);
    stillsuit_core::worldmap::block(&s, bx, by, fresh).await.map_err(err)
}

/// Sources and the like of one room (read once per session).
#[tauri::command]
async fn world_room(state: State<'_, AppState>, name: String, shard: Option<String>, room: String) -> CmdResult<stillsuit_core::worldmap::RoomFacts> {
    let (name, p) = profile(Some(&name))?;
    let s = session(&state, &name, &p, false).await?;
    let s = s.on_shard(shard);
    stillsuit_core::worldmap::room_facts(&s, &room).await.map_err(err)
}

/// A player's World and Power rank this season (kept 5 minutes).
#[tauri::command]
async fn world_ranks(state: State<'_, AppState>, name: String, username: String) -> CmdResult<stillsuit_core::worldmap::Ranks> {
    let (name, p) = profile(Some(&name))?;
    let s = session(&state, &name, &p, false).await?;
    stillsuit_core::worldmap::ranks(&s, &username).await.map_err(err)
}

// ---- acting in a room ----

/// A room action by hand (flag, construction site, safe mode, unclaim, destroy, suicide, first spawn, respawn).
/// Intents act in the next tick.
#[tauri::command]
async fn room_action(state: State<'_, AppState>, name: String, shard: Option<String>, action: stillsuit_core::actions::RoomAction) -> CmdResult<()> {
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    stillsuit_core::actions::run(&s, &action).await.map(|_| ()).map_err(err)
}

/// "normal", "lost" or "empty" (no spawn yet).
#[tauri::command]
async fn world_status(state: State<'_, AppState>, name: String, shard: Option<String>) -> CmdResult<String> {
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    stillsuit_core::actions::world_status(&s).await.map_err(err)
}

/// A free flag name from the server.
#[tauri::command]
async fn flag_name(state: State<'_, AppState>, name: String, shard: Option<String>) -> CmdResult<String> {
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    stillsuit_core::actions::flag_name(&s).await.map_err(err)
}

// ---- official stats ----

/// One of the server's own statistics per room over 8, 180 or 1440 minutes a value (kept 5 minutes; `fresh` asks again).
#[tauri::command]
async fn overview_get(state: State<'_, AppState>, name: String, interval: u32, stat: String, fresh: bool) -> CmdResult<stillsuit_core::overview::Overview> {
    let (name, p) = profile(Some(&name))?;
    let s = session(&state, &name, &p, false).await?;
    stillsuit_core::overview::load(&s, interval, &stat, fresh).await.map_err(err)
}

// ---- shards ----

#[derive(Serialize)]
struct ShardsView {
    /// The shard things start on (the profile's, or the one with the most rooms); none on private servers.
    start: Option<String>,
    shards: Vec<stillsuit_core::shards::ShardUse>,
}

/// The profile's shards (MMO): rooms, CPU, whether in use, colour. Empty on private servers.
#[tauri::command]
async fn shards_get(state: State<'_, AppState>, name: String) -> CmdResult<ShardsView> {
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
fn shard_color_set(name: String, shard: String, color: Option<String>) -> CmdResult<()> {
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

// ---- memory ----

/// Memory at `path` of the profile's player (all of it for an empty path).
#[tauri::command]
async fn memory_get(state: State<'_, AppState>, name: String, path: String, shard: Option<String>) -> CmdResult<serde_json::Value> {
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    stillsuit_core::memory::read(&s, path.trim()).await.map_err(err)
}

// ---- an object's memory, for the room view ----

#[derive(Serialize)]
struct MemoryEntry {
    path: String,
    value: serde_json::Value,
}

#[derive(Serialize)]
struct ObjectMemory {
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
async fn object_memory(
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
            let key = format!("{name}|{}|{path}", shard.as_deref().unwrap_or(""));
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
async fn memory_kinds(fb: State<'_, Fishbowl>, name: String) -> CmdResult<Vec<String>> {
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
fn open_memory(app: AppHandle, name: String, shard: Option<String>, path: String) -> CmdResult<()> {
    app.emit("open-memory", serde_json::json!({ "profile": name, "shard": shard, "path": path })).map_err(err)?;
    show_main(&app);
    Ok(())
}

/// Sets a memory path, or deletes it when `value` is absent. Acts in the player's next tick.
#[tauri::command]
async fn memory_set(state: State<'_, AppState>, name: String, path: String, value: Option<serde_json::Value>, shard: Option<String>) -> CmdResult<()> {
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    stillsuit_core::memory::write(&s, path.trim(), value.as_ref()).await.map_err(err)
}

#[tauri::command]
async fn segment_get(state: State<'_, AppState>, name: String, segment: u8, shard: Option<String>) -> CmdResult<Option<String>> {
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    stillsuit_core::memory::segment_read(&s, segment).await.map_err(err)
}

#[tauri::command]
async fn segment_set(state: State<'_, AppState>, name: String, segment: u8, data: String, shard: Option<String>) -> CmdResult<()> {
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    stillsuit_core::memory::segment_write(&s, segment, &data).await.map_err(err)
}

// ---- console ----

#[derive(Clone, Serialize)]
struct ConsoleEvent {
    profile: String,
    event: SocketEvent,
}

/// Starts following one profile's console (and CPU); replaces a running subscription.
#[tauri::command]
async fn console_start(app: AppHandle, state: State<'_, AppState>, name: String) -> CmdResult<String> {
    if let Some(h) = state.console.lock().await.take() {
        h.abort();
    }
    let (name, p) = profile(Some(&name))?;
    let sess = session(&state, &name, &p, true).await?;
    let me = sess.me().await.map_err(err)?;
    let mut stream = socket::connect(&p.url, &sess.token, &me.id).await.map_err(err)?;
    let profile_name = name.clone();
    let handle = async_runtime::spawn(async move {
        // While connected, the History tab's values are recorded too (see history.rs).
        let mut slow = tokio::time::interval(history::SLOW_EVERY);
        loop {
            tokio::select! {
                event = stream.events.recv() => {
                    let Some(event) = event else { break };
                    // Structured bot events (e.g. stats with the bucket) also go out on their own.
                    if let SocketEvent::Log { lines, .. } = &event {
                        for e in lines.iter().map(|l| from_console_line("log", l)).filter(|e| e.source == Source::Bot) {
                            let _ = app.emit("bot-event", BotEvent { profile: profile_name.clone(), event: e });
                        }
                    }
                    if let SocketEvent::Cpu { shard, cpu, memory } = &event {
                        app.state::<history::Recorder>().cpu(&profile_name, shard.as_deref(), *cpu, *memory);
                    }
                    let _ = app.emit("console", ConsoleEvent { profile: profile_name.clone(), event });
                }
                _ = slow.tick() => {
                    history::sample_slow(&app.state::<history::Recorder>(), &profile_name, &sess).await;
                }
            }
        }
    });
    *state.console.lock().await = Some(handle);
    Ok(me.username)
}

#[derive(Clone, Serialize)]
struct BotEvent {
    profile: String,
    event: Event,
}

// ---- voice ----

#[tauri::command]
async fn voice_view(voice: State<'_, VoiceRuntime>) -> CmdResult<VoiceView> {
    Ok(voice.view().await)
}

#[tauri::command]
async fn voice_watch(app: AppHandle, voice: State<'_, VoiceRuntime>, name: String) -> CmdResult<VoiceView> {
    voice.start(&app, &name).await?;
    Ok(voice.view().await)
}

#[tauri::command]
async fn voice_stop(voice: State<'_, VoiceRuntime>) -> CmdResult<()> {
    voice.stop().await;
    Ok(())
}

fn set_muted(app: &AppHandle, muted: bool) {
    app.state::<VoiceRuntime>().speaker.set_muted(muted);
    if let Some(item) = app.try_state::<MuteItem>() {
        let _ = item.0.set_checked(muted);
    }
    let _ = app.emit("voice-muted", muted);
}

#[tauri::command]
fn voice_mute(app: AppHandle, muted: bool) {
    set_muted(&app, muted);
}

#[tauri::command]
fn voice_test(voice: State<'_, VoiceRuntime>, text: String) -> bool {
    voice.speaker.say(10, &text)
}

// ---- console commands: shipped ones, own ones (commands.toml), import and export ----

#[derive(Serialize)]
struct ConsoleCommands {
    shipped: Vec<stillsuit_core::console_cmds::Command>,
    own: Vec<stillsuit_core::console_cmds::Command>,
}

#[tauri::command]
fn commands_get() -> CmdResult<ConsoleCommands> {
    Ok(ConsoleCommands { shipped: stillsuit_core::console_cmds::shipped(), own: stillsuit_core::console_cmds::own().map_err(err)? })
}

#[tauri::command]
fn commands_save(own: Vec<stillsuit_core::console_cmds::Command>) -> CmdResult<()> {
    stillsuit_core::console_cmds::save(&own).map_err(err)
}

/// Writes the own commands to a file the user picks; returns its path (none when cancelled).
#[tauri::command]
async fn commands_export(app: AppHandle) -> CmdResult<Option<String>> {
    use tauri_plugin_dialog::DialogExt;
    let own = stillsuit_core::console_cmds::own().map_err(err)?;
    let text = stillsuit_core::console_cmds::export(&own).map_err(err)?;
    let picked = async_runtime::spawn_blocking(move || {
        app.dialog().file().set_title("Export console commands").set_file_name("stillsuit-commands.json").add_filter("STILLSUIT commands", &["json"]).blocking_save_file()
    })
    .await
    .map_err(err)?;
    let Some(p) = picked.and_then(|p| p.into_path().ok()) else { return Ok(None) };
    std::fs::write(&p, text).map_err(err)?;
    Ok(Some(p.display().to_string()))
}

#[derive(Serialize)]
struct CommandsImported {
    added: usize,
    replaced: usize,
    own: Vec<stillsuit_core::console_cmds::Command>,
}

/// Reads a commands file the user picks and adds its commands to the own ones (same name: replaced).
#[tauri::command]
async fn commands_import(app: AppHandle) -> CmdResult<Option<CommandsImported>> {
    use tauri_plugin_dialog::DialogExt;
    let picked = async_runtime::spawn_blocking(move || {
        app.dialog().file().set_title("Import console commands").add_filter("STILLSUIT commands", &["json"]).blocking_pick_file()
    })
    .await
    .map_err(err)?;
    let Some(p) = picked.and_then(|p| p.into_path().ok()) else { return Ok(None) };
    let meta = std::fs::metadata(&p).map_err(err)?;
    if meta.len() > 2_000_000 {
        return Err("that file is too large for a commands file".into());
    }
    let text = std::fs::read_to_string(&p).map_err(err)?;
    let imported = stillsuit_core::console_cmds::import(&text).map_err(err)?;
    let mut own = stillsuit_core::console_cmds::own().map_err(err)?;
    let (added, replaced) = stillsuit_core::console_cmds::merge(&mut own, imported);
    stillsuit_core::console_cmds::save(&own).map_err(err)?;
    Ok(Some(CommandsImported { added, replaced, own }))
}

// ---- Piper voices, downloaded on request into STILLSUIT's data folder ----

#[tauri::command]
fn piper_status() -> stillsuit_core::piper::Status {
    stillsuit_core::piper::status()
}

#[derive(Clone, Serialize)]
struct PiperProgress {
    /// "piper" or a voice id.
    what: String,
    done: u64,
    total: u64,
}

/// A progress callback that sends `piper-progress` events, at most one per percent.
fn piper_progress(app: &AppHandle, what: &str) -> impl FnMut(u64, u64) + Send {
    let (app, what) = (app.clone(), what.to_string());
    let mut last = u64::MAX;
    move |done, total| {
        let pct = done * 100 / total.max(1);
        if pct != last {
            last = pct;
            let _ = app.emit("piper-progress", PiperProgress { what: what.clone(), done, total });
        }
    }
}

/// Downloads Piper (the program, about 26 MB) into the data folder.
#[tauri::command]
async fn piper_install(app: AppHandle) -> CmdResult<stillsuit_core::piper::Status> {
    stillsuit_core::piper::install(&mut piper_progress(&app, "piper")).await.map_err(err)?;
    stillsuit_core::diag::log("info", "piper downloaded");
    Ok(stillsuit_core::piper::status())
}

/// Downloads a voice of the list.
#[tauri::command]
async fn piper_voice_install(app: AppHandle, id: String) -> CmdResult<stillsuit_core::piper::Status> {
    stillsuit_core::piper::install_voice(&id, &mut piper_progress(&app, &id)).await.map_err(err)?;
    stillsuit_core::diag::log("info", &format!("piper voice downloaded: {id}"));
    Ok(stillsuit_core::piper::status())
}

#[tauri::command]
fn piper_voice_remove(id: String) -> CmdResult<stillsuit_core::piper::Status> {
    stillsuit_core::piper::remove_voice(&id).map_err(err)?;
    Ok(stillsuit_core::piper::status())
}

/// Removes Piper and all its voices (the whole folder).
#[tauri::command]
fn piper_remove_all() -> CmdResult<stillsuit_core::piper::Status> {
    stillsuit_core::piper::remove_all().map_err(err)?;
    Ok(stillsuit_core::piper::status())
}

/// Says `text` with one Piper voice, and waits until it is spoken.
#[tauri::command]
async fn piper_try(id: String, rate: Option<i32>, text: String) -> CmdResult<()> {
    async_runtime::spawn_blocking(move || stillsuit_core::piper::speak(Some(&id), rate, &text)).await.map_err(err)?.map_err(err)
}

// ---- voice rules, edited in the app ----

/// The voice rules a profile uses, and where they come from (its own file, the shared one, or the defaults).
#[tauri::command]
fn rules_get(name: String) -> CmdResult<stillsuit_core::rules::Editable> {
    let (name, _) = profile(Some(&name))?;
    stillsuit_core::rules::editable(&name).map_err(err)
}

/// The built-in default rules, to start over from.
#[tauri::command]
fn rules_defaults() -> CmdResult<stillsuit_core::rules::RuleFile> {
    stillsuit_core::rules::RuleFile::parse(stillsuit_core::rules::DEFAULT_RULES, std::path::Path::new("rules/default.toml")).map_err(err)
}

/// Checks and saves rules for the profile alone or for all profiles; voice that runs picks them up at once.
#[tauri::command]
async fn rules_save(app: AppHandle, voice: State<'_, VoiceRuntime>, name: String, all: bool, file: stillsuit_core::rules::RuleFile) -> CmdResult<String> {
    let (name, _) = profile(Some(&name))?;
    let path = stillsuit_core::rules::save(if all { None } else { Some(&name) }, &file).map_err(err)?;
    if let Some(running) = voice.running_profile().await {
        // The shared file only counts for a profile without its own.
        if running == name || (all && stillsuit_core::rules::editable(&running).is_ok_and(|e| e.scope == "all")) {
            voice.start(&app, &running).await?;
        }
    }
    stillsuit_core::diag::log("info", &format!("voice rules saved: {}", path.display()));
    Ok(path.display().to_string())
}

/// Says what a rule would say (sample values, or the groups of `line`), with the voice settings being edited.
#[tauri::command]
fn rules_try(voice: State<'_, VoiceRuntime>, rule: stillsuit_core::rules::Rule, line: Option<String>, config: stillsuit_core::rules::VoiceConfig) -> CmdResult<String> {
    let text = stillsuit_core::rules::try_text(&rule, line.as_deref()).map_err(err)?;
    voice.speaker.set_config(config);
    voice.speaker.say(10, &text);
    Ok(text)
}

/// Which lines a pattern matches: the last console lines of the profile (while voice runs for it) and `extra`.
#[tauri::command]
async fn rules_pattern(voice: State<'_, VoiceRuntime>, name: String, pattern: String, extra: Vec<String>) -> CmdResult<RulesPattern> {
    let mut lines = voice.recent_lines(&name);
    let recent = lines.len();
    lines.extend(extra.into_iter().filter(|l| !l.trim().is_empty()));
    let hits = stillsuit_core::rules::try_pattern(&pattern, &lines).map_err(err)?;
    Ok(RulesPattern { recent, hits })
}

#[derive(Serialize)]
struct RulesPattern {
    /// How many recent lines were tried (0 while voice does not run for the profile).
    recent: usize,
    hits: Vec<stillsuit_core::rules::PatternHit>,
}

#[tauri::command]
async fn console_stop(state: State<'_, AppState>) -> CmdResult<()> {
    if let Some(h) = state.console.lock().await.take() {
        h.abort();
    }
    Ok(())
}

#[tauri::command]
async fn console_exec(state: State<'_, AppState>, name: String, expression: String, shard: Option<String>) -> CmdResult<()> {
    let (name, p) = profile(Some(&name))?;
    let sess = session_on(&state, &name, &p, shard).await?;
    sess.console(&expression).await.map_err(err)
}

// ---- fishbowl ----

/// Opens the fishbowl window and starts it for `name` (default profile) unless it already runs.
#[tauri::command]
async fn fishbowl_open(app: AppHandle, fb: State<'_, Fishbowl>, name: Option<String>) -> CmdResult<()> {
    let status = fb.status().await;
    if status.profile.is_none() || (name.is_some() && name != status.profile) {
        fb.start(&app, name.as_deref(), None).await?;
    }
    fishbowl::open_window(&app).map_err(err)
}

/// Brings the main window back (it may be hidden in the tray), e.g. from the room view window.
#[tauri::command]
fn main_show(app: AppHandle) {
    show_main(&app);
}

#[tauri::command]
async fn fishbowl_start(app: AppHandle, fb: State<'_, Fishbowl>, name: Option<String>, shard: Option<String>) -> CmdResult<String> {
    fb.start(&app, name.as_deref(), shard.as_deref()).await
}

#[tauri::command]
async fn fishbowl_status(fb: State<'_, Fishbowl>) -> CmdResult<FishbowlStatus> {
    Ok(fb.status().await)
}

#[tauri::command]
fn fishbowl_lock(fb: State<'_, Fishbowl>, locked: bool) {
    fb.chooser.lock().unwrap().locked = locked;
}

#[tauri::command]
async fn fishbowl_pick(app: AppHandle, fb: State<'_, Fishbowl>, room: String) -> CmdResult<()> {
    fb.pick(&app, &room).await
}

/// Steps to a neighbour room: north, east, south or west.
#[tauri::command]
async fn fishbowl_step(app: AppHandle, fb: State<'_, Fishbowl>, dir: String) -> CmdResult<String> {
    let d = fishbowl::dir(&dir).ok_or("direction: north, east, south or west")?;
    fb.step(&app, d).await
}

#[tauri::command]
fn fishbowl_autopilot(app: AppHandle, fb: State<'_, Fishbowl>, on: bool) {
    fb.set_autopilot(&app, on);
}

#[tauri::command]
async fn fishbowl_map(fb: State<'_, Fishbowl>, radius: i32) -> CmdResult<Vec<fishbowl::MapCell>> {
    fb.map(radius).await
}

/// The weights behind each preset, for the settings panel.
#[tauri::command]
fn fishbowl_presets() -> Vec<(stillsuit_core::fishbowl::Preset, Option<stillsuit_core::fishbowl::Weights>)> {
    use stillsuit_core::fishbowl::Preset::*;
    [Balanced, Combat, Empire, Growth, Tour, Custom].into_iter().map(|p| (p, p.weights())).collect()
}

#[tauri::command]
fn fishbowl_config_get(fb: State<'_, Fishbowl>, profile: String) -> CmdResult<stillsuit_core::fishbowl::FishbowlConfig> {
    fb.config_of(&profile)
}

#[tauri::command]
async fn fishbowl_config_save(
    app: AppHandle,
    fb: State<'_, Fishbowl>,
    profile: String,
    config: stillsuit_core::fishbowl::FishbowlConfig,
) -> CmdResult<()> {
    fb.save_config(&app, &profile, config).await
}

#[tauri::command]
async fn fishbowl_terrain(fb: State<'_, Fishbowl>, room: String) -> CmdResult<String> {
    if !stillsuit_core::profile::valid_room_name(&room) {
        return Err(format!("invalid room name {room:?}"));
    }
    fb.terrain(&room).await
}

/// `srv://localhost/badge/<user>.svg` -> the server's badge SVG with CORS headers, so PixiJS can use it as a
/// WebGL texture. `srv://localhost/badge/<profile>/<user>.svg` reads it from that profile's server instead of the
/// fishbowl's (the Rankings tab). Only this one read-only endpoint is reachable; badges are kept for the session.
fn badge_scheme(app: &AppHandle, request: tauri::http::Request<Vec<u8>>, responder: tauri::UriSchemeResponder) {
    static KEPT: OnceLock<std::sync::Mutex<HashMap<String, Vec<u8>>>> = OnceLock::new();
    let fishbowl_host = app.state::<Fishbowl>().host.lock().unwrap().clone();
    let path = request.uri().path().to_string();
    async_runtime::spawn(async move {
        let reply = |status: u16, ctype: &str, body: Vec<u8>| {
            tauri::http::Response::builder()
                .status(status)
                .header("Content-Type", ctype)
                .header("Access-Control-Allow-Origin", "*")
                .body(body)
                .unwrap()
        };
        // The official map pictures: /map/<shard>/<room>.png.
        if let Some(rest) = path.strip_prefix("/map/").and_then(|p| p.strip_suffix(".png")) {
            let (shard, room) = rest.split_once('/').unwrap_or_default();
            return match stillsuit_core::worldmap::terrain_png(shard, room).await {
                Ok(png) => responder.respond(reply(200, "image/png", png)),
                Err(e) => responder.respond(reply(404, "text/plain", e.to_string().into_bytes())),
            };
        }
        let name_ok = |n: &str| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || "-_%.".contains(c));
        let rest = path.strip_prefix("/badge/").and_then(|p| p.strip_suffix(".svg")).unwrap_or_default();
        let (host, user) = match rest.split_once('/') {
            Some((prof, user)) if stillsuit_core::profile::valid_name(prof) => (profile(Some(prof)).ok().map(|(_, p)| p.url), user),
            Some(_) => (None, ""),
            None => (fishbowl_host, rest),
        };
        let Some(host) = host else {
            return responder.respond(reply(404, "text/plain", b"not found".to_vec()));
        };
        if !name_ok(user) {
            return responder.respond(reply(400, "text/plain", b"bad name".to_vec()));
        }
        let key = format!("{host}/{user}");
        let kept = KEPT.get_or_init(Default::default);
        if let Some(svg) = kept.lock().unwrap().get(&key).cloned() {
            return responder.respond(reply(200, "image/svg+xml", svg));
        }
        match Api::new(&host).badge_svg(user).await {
            Ok(svg) => {
                let mut k = kept.lock().unwrap();
                if k.len() > 2000 {
                    k.clear();
                }
                k.insert(key, svg.clone());
                responder.respond(reply(200, "image/svg+xml", svg))
            }
            Err(e) => responder.respond(reply(502, "text/plain", e.to_string().into_bytes())),
        }
    });
}

// ---- debug-only self-test hooks (STILLSUIT_SELFTEST=1); not compiled into release builds ----

#[cfg(debug_assertions)]
#[tauri::command]
fn dev_selftest() -> bool {
    std::env::var_os("STILLSUIT_SELFTEST").is_some()
}

#[cfg(debug_assertions)]
#[tauri::command]
fn dev_report(line: String) {
    println!("[selftest] {line}");
}

/// Debug builds: saves a PNG data URL to `$STILLSUIT_OUT` (default `out/`), for checking the drawing.
#[cfg(debug_assertions)]
#[tauri::command]
fn dev_snapshot(name: String, data_url: String) -> CmdResult<String> {
    use base64::Engine;
    let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    let b64 = data_url.strip_prefix("data:image/png;base64,").ok_or("expected a PNG data URL")?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(err)?;
    let dir = std::path::PathBuf::from(std::env::var("STILLSUIT_OUT").unwrap_or_else(|_| "out".into()));
    std::fs::create_dir_all(&dir).map_err(err)?;
    let path = dir.join(format!("{safe}.png"));
    std::fs::write(&path, bytes).map_err(err)?;
    Ok(path.display().to_string())
}

#[cfg(debug_assertions)]
#[tauri::command]
fn dev_bench_only() -> bool {
    std::env::var_os("STILLSUIT_BENCH_TEST").is_some()
}

#[cfg(debug_assertions)]
#[tauri::command]
fn dev_rooms_only() -> bool {
    std::env::var_os("STILLSUIT_ROOMS_TEST").is_some()
}

#[cfg(debug_assertions)]
#[tauri::command]
fn dev_setup_only() -> bool {
    std::env::var_os("STILLSUIT_SETUP_TEST").is_some()
}

#[cfg(debug_assertions)]
#[tauri::command]
fn dev_update_only() -> bool {
    std::env::var_os("STILLSUIT_UPDATE_ENDPOINT").is_some()
}

#[cfg(debug_assertions)]
#[tauri::command]
fn dev_fishbowl_bench() -> bool {
    std::env::var_os("STILLSUIT_FISHBOWL_BENCH").is_some()
}

#[cfg(debug_assertions)]
#[tauri::command]
fn dev_quit(app: AppHandle) {
    app.exit(0);
}

// ---- tray ----

fn notify(app: &AppHandle, body: &str) {
    let _ = app.notification().builder().title("STILLSUIT").body(body).show();
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn tray_action(app: &AppHandle, id: &str) {
    let app = app.clone();
    let id = id.to_string();
    async_runtime::spawn(async move {
        let default = match profile(None) {
            Ok((n, _)) => n,
            Err(e) => return notify(&app, &e),
        };
        let result = match id.as_str() {
            "up" => server_action(&default, true).await,
            "down" => server_action(&default, false).await,
            _ => return,
        };
        notify(&app, &result.unwrap_or_else(|e| format!("Failed: {e}")));
        let _ = app.emit("refresh", ());
    });
}

/// Polls the default profile without login, keeps the tray tooltip current and notifies when the server
/// goes down or comes back.
fn watch(app: AppHandle) {
    async_runtime::spawn(async move {
        let mut last: Option<bool> = None;
        loop {
            if let Ok((name, p)) = profile(None) {
                let s = public_status(&p).await;
                let tip = match (s.reachable, s.tick_ms) {
                    (true, Some(t)) => format!("STILLSUIT · {name}: up, {t:.0} ms/tick"),
                    (true, None) => format!("STILLSUIT · {name}: up"),
                    (false, _) => format!("STILLSUIT · {name}: not reachable"),
                };
                if let Some(tray) = app.tray_by_id(TRAY_ID) {
                    let _ = tray.set_tooltip(Some(&tip));
                }
                if last.is_some() && last != Some(s.reachable) {
                    notify(&app, &if s.reachable { format!("{name}: server is up") } else { format!("{name}: server is not reachable") });
                    let _ = app.emit("refresh", ());
                }
                last = Some(s.reachable);
            }
            tokio::time::sleep(WATCH_EVERY).await;
        }
    });
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    let mute = CheckMenuItem::with_id(app, "mute", "Mute voice", true, false, None::<&str>)?;
    app.manage(MuteItem(mute.clone()));
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "show", "Show STILLSUIT", true, None::<&str>)?,
            &MenuItem::with_id(app, "fishbowl", "Room view window", true, None::<&str>)?,
            &MenuItem::with_id(app, "update", "Check for updates", true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "up", "Start server", true, None::<&str>)?,
            &MenuItem::with_id(app, "down", "Stop server", true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &mute,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?,
        ],
    )?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("STILLSUIT")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main(app),
            "update" => {
                let app = app.clone();
                async_runtime::spawn(async move { update::check_and_announce(&app, false).await });
            }
            "fishbowl" => {
                let app = app.clone();
                async_runtime::spawn(async move {
                    let fb = app.state::<Fishbowl>();
                    if fb.status().await.profile.is_none() {
                        if let Err(e) = fb.start(&app, None, None).await {
                            return notify(&app, &format!("Fishbowl: {e}"));
                        }
                    }
                    let _ = fishbowl::open_window(&app);
                });
            }
            "quit" => {
                app.state::<history::Recorder>().flush();
                app.exit(0);
            }
            "mute" => {
                let muted = !app.state::<VoiceRuntime>().speaker.muted();
                set_muted(app, muted);
            }
            id => tray_action(app, id),
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(Fishbowl::default())
        .manage(history::Recorder::default())
        .manage(bench::BenchState::default())
        .manage(scenarios::ScenarioRunner::default())
        .register_asynchronous_uri_scheme_protocol("srv", |ctx, request, responder| {
            badge_scheme(ctx.app_handle(), request, responder)
        })
        .manage(AppState::default())
        .setup(|app| {
            stillsuit_core::diag::log(
                "info",
                &format!("STILLSUIT {} started on {} ({})", app.package_info().version, stillsuit_core::diag::os_name(), std::env::consts::ARCH),
            );
            app.manage(VoiceRuntime::new(app.handle().clone()));
            build_tray(app)?;
            // Release builds look for a new version once at start, quietly.
            #[cfg(not(debug_assertions))]
            {
                let handle = app.handle().clone();
                async_runtime::spawn(async move { update::check_and_announce(&handle, true).await });
            }
            watch(app.handle().clone());
            #[cfg(debug_assertions)]
            if dev_fishbowl_bench() {
                let handle = app.handle().clone();
                async_runtime::spawn(async move {
                    let fb = handle.state::<Fishbowl>();
                    let profile = std::env::var("STILLSUIT_FISHBOWL_PROFILE").ok();
                    match fb.start(&handle, profile.as_deref(), None).await {
                        Ok(_) => {
                            let _ = fishbowl::open_window(&handle);
                        }
                        Err(e) => println!("[bench] {{\"error\":{e:?}}}"),
                    }
                });
            }
            // Voice follows the default profile from the start, if it has a login.
            if let Ok((name, p)) = profile(None) {
                if p.auth != Auth::None {
                    let handle = app.handle().clone();
                    async_runtime::spawn(async move {
                        if let Err(e) = handle.state::<VoiceRuntime>().start(&handle, &name).await {
                            let _ = handle.emit("voice-error", e);
                        }
                    });
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window keeps the app in the tray.
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "fishbowl" {
                    // Closing the room view window really closes it, but the chooser keeps running: the room view in
                    // the Control tab follows it too.
                    return;
                }
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(handlers())
        .run(tauri::generate_context!())
        .expect("error while running STILLSUIT");
}

#[cfg(debug_assertions)]
fn handlers() -> impl Fn(tauri::ipc::Invoke) -> bool {
    tauri::generate_handler![
        profiles,
        status,
        run_doctor,
        server_up,
        server_down,
        console_start,
        console_stop,
        console_exec,
        voice_view,
        voice_watch,
        voice_stop,
        voice_mute,
        voice_test,
        rules_get,
        rules_defaults,
        rules_save,
        rules_try,
        rules_pattern,
        piper_status,
        piper_install,
        piper_voice_install,
        piper_voice_remove,
        piper_remove_all,
        piper_try,
        commands_get,
        commands_save,
        commands_export,
        commands_import,
        scenarios::scenario_list,
        scenarios::scenario_init,
        scenarios::scenario_reports,
        scenarios::scenario_running,
        scenarios::scenario_run,
        update::update_check,
        bench::bots_list,
        bench::bot_get,
        bench::bot_remove,
        bench::bot_detect,
        bench::bot_save,
        bench::bot_delete_entry,
        bench::bench_list,
        bench::bench_scores,
        bench::bench_server_status,
        bench::bench_server,
        bench::bench_run,
        update::update_install,
        setup::first_run,
        setup::profile_details,
        setup::profile_save,
        setup::profile_delete,
        setup::profile_default,
        setup::profile_login,
        setup::profile_logout,
        setup::account_create,
        setup::local_status,
        setup::local_setup,
        setup::docker_checks,
        setup::build_test,
        setup::pick_folder,
        setup::pick_file,
        setup::open_url,
        setup::links_list,
        empire_get,
        power_get,
        world_info,
        world_block,
        world_room,
        world_ranks,
        room_action,
        world_status,
        flag_name,
        overview_get,
        shards_get,
        shard_color_set,
        history_get,
        diag_get,
        diag_log,
        market_overview,
        market_resource,
        market_trade,
        market_terminal,
        settings_export,
        settings_open,
        settings_import,
        object_memory,
        memory_kinds,
        open_memory,
        market_money,
        rankings_get,
        rankings_page,
        memory_get,
        memory_set,
        segment_get,
        segment_set,
        setup::ui_prefs_get,
        setup::ui_prefs_save,
        setup::open_web_window,
        setup::api_examples,
        fishbowl_open,
        main_show,
        fishbowl_start,
        fishbowl_status,
        fishbowl_lock,
        fishbowl_pick,
        fishbowl_step,
        fishbowl_autopilot,
        fishbowl_map,
        fishbowl_presets,
        fishbowl_config_get,
        fishbowl_config_save,
        fishbowl_terrain,
        dev_selftest,
        dev_fishbowl_bench,
        update::dev_update_download,
        dev_update_only,
        dev_setup_only,
        dev_rooms_only,
        dev_bench_only,
        dev_snapshot,
        dev_report,
        dev_quit
    ]
}

#[cfg(not(debug_assertions))]
fn handlers() -> impl Fn(tauri::ipc::Invoke) -> bool {
    tauri::generate_handler![
        profiles,
        status,
        run_doctor,
        server_up,
        server_down,
        console_start,
        console_stop,
        console_exec,
        voice_view,
        voice_watch,
        voice_stop,
        voice_mute,
        voice_test,
        rules_get,
        rules_defaults,
        rules_save,
        rules_try,
        rules_pattern,
        piper_status,
        piper_install,
        piper_voice_install,
        piper_voice_remove,
        piper_remove_all,
        piper_try,
        commands_get,
        commands_save,
        commands_export,
        commands_import,
        scenarios::scenario_list,
        scenarios::scenario_init,
        scenarios::scenario_reports,
        scenarios::scenario_running,
        scenarios::scenario_run,
        update::update_check,
        bench::bots_list,
        bench::bot_get,
        bench::bot_remove,
        bench::bot_detect,
        bench::bot_save,
        bench::bot_delete_entry,
        bench::bench_list,
        bench::bench_scores,
        bench::bench_server_status,
        bench::bench_server,
        bench::bench_run,
        update::update_install,
        setup::first_run,
        setup::profile_details,
        setup::profile_save,
        setup::profile_delete,
        setup::profile_default,
        setup::profile_login,
        setup::profile_logout,
        setup::account_create,
        setup::local_status,
        setup::local_setup,
        setup::docker_checks,
        setup::build_test,
        setup::pick_folder,
        setup::pick_file,
        setup::open_url,
        setup::links_list,
        empire_get,
        power_get,
        world_info,
        world_block,
        world_room,
        world_ranks,
        room_action,
        world_status,
        flag_name,
        overview_get,
        shards_get,
        shard_color_set,
        history_get,
        diag_get,
        diag_log,
        market_overview,
        market_resource,
        market_trade,
        market_terminal,
        settings_export,
        settings_open,
        settings_import,
        object_memory,
        memory_kinds,
        open_memory,
        market_money,
        rankings_get,
        rankings_page,
        memory_get,
        memory_set,
        segment_get,
        segment_set,
        setup::ui_prefs_get,
        setup::ui_prefs_save,
        setup::open_web_window,
        setup::api_examples,
        fishbowl_open,
        main_show,
        fishbowl_start,
        fishbowl_status,
        fishbowl_lock,
        fishbowl_pick,
        fishbowl_step,
        fishbowl_autopilot,
        fishbowl_map,
        fishbowl_presets,
        fishbowl_config_get,
        fishbowl_config_save,
        fishbowl_terrain
    ]
}
