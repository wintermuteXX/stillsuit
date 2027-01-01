//! STILLSUIT desktop app: tray, control window and the fixed list of commands the UI may call.
//! All server access, Docker control and secrets stay in Rust (stillsuit-core); the UI runs no shell commands.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bench;
mod files;
mod fishbowl;
mod history;
mod local_servers;
mod mybots_cmd;
mod market;
mod memory;
mod piper;
mod results;
mod scenarios;
mod sessions;
mod setup;
mod update;
mod voice;
mod voice_rules;
mod world;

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
use sessions::{LoginOf, Since};
use voice::{VoiceRuntime, VoiceView};

/// The tray's "Mute voice" entry, kept to mirror mute changes made in the window.
struct MuteItem(CheckMenuItem<Wry>);
use tauri_plugin_notification::NotificationExt;

const TRAY_ID: &str = "main";
const WATCH_EVERY: Duration = Duration::from_secs(15);

#[derive(Default)]
struct AppState {
    sessions: sessions::Sessions,
    console: Newest,
    /// Whose console is followed, and the login it was made with.
    console_of: std::sync::Mutex<Option<(String, LoginOf)>>,
}

/// One background task at a time, the one asked for last. Starting takes a while (login, connecting): a start that is
/// overtaken by a newer one or by a stop meanwhile ends at once, instead of going on beside it.
#[derive(Default)]
struct Newest(std::sync::Mutex<(u64, Option<JoinHandle<()>>)>);

impl Newest {
    /// Ends the running task and makes every start still under way void. The number is for [`Newest::keep`].
    fn begin(&self) -> u64 {
        let mut now = self.0.lock().unwrap();
        now.0 += 1;
        if let Some(h) = now.1.take() {
            h.abort();
        }
        now.0
    }

    /// Keeps the task of the start with this number; ends it if that start was overtaken.
    fn keep(&self, start: u64, task: JoinHandle<()>) {
        let mut now = self.0.lock().unwrap();
        if now.0 == start {
            now.1 = Some(task);
        } else {
            task.abort();
        }
    }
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
    state.sessions.get(name, p, fresh, &Keyring).await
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

#[derive(Serialize, specta::Type)]
struct ProfileView {
    name: String,
    kind: Kind,
    url: String,
    shard: Option<String>,
    branch: String,
    login: bool,
    local: bool,
    /// A local server STILLSUIT runs itself (its own compose file in the data folder).
    managed: bool,
    is_default: bool,
    /// Asks the game's console for the CPU bucket (see `history::ask_bucket`).
    record_bucket: bool,
}

#[tauri::command]

#[specta::specta]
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
            managed: p.is_managed(),
            is_default: all.default.as_deref() == Some(name),
            record_bucket: p.record_bucket,
        })
        .collect())
}

// ---- status ----

