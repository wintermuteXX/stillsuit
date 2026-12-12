//! Settings → Servers: the local servers STILLSUIT runs (see stillsuit_core::servers), new ones, and taking in an
//! existing one (take over its compose file, or move its world in).

use std::path::PathBuf;

use serde::Serialize;
use stillsuit_core::{
    profile::{Auth, Kind, Profile, Profiles},
    secrets::Keyring,
    servers::{self, Existing, ServerInfo},
};
use tauri::{async_runtime, AppHandle, Emitter};

type R<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Serialize)]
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
pub async fn servers_list() -> R<Vec<ServerView>> {
    let all = Profiles::load().map_err(err)?;
    async_runtime::spawn_blocking(move || {
        servers::list()
            .into_iter()
            .map(|info| {
                let mut state = servers::state(&info);
                let mut activity = None;
                if state.as_deref() == Some("running") && !servers::ready(&info) {
                    state = Some("starting".into());
                    activity = servers::last_log_line(&info);
                }
                ServerView { url: info.url(), state, activity, profiles: users_of(&all, &info.name), info }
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

#[derive(Serialize)]
pub struct Created {
    server: ServerInfo,
    profile: String,
}

/// A new, empty server with a profile of the same name.
#[tauri::command]
pub fn server_create(name: String) -> R<Created> {
    let name = name.trim().to_string();
    let info = servers::create(&name, None, None).map_err(err)?;
    let mut all = Profiles::load().map_err(err)?;
    let profile = add_profile(&mut all, &name, info.url(), Some(name.clone()), None)?;
    Ok(Created { server: info, profile })
}

#[tauri::command]
pub async fn server_start(name: String) -> R<String> {
    let info = get(&name)?;
    async_runtime::spawn_blocking(move || servers::start(&info, &Keyring).map(|_| format!("Server {} is starting (port {}).", info.name, info.port)))
        .await
        .map_err(err)?
        .map_err(err)
}

#[tauri::command]
pub async fn server_stop(name: String) -> R<String> {
    let info = get(&name)?;
    async_runtime::spawn_blocking(move || servers::stop(&info).map(|_| format!("Server {} stopped; its world is kept.", info.name)))
        .await
        .map_err(err)?
        .map_err(err)
}

#[derive(Serialize, Clone)]
struct Line {
    server: String,
    line: String,
}

/// Updates one of our servers; the output comes as `server-update` events (as for a profile's server).
#[tauri::command]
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

/// Removes a server of ours. With `delete_world` its world (volume) goes too, for good. Not while a profile uses it.
#[tauri::command]
pub async fn server_remove(name: String, delete_world: bool) -> R<String> {
    let all = Profiles::load().map_err(err)?;
    let users = users_of(&all, &name);
    if !users.is_empty() {
        return Err(format!("profile {} uses it; delete that profile or give it another server first", users.join(", ")));
    }
    let n = name.clone();
    async_runtime::spawn_blocking(move || servers::remove(&n, delete_world)).await.map_err(err)?.map_err(err)?;
    stillsuit_core::diag::log("info", &format!("server {name} removed{}", if delete_world { " with its world" } else { "" }));
    Ok(if delete_world { format!("Server {name} and its world removed.") } else { format!("Server {name} removed; its world is kept in its Docker volume.") })
}

/// What an existing compose setup is (read only).
#[tauri::command]
pub async fn server_inspect(file: String) -> R<Existing> {
    async_runtime::spawn_blocking(move || servers::inspect(std::path::Path::new(&file))).await.map_err(err)?.map_err(err)
}

/// Take over: a local profile that keeps using the existing compose file.
#[tauri::command]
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
