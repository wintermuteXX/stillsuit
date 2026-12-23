//! Settings → Servers: the local servers STILLSUIT runs (see stillsuit_core::servers), new ones, and taking in an
//! existing one (take over its compose file, or move its world in).

use std::path::PathBuf;

use serde::Serialize;
use stillsuit_core::{
    profile::{Auth, Kind, Profile, Profiles},
    secrets::Keyring,
    mods::{self, ModChoice},
    servers::{self, Existing, ServerInfo},
    snapshots,
};
use tauri::{async_runtime, AppHandle, Emitter};

type R<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Serialize, specta::Type)]
pub struct ServerView {
    #[serde(flatten)]
    info: ServerInfo,
    url: String,
    /// `running` (answers), `starting` (container up, installing or loading), other container states, none: stopped.
    state: Option<String>,
    /// While starting: the last line it printed.
    activity: Option<String>,
    /// Profiles that use this server.
    profiles: Vec<String>,
    /// The mods its launcher config names.
    mods: Vec<String>,
}

fn users_of(all: &Profiles, name: &str) -> Vec<String> {
    all.profiles
        .iter()
        .filter(|(_, p)| p.kind == Kind::Local && p.compose_file.is_none() && p.server.as_deref().unwrap_or(servers::DEFAULT) == name)
        .map(|(n, _)| n.clone())
        .collect()
}

fn get(name: &str) -> R<ServerInfo> {
    servers::get(name).ok_or_else(|| format!("no server {name}"))
}

/// The servers STILLSUIT runs, with their state and the profiles using them.
#[tauri::command]
#[specta::specta]
pub async fn servers_list() -> R<Vec<ServerView>> {
    let all = Profiles::load().map_err(err)?;
    async_runtime::spawn_blocking(move || {
        servers::list()
            .into_iter()
            .map(|info| {
                let (state, activity) = live_state(&info.compose_file(), "screeps", Some(info.port));
                ServerView { url: info.url(), state, activity, profiles: users_of(&all, &info.name), mods: info.mods(), info }
            })
            .collect()
    })
    .await
    .map_err(err)
}

/// A server taken over: a local profile with its own compose file.
#[derive(Serialize, specta::Type)]
pub struct TakenOver {
    profile: String,
    compose_file: String,
    url: String,
    state: Option<String>,
    activity: Option<String>,
    /// Whether its compose file is still there.
    exists: bool,
    /// The mods in the launcher config beside its compose file (empty: none found there).
    mods: Vec<String>,
}

/// Port of a local URL (`http://127.0.0.1:21025`).
fn port_of(url: &str) -> Option<u16> {
    url.rsplit(':').next()?.trim_end_matches('/').parse().ok()
}

/// State as for our servers: `running` only when it answers, `starting` while the container is up but it does not.
fn live_state(file: &std::path::Path, service: &str, port: Option<u16>) -> (Option<String>, Option<String>) {
    let mut state = servers::state_of(file, service);
    let mut activity = None;
    if state.as_deref() == Some("running") && !port.is_some_and(servers::ready_on) {
        state = Some("starting".into());
        activity = servers::last_log_line_of(file, service);
    }
    (state, activity)
}

/// The servers taken over (local profiles with their own compose file).
#[tauri::command]
#[specta::specta]
pub async fn servers_taken_over() -> R<Vec<TakenOver>> {
    let all = Profiles::load().map_err(err)?;
    async_runtime::spawn_blocking(move || {
        all.profiles
            .iter()
            .filter(|(_, p)| p.kind == Kind::Local)
            .filter_map(|(name, p)| p.compose_file.clone().map(|f| (name.clone(), p.url.clone(), f)))
            .map(|(profile, url, file)| {
                let exists = file.exists();
                // The launcher's service is usually "screeps"; others show no state.
                let (state, activity) = if exists { live_state(&file, "screeps", port_of(&url)) } else { (None, None) };
                let mods = std::fs::read_to_string(file.with_file_name("config.yml")).map(|t| mods::of_config(&t)).unwrap_or_default();
                TakenOver { mods, profile, compose_file: file.display().to_string(), url, state, activity, exists }
            })
            .collect()
    })
    .await
    .map_err(err)
}