#[derive(Serialize, Default, specta::Type)]
struct Status {
    reachable: bool,
    error: Option<String>,
    protocol: Option<u64>,
    users: Option<u64>,
    /// The server package's version (private servers report it).
    package_version: Option<String>,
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
            s.package_version = v.package;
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

/// Installed server package versions read from local containers (profile → when, version), for a few minutes:
/// the status is asked every 10 seconds and `docker compose exec` is not free.
static LOCAL_VERSIONS: std::sync::Mutex<std::collections::BTreeMap<String, (std::time::Instant, Option<String>)>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// The local server's package version when its `/api/version` leaves it out (screepsmod-admin-utils does).
async fn local_version(name: &str, p: &Profile) -> Option<String> {
    if let Some((at, v)) = LOCAL_VERSIONS.lock().unwrap().get(name) {
        if at.elapsed() < std::time::Duration::from_secs(600) {
            return v.clone();
        }
    }
    let q = p.clone();
    let v = async_runtime::spawn_blocking(move || server::installed_version(&q)).await.ok().flatten();
    LOCAL_VERSIONS.lock().unwrap().insert(name.to_string(), (std::time::Instant::now(), v.clone()));
    v
}

#[tauri::command]

#[specta::specta]
async fn status(state: State<'_, AppState>, name: String) -> CmdResult<Status> {
    let (name, p) = profile(Some(&name))?;
    let mut s = public_status(&p).await;
    if s.reachable && s.package_version.is_none() && p.kind == Kind::Local {
        s.package_version = local_version(&name, &p).await;
    }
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

/// What STILLSUIT asked the profile's server lately (the status line's graph). Asks the server nothing.
#[tauri::command]
#[specta::specta]
fn request_usage(name: String) -> CmdResult<stillsuit_core::ratelimit::Usage> {
    let (_, p) = profile(Some(&name))?;
    Ok(stillsuit_core::ratelimit::usage(&p.url))
}

#[tauri::command]

#[specta::specta]
async fn run_doctor(name: String) -> CmdResult<Vec<Check>> {
    let (name, p) = profile(Some(&name))?;
    Ok(doctor::run(&name, &p, &Keyring, &RealSystem).await)
}

// ---- server ----

async fn server_action(name: &str, up: bool) -> CmdResult<String> {
    let (name, p) = profile(Some(name))?;
    LOCAL_VERSIONS.lock().unwrap().remove(&name);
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

#[specta::specta]
async fn server_up(name: String) -> CmdResult<String> {
    server_action(&name, true).await
}

#[tauri::command]

#[specta::specta]
async fn server_down(name: String) -> CmdResult<String> {
    server_action(&name, false).await
}

/// The newest release of the server package (npm), asked at most once a day unless `force`.
static LATEST_SERVER: std::sync::Mutex<Option<(std::time::Instant, server::Latest)>> = std::sync::Mutex::new(None);

#[tauri::command]

#[specta::specta]
async fn server_latest(force: bool) -> CmdResult<server::Latest> {
    const DAY: std::time::Duration = std::time::Duration::from_secs(24 * 3600);
    if !force {
        if let Some((at, v)) = LATEST_SERVER.lock().unwrap().as_ref() {
            if at.elapsed() < DAY {
                return Ok(v.clone());
            }
        }
    }
    let v = server::latest_release().await.map_err(err)?;
    *LATEST_SERVER.lock().unwrap() = Some((std::time::Instant::now(), v.clone()));
    Ok(v)
}

/// One server update at a time.
static UPDATING_SERVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[derive(Serialize, Clone, specta::Type)]
struct ServerUpdateLine {
    profile: String,
    line: String,
}

/// Updates the server STILLSUIT runs (see `server::update`); its output comes as `server-update` events.
#[tauri::command]
#[specta::specta]
async fn server_update(app: AppHandle, name: String) -> CmdResult<String> {
    use std::sync::atomic::Ordering;
    let (name, p) = profile(Some(&name))?;
    if UPDATING_SERVER.swap(true, Ordering::SeqCst) {
        return Err("an update is already running".into());
    }
    stillsuit_core::diag::log("info", &format!("server update of {name} started"));
    let who = name.clone();
    let result = async_runtime::spawn_blocking(move || {
        server::update(&who, &p, &Keyring, &mut |line| {
            let _ = app.emit("server-update", ServerUpdateLine { profile: who.clone(), line: line.to_string() });
        })
    })
    .await;
    UPDATING_SERVER.store(false, Ordering::SeqCst);
    LOCAL_VERSIONS.lock().unwrap().remove(&name);
    let result = result.map_err(err)?;
    stillsuit_core::diag::log(if result.is_ok() { "info" } else { "error" }, &format!("server update of {name}: {}", result.as_ref().map(|_| "done".to_string()).unwrap_or_else(|e| e.to_string())));
    result.map(|_| format!("Server of {name} updated and starting.")).map_err(err)
}


// ---- diagnostics ----

#[derive(Serialize, specta::Type)]
struct DiagView {
    info: stillsuit_core::diag::Diagnostics,
    text: String,
}

/// Version, system, folders, profiles (no secrets) and the last log lines, also as text for a bug report.
#[tauri::command]
#[specta::specta]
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
#[specta::specta]
fn diag_log(level: String, message: String) {
    let level = if level == "error" || level == "warn" { level } else { "info".into() };
    stillsuit_core::diag::log(&level, &format!("ui: {}", message.chars().take(2000).collect::<String>()));
}

// ---- history ----

/// Recorded values of a profile since `since` (unix seconds), per metric.
#[tauri::command]
#[specta::specta]
fn history_get(recorder: State<'_, history::Recorder>, name: String, metrics: Vec<String>, since: i64) -> std::collections::BTreeMap<String, Vec<(i64, f64)>> {
    recorder.since(&name, &metrics, since)
}

/// What was recorded per room since `since`: by `<room>/<value>`, on the MMO `<room>/<value>@<shard>`.
#[tauri::command]
#[specta::specta]
fn history_rooms(recorder: State<'_, history::Recorder>, name: String, since: i64) -> std::collections::BTreeMap<String, Vec<(i64, f64)>> {
    recorder.rooms_since(&name, since)
}

/// What the diary noted since `since`, to mark it in the charts.
#[tauri::command]
#[specta::specta]
fn history_events(name: String, since: i64) -> CmdResult<Vec<stillsuit_core::diary::DiaryEntry>> {
    let (name, _) = profile(Some(&name))?;
    Ok(stillsuit_core::diary::Diary::load(&name).since(since))
}

/// Turns the recording of the CPU bucket on or off; on, it is asked for at once when the console is connected.
#[tauri::command]
#[specta::specta]
async fn bucket_record(state: State<'_, AppState>, name: String, on: bool) -> CmdResult<()> {
    let mut all = Profiles::load().map_err(err)?;
    let p = all.profiles.get_mut(&name).ok_or_else(|| format!("no profile {name}"))?;
    p.record_bucket = on;
    let p = p.clone();
    all.save().map_err(err)?;
    let connected = state.console_of.lock().unwrap().as_ref().is_some_and(|(n, _)| *n == name);
    if on && connected {
        history::ask_bucket(&*session(&state, &name, &p, false).await?).await;
    }
    Ok(())
}

// ---- console ----

#[derive(Clone, Serialize, specta::Type)]
struct ConsoleEvent {
    profile: String,
    event: SocketEvent,
}

/// Starts following one profile's console (and CPU); replaces a running subscription.
#[tauri::command]
#[specta::specta]
async fn console_start(app: AppHandle, state: State<'_, AppState>, name: String) -> CmdResult<String> {
    let start = state.console.begin();
    let (name, p) = profile(Some(&name))?;
    *state.console_of.lock().unwrap() = Some((name.clone(), LoginOf::new(&name, &p)));
    let sess = session(&state, &name, &p, true).await?;
    let me = sess.me().await.map_err(err)?;
    let mut stream = socket::connect(&p.url, &sess.token().await.map_err(err)?, &me.id).await.map_err(err)?;
    let profile_name = name.clone();
    let handle = async_runtime::spawn(async move {
        let recorder = app.state::<history::Recorder>();
        let console = async {
            while let Some(event) = stream.events.recv().await {
                // Structured bot events (e.g. stats with the bucket) also go out on their own.
                if let SocketEvent::Log { lines, .. } = &event {
                    for e in lines.iter().map(|l| from_console_line("log", l)).filter(|e| e.source == Source::Bot) {
                        let _ = app.emit("bot-event", BotEvent { profile: profile_name.clone(), event: e });
                    }
                }
                // The answers to our own question for the bucket are recorded, not shown.
                let Some(event) = history::take_bucket(event, |shard, v| recorder.add(&profile_name, &history::metric("bucket", shard), v)) else { continue };
                if let SocketEvent::Cpu { shard, cpu, memory } = &event {
                    recorder.cpu(&profile_name, shard.as_deref(), *cpu, *memory);
                }
                let _ = app.emit("console", ConsoleEvent { profile: profile_name.clone(), event });
            }
        };
        // While connected, the History tab's values are recorded too (see history.rs). Beside the console: reading
        // them takes many requests, and the lines must not wait for it.
        let slow = async {
            let mut every = tokio::time::interval(history::SLOW_EVERY);
            let mut before = history::Before::default();
            loop {
                every.tick().await;
                history::sample_slow(&recorder, &profile_name, &sess, &mut before).await;
                // Read anew each time: the user may have switched it meanwhile.
                if profile(Some(&profile_name)).is_ok_and(|(_, p)| p.record_bucket) {
                    history::ask_bucket(&sess).await;
                }
            }
        };
        tokio::select! {
            _ = console => {}
            () = slow => {}
        }
    });
    state.console.keep(start, handle);
    Ok(me.username)
}

#[derive(Clone, Serialize, specta::Type)]
struct BotEvent {
    profile: String,
    event: Event,
}

#[tauri::command]

#[specta::specta]
async fn console_stop(state: State<'_, AppState>) -> CmdResult<()> {
    state.console.begin();
    *state.console_of.lock().unwrap() = None;
    Ok(())
}

#[tauri::command]

#[specta::specta]
async fn console_exec(state: State<'_, AppState>, name: String, expression: String, shard: Option<String>) -> CmdResult<()> {
    let (name, p) = profile(Some(&name))?;
    let sess = session_on(&state, &name, &p, shard).await?;
    sess.console(&expression).await.map_err(err)
}

// ---- voice ----

#[tauri::command]

#[specta::specta]
async fn voice_view(voice: State<'_, VoiceRuntime>) -> CmdResult<VoiceView> {
    Ok(voice.view().await)
}

#[tauri::command]

#[specta::specta]
async fn voice_watch(app: AppHandle, voice: State<'_, VoiceRuntime>, name: String) -> CmdResult<VoiceView> {
    voice.start(&app, &name).await?;
    Ok(voice.view().await)
}

#[tauri::command]

#[specta::specta]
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

#[specta::specta]
fn voice_mute(app: AppHandle, muted: bool) {
    set_muted(&app, muted);
}

#[tauri::command]

#[specta::specta]
fn voice_test(voice: State<'_, VoiceRuntime>, text: String) -> bool {
    voice.speaker.say(10, &text)
}


// ---- fishbowl ----

/// Opens the fishbowl window and starts it for `name` (default profile) unless it already runs.
#[tauri::command]
#[specta::specta]
async fn fishbowl_open(app: AppHandle, fb: State<'_, Fishbowl>, name: Option<String>) -> CmdResult<()> {
    let status = fb.status().await;
    if status.profile.is_none() || (name.is_some() && name != status.profile) {
        fb.start(&app, name.as_deref(), None).await?;
    }
    fishbowl::open_window(&app).map_err(err)
}

/// Brings the main window back (it may be hidden in the tray), e.g. from the room view window.
#[tauri::command]
#[specta::specta]
fn main_show(app: AppHandle) {
    show_main(&app);
}

#[tauri::command]

#[specta::specta]
async fn fishbowl_start(app: AppHandle, fb: State<'_, Fishbowl>, name: Option<String>, shard: Option<String>) -> CmdResult<String> {
    fb.start(&app, name.as_deref(), shard.as_deref()).await
}

#[tauri::command]

#[specta::specta]
async fn fishbowl_status(fb: State<'_, Fishbowl>) -> CmdResult<FishbowlStatus> {
    Ok(fb.status().await)
}

#[tauri::command]

#[specta::specta]
fn fishbowl_lock(fb: State<'_, Fishbowl>, locked: bool) {
    fb.chooser.lock().unwrap().locked = locked;
}

#[tauri::command]

#[specta::specta]
async fn fishbowl_pick(app: AppHandle, fb: State<'_, Fishbowl>, room: String) -> CmdResult<()> {
    fb.pick(&app, &room).await
}

/// Steps to a neighbour room: north, east, south or west.
#[tauri::command]
#[specta::specta]
async fn fishbowl_step(app: AppHandle, fb: State<'_, Fishbowl>, dir: String) -> CmdResult<String> {
    let d = fishbowl::dir(&dir).ok_or("direction: north, east, south or west")?;
    fb.step(&app, d).await
}

#[tauri::command]

#[specta::specta]
fn fishbowl_autopilot(app: AppHandle, fb: State<'_, Fishbowl>, on: bool) {
    fb.set_autopilot(&app, on);
}

#[tauri::command]

#[specta::specta]
async fn fishbowl_map(fb: State<'_, Fishbowl>, radius: i32) -> CmdResult<Vec<fishbowl::MapCell>> {
    fb.map(radius).await
}

/// The weights behind each preset, for the settings panel.
#[tauri::command]
#[specta::specta]
fn fishbowl_presets() -> Vec<(stillsuit_core::fishbowl::Preset, Option<stillsuit_core::fishbowl::Weights>)> {
    use stillsuit_core::fishbowl::Preset::*;
    [Balanced, Combat, Empire, Growth, Tour, Custom].into_iter().map(|p| (p, p.weights())).collect()
}

#[tauri::command]

#[specta::specta]
fn fishbowl_config_get(fb: State<'_, Fishbowl>, profile: String) -> CmdResult<stillsuit_core::fishbowl::FishbowlConfig> {
    fb.config_of(&profile)
}

#[tauri::command]

#[specta::specta]
async fn fishbowl_config_save(
    app: AppHandle,
    fb: State<'_, Fishbowl>,
    profile: String,
    config: stillsuit_core::fishbowl::FishbowlConfig,
) -> CmdResult<()> {
    fb.save_config(&app, &profile, config).await
}

#[tauri::command]

#[specta::specta]
async fn fishbowl_terrain(fb: State<'_, Fishbowl>, room: String) -> CmdResult<String> {
    if !stillsuit_core::profile::valid_room_name(&room) {
        return Err(format!("invalid room name {room:?}"));
    }
    fb.terrain(&room).await
}

/// Badges read in this session, by server and player.
fn kept_badges() -> &'static std::sync::Mutex<HashMap<String, Vec<u8>>> {
    static KEPT: OnceLock<std::sync::Mutex<HashMap<String, Vec<u8>>>> = OnceLock::new();
    KEPT.get_or_init(Default::default)
}

/// `srv://localhost/badge/<user>.svg` -> the server's badge SVG with CORS headers, so PixiJS can use it as a
/// WebGL texture. `srv://localhost/badge/<profile>/<user>.svg` reads it from that profile's server instead of the
/// fishbowl's (the Rankings tab). Only this one read-only endpoint is reachable; badges are kept for the session.
fn badge_scheme(app: &AppHandle, request: tauri::http::Request<Vec<u8>>, responder: tauri::UriSchemeResponder) {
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
        // The official map pictures: /map/<profile>/<shard>/<room>.png (a seasonal server names a source of its own).
        if let Some(rest) = path.strip_prefix("/map/").and_then(|p| p.strip_suffix(".png")) {
            let mut parts = rest.splitn(3, '/');
            let (prof, shard, room) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
            let server = Some(prof).filter(|p| stillsuit_core::profile::valid_name(p)).and_then(|p| profile(Some(p)).ok()).map(|(_, p)| p.url);
            let base = match server {
                Some(url) => stillsuit_core::worldmap::map_source(&url).await,
                None => return responder.respond(reply(404, "text/plain", b"not found".to_vec())),
            };
            return match stillsuit_core::worldmap::terrain_png_from(&base, shard, room).await {
                Ok(png) => responder.respond(reply(200, "image/png", png)),
                Err(e) => responder.respond(reply(404, "text/plain", e.to_string().into_bytes())),
            };
        }
        // Terrain of a server without official pictures (private, local): /lmap/<profile>/<room>.png.
        if let Some(rest) = path.strip_prefix("/lmap/").and_then(|p| p.strip_suffix(".png")) {
            let url = rest.split_once('/').filter(|(prof, _)| stillsuit_core::profile::valid_name(prof)).and_then(|(prof, room)| profile(Some(prof)).ok().map(|(_, p)| (p.url, room.to_string())));
            let Some((url, room)) = url else {
                return responder.respond(reply(404, "text/plain", b"not found".to_vec()));
            };
            return match stillsuit_core::worldmap::server_terrain_png(&url, &room).await {
                Ok(png) => responder.respond(reply(200, "image/png", png)),
                Err(e) => responder.respond(reply(404, "text/plain", e.to_string().into_bytes())),
            };
        }
        let name_ok = |n: &str| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || "-_%.".contains(c));
        let rest = path.strip_prefix("/badge/").and_then(|p| p.strip_suffix(".svg")).unwrap_or_default();
        // The world map and the rankings name their profile: many badges, read without hurry (badges.rs).
        let many = rest.contains('/');
        let (host, user) = match rest.split_once('/') {
            Some((prof, user)) if stillsuit_core::profile::valid_name(prof) => (profile(Some(prof)).ok().map(|(_, p)| p.url), user),
            Some(_) => (None, ""),
            None => (fishbowl_host, rest),
        };
        let Some(host) = host else {
            if !many {
                return responder.respond(reply(200, "image/svg+xml", PLAIN_BADGE.to_vec()));
            }
            return responder.respond(reply(404, "text/plain", b"not found".to_vec()));
        };
        if !name_ok(user) {
            return responder.respond(reply(400, "text/plain", b"bad name".to_vec()));
        }
        let key = format!("{host}/{user}");
        let kept = kept_badges();
        if let Some(svg) = kept.lock().unwrap().get(&key).cloned() {
            return responder.respond(reply(200, "image/svg+xml", svg));
        }
        let got = if many { stillsuit_core::badges::badge(&host, user).await } else { Api::new(&host).badge_svg(user).await };
        match got {
            Ok(svg) => {
                let mut k = kept.lock().unwrap();
                if k.len() > 2000 {
                    k.clear();
                }
                k.insert(key, svg.clone());
                responder.respond(reply(200, "image/svg+xml", svg))
            }
            // The room view's renderer stops drawing the whole room at a badge it cannot load: a plain one instead.
            Err(_) if !many => responder.respond(reply(200, "image/svg+xml", PLAIN_BADGE.to_vec())),
            Err(e) => responder.respond(reply(502, "text/plain", e.to_string().into_bytes())),
        }
    });
}

/// Stands in for a player's badge the server did not give.
const PLAIN_BADGE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="100" height="100"><circle cx="50" cy="50" r="50" fill="#555b63"/></svg>"##;

// ---- check of a finished package (ui/src/packageCheck.ts, scripts/package-check.mjs); part of release builds ----

/// The folder for the report, when the app was started for the package check.
fn package_check_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("STILLSUIT_PACKAGE_CHECK").filter(|d| !d.is_empty()).map(Into::into)
}

#[tauri::command]
#[specta::specta]
fn package_check_on() -> bool {
    package_check_dir().is_some()
}

/// Writes what the check found (`steps`: JSON) and the picture of the demo room, and ends the app. A file, because
/// a Windows app has no output to read. Refused in an app that was not started for the check.
#[tauri::command]
#[specta::specta]
fn package_check_done(app: AppHandle, ok: bool, steps: String, picture: String) -> CmdResult<()> {
    let dir = package_check_dir().ok_or("not started for the package check")?;
    let steps: serde_json::Value = serde_json::from_str(&steps).map_err(err)?;
    let report = serde_json::json!({ "ok": ok, "version": app.package_info().version.to_string(), "os": stillsuit_core::diag::os_name(), "arch": std::env::consts::ARCH, "steps": steps });
    std::fs::create_dir_all(&dir).map_err(err)?;
    if !picture.is_empty() {
        std::fs::write(dir.join("room.png"), png_of(&picture)?).map_err(err)?;
    }
    std::fs::write(dir.join("report.json"), report.to_string()).map_err(err)?;
    app.exit(if ok { 0 } else { 1 });
    Ok(())
}