/// A local profile for a server, named like it (or `name-2`, … when taken). Login comes later (Profiles).
fn add_profile(all: &mut Profiles, base: &str, url: String, server: Option<String>, compose_file: Option<PathBuf>) -> R<String> {
    let name = (1..100).map(|i| if i == 1 { base.to_string() } else { format!("{base}-{i}") }).find(|n| !all.profiles.contains_key(n)).ok_or("no free profile name")?;
    let p = Profile { url, server, compose_file, auth: Auth::None, ..Profile::local_default() };
    all.insert(&name, p).map_err(err)?;
    all.save().map_err(err)?;
    Ok(name)
}

#[derive(Serialize, specta::Type)]
pub struct Created {
    server: ServerInfo,
    profile: String,
}

/// The mods to choose from for a new server.
#[tauri::command]
#[specta::specta]
pub fn server_mod_choices() -> Vec<ModChoice> {
    mods::choices()
}

/// A new, empty server with a profile of the same name. `mods`: npm packages to install besides the base ones.
#[tauri::command]
#[specta::specta]
pub fn server_create(name: String, mods: Vec<String>) -> R<Created> {
    let name = name.trim().to_string();
    let info = servers::create_with_mods(&name, &mods).map_err(err)?;
    let mut all = Profiles::load().map_err(err)?;
    let profile = add_profile(&mut all, &name, info.url(), Some(name.clone()), None)?;
    Ok(Created { server: info, profile })
}

#[tauri::command]

#[specta::specta]
pub async fn server_start(name: String) -> R<String> {
    let info = get(&name)?;
    async_runtime::spawn_blocking(move || servers::start(&info, &Keyring).map(|_| format!("Server {} is starting (port {}).", info.name, info.port)))
        .await
        .map_err(err)?
        .map_err(err)
}

#[tauri::command]

#[specta::specta]
pub async fn server_stop(name: String) -> R<String> {
    let info = get(&name)?;
    async_runtime::spawn_blocking(move || servers::stop(&info).map(|_| format!("Server {} stopped; its world is kept.", info.name)))
        .await
        .map_err(err)?
        .map_err(err)
}

#[derive(Serialize, Clone, specta::Type)]
#[serde(rename = "ServerLine")] // its name in the UI bindings (another type has the same)
struct Line {
    server: String,
    line: String,
}

/// Updates one of our servers; the output comes as `server-update` events (as for a profile's server).
#[tauri::command]
#[specta::specta]
pub async fn server_update_named(app: AppHandle, name: String) -> R<String> {
    let info = get(&name)?;
    let who = name.clone();
    let res = async_runtime::spawn_blocking(move || {
        stillsuit_core::server::update_file(&info.compose_file(), &Keyring, &mut |line| {
            let _ = app.emit("server-update", Line { server: who.clone(), line: line.to_string() });
        })
    })
    .await
    .map_err(err)?;
    stillsuit_core::diag::log(if res.is_ok() { "info" } else { "error" }, &format!("server update of {name}: {}", res.as_ref().map(|_| "done".to_string()).unwrap_or_else(|e| e.to_string())));
    res.map(|_| format!("Server {name} updated and starting.")).map_err(err)
}

/// Removes a server of ours. With `delete_world` its world (volume) goes too, for good. Profiles that use it are
/// deleted with it (and their stored logins) when `with_profiles` is set; otherwise they block the removal.
#[tauri::command]
#[specta::specta]
pub async fn server_remove(name: String, delete_world: bool, with_profiles: bool) -> R<String> {
    let all = Profiles::load().map_err(err)?;
    let users = users_of(&all, &name);
    if !users.is_empty() && !with_profiles {
        return Err(format!("profile {} uses it; delete that profile or give it another server first", users.join(", ")));
    }
    let n = name.clone();
    async_runtime::spawn_blocking(move || servers::remove(&n, delete_world)).await.map_err(err)?.map_err(err)?;
    // The server is gone; now its profiles, so none points at nothing.
    if !users.is_empty() {
        let mut all = Profiles::load().map_err(err)?;
        for u in &users {
            all.remove(u).map_err(err)?;
            stillsuit_core::setup::logout(u, &Keyring).map_err(err)?;
        }
        all.save().map_err(err)?;
    }
    let profiles = if users.is_empty() { String::new() } else { format!(" Profile {} deleted.", users.join(", ")) };
    stillsuit_core::diag::log("info", &format!("server {name} removed{}{profiles}", if delete_world { " with its world" } else { "" }));
    Ok(if delete_world {
        format!("Server {name} and its world removed.{profiles}")
    } else {
        format!("Server {name} removed; its world is kept in its Docker volume.{profiles}")
    })
}