/// The bytes of a PNG data URL.
fn png_of(data_url: &str) -> CmdResult<Vec<u8>> {
    use base64::Engine;
    let b64 = data_url.strip_prefix("data:image/png;base64,").ok_or("expected a PNG data URL")?;
    base64::engine::general_purpose::STANDARD.decode(b64).map_err(err)
}

// ---- debug-only self-test hooks (STILLSUIT_SELFTEST=1); not compiled into release builds ----

#[cfg(debug_assertions)]
#[tauri::command]
#[specta::specta]
fn dev_selftest() -> bool {
    std::env::var_os("STILLSUIT_SELFTEST").is_some()
}

#[cfg(debug_assertions)]
#[tauri::command]
#[specta::specta]
fn dev_report(line: String) {
    println!("[selftest] {line}");
}

/// Debug builds: saves a PNG data URL to `$STILLSUIT_OUT` (default `out/`), for checking the drawing.
#[cfg(debug_assertions)]
#[tauri::command]
#[specta::specta]
fn dev_snapshot(name: String, data_url: String) -> CmdResult<String> {
    let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    let bytes = png_of(&data_url)?;
    let dir = std::path::PathBuf::from(std::env::var("STILLSUIT_OUT").unwrap_or_else(|_| "out".into()));
    std::fs::create_dir_all(&dir).map_err(err)?;
    let path = dir.join(format!("{safe}.png"));
    std::fs::write(&path, bytes).map_err(err)?;
    Ok(path.display().to_string())
}

#[cfg(debug_assertions)]
#[tauri::command]
#[specta::specta]
fn dev_bench_only() -> bool {
    std::env::var_os("STILLSUIT_BENCH_TEST").is_some()
}

#[cfg(debug_assertions)]
#[tauri::command]
#[specta::specta]
fn dev_rooms_only() -> bool {
    std::env::var_os("STILLSUIT_ROOMS_TEST").is_some()
}

#[cfg(debug_assertions)]
#[tauri::command]
#[specta::specta]
fn dev_setup_only() -> bool {
    std::env::var_os("STILLSUIT_SETUP_TEST").is_some()
}

#[cfg(debug_assertions)]
#[tauri::command]
#[specta::specta]
fn dev_update_only() -> bool {
    std::env::var_os("STILLSUIT_UPDATE_ENDPOINT").is_some()
}

#[cfg(debug_assertions)]
#[tauri::command]
#[specta::specta]
fn dev_fishbowl_bench() -> bool {
    std::env::var_os("STILLSUIT_FISHBOWL_BENCH").is_some()
}

#[cfg(debug_assertions)]
#[tauri::command]
#[specta::specta]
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

/// What runs on a profile that was changed since (its address, player, shard or login) starts again with what it is
/// now; for a profile that is gone it ends.
async fn follow_changes(app: &AppHandle) {
    app.state::<VoiceRuntime>().follow_changes(app).await;
    app.state::<Fishbowl>().follow_changes(app).await;
    let state = app.state::<AppState>();
    let old = {
        let mut of = state.console_of.lock().unwrap();
        of.take_if(|(name, login)| sessions::since(name, login) != Since::Same)
    };
    if let Some((name, _)) = old {
        state.console.begin();
        // The console tab connects again when it hears this.
        let event = SocketEvent::Disconnected { reason: "the profile was changed".into() };
        let _ = app.emit("console", ConsoleEvent { profile: name, event });
    }
}