/// What an existing compose setup is (read only).
#[tauri::command]
#[specta::specta]
pub async fn server_inspect(file: String) -> R<Existing> {
    async_runtime::spawn_blocking(move || servers::inspect(std::path::Path::new(&file))).await.map_err(err)?.map_err(err)
}

/// Take over: a local profile that keeps using the existing compose file.
#[tauri::command]
#[specta::specta]
pub async fn server_take_over(file: String, profile: String) -> R<String> {
    let e = server_inspect(file.clone()).await?;
    let url = format!("http://127.0.0.1:{}", e.port.unwrap_or(servers::DEFAULT_PORT));
    let mut all = Profiles::load().map_err(err)?;
    let base = if profile.trim().is_empty() { e.project.clone() } else { profile.trim().to_string() };
    let name = add_profile(&mut all, &base, url, None, Some(PathBuf::from(&file)))?;
    Ok(format!("Profile {name} uses {file}."))
}

/// Move in: copy the existing server's world into a new server of ours (the old one is only read), with a profile.
/// What happens comes as `server-import` events.
#[tauri::command]
#[specta::specta]
pub async fn server_move_in(app: AppHandle, file: String, name: String) -> R<Created> {
    let name = name.trim().to_string();
    let n = name.clone();
    let info = async_runtime::spawn_blocking(move || {
        servers::move_in(std::path::Path::new(&file), &n, &mut |line| {
            let _ = app.emit("server-import", line.to_string());
        })
    })
    .await
    .map_err(err)?
    .map_err(err)?;
    stillsuit_core::diag::log("info", &format!("server {name} moved in from {}", info.imported_from.clone().unwrap_or_default()));
    let mut all = Profiles::load().map_err(err)?;
    let profile = add_profile(&mut all, &name, info.url(), Some(name.clone()), None)?;
    Ok(Created { server: info, profile })
}

// ---- snapshots of a server's world (see stillsuit_core::snapshots) ----

#[derive(Serialize, specta::Type)]
pub struct Snapshots {
    list: Vec<snapshots::Snapshot>,
    /// All of them together, on disk.
    bytes: u64,
    folder: String,
}

/// A server's snapshots, newest first.
#[tauri::command]
#[specta::specta]
pub fn server_snapshots(name: String) -> R<Snapshots> {
    let info = get(&name)?;
    let list = snapshots::list(&info);
    Ok(Snapshots { bytes: list.iter().map(|s| s.bytes).sum(), folder: snapshots::dir(&info).display().to_string(), list })
}

/// Takes a snapshot of a server's world (it may run); without a name, the time now.
#[tauri::command]
#[specta::specta]
pub async fn server_snapshot(name: String, snapshot: Option<String>) -> R<snapshots::Snapshot> {
    let info = get(&name)?;
    let snapshot = snapshot.filter(|s| !s.trim().is_empty()).map(|s| s.trim().to_string()).unwrap_or_else(snapshots::default_name);
    async_runtime::spawn_blocking(move || snapshots::take(&info, &snapshot)).await.map_err(err)?.map_err(err)
}

/// Puts a snapshot back (a running server is stopped and started again); what happens comes as `server-update` events.
#[tauri::command]
#[specta::specta]
pub async fn server_snapshot_restore(app: AppHandle, name: String, snapshot: String) -> R<String> {
    let info = get(&name)?;
    async_runtime::spawn_blocking(move || {
        let server = info.name.clone();
        snapshots::restore(&info, &snapshot, &Keyring, std::time::Duration::from_secs(600), &mut |line| {
            let _ = app.emit("server-update", Line { server: server.clone(), line: line.to_string() });
        })
        .map(|_| format!("Snapshot {snapshot} is back on server {server}."))
    })
    .await
    .map_err(err)?
    .map_err(err)
}

#[tauri::command]
#[specta::specta]
pub fn server_snapshot_delete(name: String, snapshot: String) -> R<()> {
    snapshots::delete(&get(&name)?, &snapshot).map_err(err)
}