/// Polls the default profile without login, keeps the tray tooltip current and notifies when the server
/// goes down or comes back.
fn watch(app: AppHandle) {
    async_runtime::spawn(async move {
        let mut last: Option<bool> = None;
        loop {
            follow_changes(&app).await;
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
                stillsuit_core::pause::release_held();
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

/// Apps started for a self-test, a benchmark (debug builds) or the package check run next to a running STILLSUIT on
/// purpose.
fn test_run() -> bool {
    package_check_dir().is_some() || cfg!(debug_assertions)
        && ["STILLSUIT_SELFTEST", "STILLSUIT_BENCH_TEST", "STILLSUIT_FISHBOWL_BENCH", "STILLSUIT_ROOMS_TEST", "STILLSUIT_SETUP_TEST", "STILLSUIT_UPDATE_ENDPOINT"]
            .iter()
            .any(|v| std::env::var_os(v).is_some())
}

fn main() {
    let mut builder = tauri::Builder::default();
    // One STILLSUIT at a time (also a development build next to an installed one): they share config, data and
    // logins, so two would speak twice, ask the MMO twice and overwrite each other's history. A second start shows
    // the running one's window and quits. The plugin has to come first.
    if !test_run() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)));
    }
    builder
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
        .manage(world::LiveMap::default())
        .setup(|app| {
            stillsuit_core::diag::log(
                "info",
                &format!("STILLSUIT {} started on {} ({})", app.package_info().version, stillsuit_core::diag::os_name(), std::env::consts::ARCH),
            );
            app.manage(VoiceRuntime::new(app.handle().clone()));
            build_tray(app)?;
            std::thread::spawn(stillsuit_core::proc::warm);
            // A server that a run left paused when the app ended (a crash, a restart) runs on; one that is off now, once
            // it is back.
            std::thread::spawn(|| {
                while stillsuit_core::pause::release_left() > 0 {
                    std::thread::sleep(Duration::from_secs(60));
                }
            });
            // Release builds look for a new version once at start, quietly.
            #[cfg(not(debug_assertions))]
            if !test_run() {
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
                    // the Room View tab follows it too.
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

/// The app's commands; debug builds add the self-test hooks (`dev_*`). One list, so the two builds cannot drift.
/// The same list makes ui/src/bindings.ts (typed wrappers for the UI, see [`bindings`]).
macro_rules! handlers {
    ($($extra:tt)*) => {
        tauri_specta::collect_commands![
            profiles,
            status,
            request_usage,
            run_doctor,
            server_up,
            server_down,
            server_latest,
            server_update,
            local_servers::servers_list,
            setup::profile_login_as,
            setup::confirm_dialog,
            setup::local_players,
            setup::local_set_password,
            setup::local_auto_login,
            local_servers::servers_taken_over,
            local_servers::server_mod_choices,
            local_servers::server_create,
            local_servers::server_start,
            local_servers::server_stop,
            local_servers::server_update_named,
            local_servers::server_remove,
            local_servers::server_inspect,
            local_servers::server_take_over,
            local_servers::server_move_in,
            local_servers::server_snapshots,
            local_servers::server_snapshot,
            local_servers::server_snapshot_restore,
            local_servers::server_snapshot_delete,
            console_start,
            console_stop,
            console_exec,
            voice_view,
            voice_watch,
            voice_stop,
            voice_mute,
            voice_test,
            voice_rules::rules_get,
            voice_rules::rules_defaults,
            voice_rules::rules_save,
            voice_rules::rules_try,
            voice_rules::rules_pattern,
            piper::piper_status,
            piper::piper_install,
            piper::piper_voice_install,
            piper::piper_voice_remove,
            piper::piper_remove_all,
            piper::piper_try,
            files::commands_get,
            files::commands_save,
            files::commands_export,
            files::commands_import,
            results::results_tests,
            results::results_board,
            results::results_levels,
            results::results_bots,
            results::results_matrix,
            results::results_elo,
            scenarios::scenario_list,
            scenarios::scenario_reports,
            scenarios::scenario_running,
            scenarios::scenario_run,
            scenarios::scenario_stop,
            scenarios::scenario_read,
            scenarios::scenario_check,
            scenarios::scenario_templates,
            scenarios::scenario_create,
            scenarios::scenario_save,
            scenarios::scenario_delete,
            scenarios::scenario_open_folder,
            scenarios::speedrun_board,
            update::update_check,
            bench::bots_list,
            bench::bot_get,
            bench::bot_remove,
            bench::bot_detect,
            bench::bot_save,
            bench::bot_delete_entry,
            bench::bench_server_status,
            bench::bench_server,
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
            mybots_cmd::mybots_list,
            mybots_cmd::mybot_save,
            mybots_cmd::mybot_remove,
            mybots_cmd::mybot_build,
            mybots_cmd::bot_deploy,
            mybots_cmd::deploy_history,
            mybots_cmd::deploy_back,
            mybots_cmd::branches_list,
            mybots_cmd::branch_activate,
            setup::pick_folder,
            setup::pick_file,
            setup::open_url,
            setup::links_list,
            world::empire_get,
            world::power_get,
            world::world_info,
            world::world_block,
            world::world_reset,
            world::world_room,
            world::world_ranks,
            world::world_sources,
            world::world_sources_keep,
            world::world_players,
            world::world_player,
            world::world_live,
            world::rivals_get,
            world::diary_get,
            world::personalities_get,
            world::room_action,
            world::world_status,
            world::flag_name,
            world::overview_get,
            world::shards_get,
            world::shard_color_set,
            history_get,
            history_rooms,
            history_events,
            bucket_record,
            diag_get,
            diag_log,
            market::market_overview,
            market::market_resource,
            market::market_trade,
            market::market_terminal,
            files::settings_export,
            files::settings_open,
            files::settings_import,
            memory::object_memory,
            memory::memory_kinds,
            memory::open_memory,
            memory::open_power_creep,
            market::market_money,
            market::rankings_get,
            market::rankings_page,
            memory::memory_get,
            memory::memory_set,
            memory::segment_get,
            memory::segment_set,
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
            package_check_on,
            package_check_done,
            $($extra)*
        ]
    };
}

#[cfg(debug_assertions)]
fn handlers() -> impl Fn(tauri::ipc::Invoke) -> bool {
    // Made once, for the life of the app.
    let b: &'static _ = Box::leak(Box::new(tauri_specta::Builder::<tauri::Wry>::new().commands(handlers!(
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
    ))));
    b.invoke_handler()
}

#[cfg(not(debug_assertions))]
fn handlers() -> impl Fn(tauri::ipc::Invoke) -> bool {
    // Made once, for the life of the app.
    let b: &'static _ = Box::leak(Box::new(bindings::builder()));
    b.invoke_handler()
}

/// The UI's typed commands, ui/src/bindings.ts, from the release command list (the `dev_*` hooks stay untyped).
/// A test keeps the file in step: it fails when the file is out of date; `STILLSUIT_WRITE_BINDINGS=1 cargo test -p
/// stillsuit-app bindings` writes it.
mod bindings {
    #[allow(unused_imports)]
    use super::*;

    #[cfg(any(test, not(debug_assertions)))]
    pub fn builder() -> tauri_specta::Builder<tauri::Wry> {
        // 64-bit numbers (ticks, unix times, sizes) go as JSON numbers, as they always did.
        tauri_specta::Builder::<tauri::Wry>::new().commands(handlers!())
            .dangerously_cast_bigints_to_number()
            // Floats as `number`: Rust never sends NaN or Infinity to the UI (`number | null` would be everywhere).
            .semantic_types(specta_typescript::semantic::Configuration::empty().enable_lossless_floats())
    }

    #[cfg(test)]
    pub fn typescript() -> String {
        let file = std::env::temp_dir().join(format!("stillsuit-bindings-{}.ts", std::process::id()));
        builder()
            .export(specta_typescript::Typescript::default(), &file)
            .expect("bindings export");
        let text = std::fs::read_to_string(&file).expect("bindings read");
        let _ = std::fs::remove_file(&file);
        text
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn bindings_up_to_date() {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/src/bindings.ts");
            let now = super::typescript();
            if std::env::var_os("STILLSUIT_WRITE_BINDINGS").is_some() {
                std::fs::write(&path, &now).unwrap();
                return;
            }
            let old = std::fs::read_to_string(&path).unwrap_or_default();
            assert!(old == now, "ui/src/bindings.ts is out of date: STILLSUIT_WRITE_BINDINGS=1 cargo test -p stillsuit-app bindings");
        }
    }
}

/// STILLSUIT's folders in a temporary place, one test at a time (they are found through the environment).
#[cfg(test)]
pub(crate) struct TestDirs {
    pub config: tempfile::TempDir,
    _data: tempfile::TempDir,
    _alone: std::sync::MutexGuard<'static, ()>,
}

#[cfg(test)]
pub(crate) fn test_dirs() -> TestDirs {
    static ALONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let (config, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    std::env::set_var("STILLSUIT_CONFIG_DIR", config.path());
    std::env::set_var("STILLSUIT_DATA_DIR", data.path());
    TestDirs { config, _data: data, _alone: alone }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether the task is gone: aborting drops what it holds.
    fn task() -> (JoinHandle<()>, std::sync::Weak<()>) {
        let held = Arc::new(());
        let alive = Arc::downgrade(&held);
        let h = async_runtime::spawn(async move {
            let _held = held;
            std::future::pending::<()>().await
        });
        (h, alive)
    }

    fn gone(alive: &std::sync::Weak<()>) -> bool {
        (0..200).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(5));
            alive.strong_count() == 0
        })
    }

    #[test]
    fn two_starts_at_once_leave_one_console() {
        let console = Newest::default();
        let (first, second) = (console.begin(), console.begin());
        let ((a, a_alive), (b, b_alive)) = (task(), task());
        // The older one may be ready first or last.
        console.keep(second, b);
        console.keep(first, a);
        assert!(gone(&a_alive));
        assert_eq!(b_alive.strong_count(), 1);
        // A stop while a start is under way.
        let third = console.begin();
        assert!(gone(&b_alive));
        console.begin();
        let (c, c_alive) = task();
        console.keep(third, c);
        assert!(gone(&c_alive));
    }
}
