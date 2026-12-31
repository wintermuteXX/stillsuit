//! Your own bots in the app (Bots → My bots): list, add/change/remove, test build, and deploy to a profile.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use stillsuit_core::{
    branches::{self, CodeBranch},
    deploy::{self, DeployRecord, GitInfo, PastDeploy},
    mybots::{self, BotRef, MyBot},
    profile::Profiles,
    secrets::Keyring,
    session::Session,
};
use tauri::{AppHandle, Emitter, State};

use crate::{err, AppState, CmdResult as R};

#[derive(Serialize, specta::Type)]
pub struct MyBotView {
    #[serde(flatten)]
    pub bot: MyBot,
    /// The folder exists.
    pub found: bool,
    pub git: Option<GitInfo>,
    /// Profiles that suggest this bot for deploy.
    pub profiles: Vec<String>,
}

#[tauri::command]

#[specta::specta]
pub fn mybots_list() -> R<Vec<MyBotView>> {
    let profiles = Profiles::load().unwrap_or_default();
    Ok(mybots::load()
        .map_err(err)?
        .into_iter()
        .map(|b| MyBotView {
            found: b.dir.is_dir(),
            git: deploy::git_info(&b.dir),
            profiles: profiles.profiles.iter().filter(|(_, p)| p.bot.as_deref() == Some(&b.name)).map(|(n, _)| n.clone()).collect(),
            bot: b,
        })
        .collect())
}

#[derive(Deserialize, specta::Type)]
pub struct MyBotInput {
    pub name: String,
    pub dir: String,
    pub build: Option<String>,
}

#[tauri::command]

#[specta::specta]
pub fn mybot_save(original: Option<String>, input: MyBotInput) -> R<()> {
    let build = input.build.map(|b| b.trim().to_string()).filter(|b| !b.is_empty());
    mybots::save(original.as_deref(), MyBot { name: input.name.trim().into(), dir: PathBuf::from(input.dir.trim()), build }).map_err(err)
}

#[tauri::command]

#[specta::specta]
pub fn mybot_remove(name: String) -> R<()> {
    mybots::remove(&name).map_err(err)
}

#[derive(Serialize, specta::Type)]
pub struct BuildResult {
    pub modules: Vec<String>,
    pub bytes: usize,
    pub git: Option<GitInfo>,
}

/// Builds (if the bot has a build command) and collects the code, without uploading.
#[tauri::command]
#[specta::specta]
pub async fn mybot_build(name: String) -> R<BuildResult> {
    let c = mybots::code(&BotRef::Mine(name), &mut |_| {}).await.map_err(err)?;
    Ok(BuildResult { modules: c.modules.keys().cloned().collect(), bytes: c.bytes, git: c.git })
}

#[derive(Serialize, Clone, specta::Type)]
struct DeployLine {
    profile: String,
    line: String,
}

/// Uploads a bot (`mine:<name>` or `bot:<id>`) to a profile's branch; the UI asks first. Progress as
/// `deploy-log` events.
#[tauri::command]
#[specta::specta]
pub async fn bot_deploy(app: AppHandle, bot: String, profile: String) -> R<DeployRecord> {
    let bot = BotRef::parse(&bot).map_err(err)?;
    let profiles = Profiles::load().map_err(err)?;
    let (name, p) = profiles.resolve(Some(&profile)).map_err(err)?;
    let emit = |line: &str| {
        let _ = app.emit("deploy-log", DeployLine { profile: name.clone(), line: line.to_string() });
    };
    let session = Session::open(&name, p, &Keyring).await.map_err(err)?;
    let code = mybots::code(&bot, &mut |l| emit(l)).await.map_err(err)?;
    let r = deploy::deploy(&name, p, &session, &code, emit).await.map_err(err)?;
    stillsuit_core::diag::log("info", &format!("deployed {} to {name} (branch {})", code.label, r.branch));
    Ok(r)
}

/// What went up to a profile, newest first.
#[tauri::command]
#[specta::specta]
pub fn deploy_history(profile: String) -> Vec<PastDeploy> {
    deploy::history(&profile)
}

/// Uploads the code of an earlier deploy (`at`) to the profile's branch again; the UI asks first.
#[tauri::command]
#[specta::specta]
pub async fn deploy_back(profile: String, at: u64) -> R<DeployRecord> {
    let profiles = Profiles::load().map_err(err)?;
    let (name, p) = profiles.resolve(Some(&profile)).map_err(err)?;
    let session = Session::open(&name, p, &Keyring).await.map_err(err)?;
    let r = deploy::back(&name, p, &session, at, |_| {}).await.map_err(err)?;
    stillsuit_core::diag::log("info", &format!("went back to {} on {name} (branch {})", r.bot.as_deref().unwrap_or("earlier code"), r.branch));
    Ok(r)
}

/// The code branches of the profile's player, with the one the world runs.
#[tauri::command]
#[specta::specta]
pub async fn branches_list(state: State<'_, AppState>, name: String) -> R<Vec<CodeBranch>> {
    let (name, p) = crate::profile(Some(&name))?;
    let s = crate::session(&state, &name, &p, false).await?;
    branches::list(&s).await.map_err(err)
}

/// Lets the world run another code branch (all shards); the UI asks first.
#[tauri::command]
#[specta::specta]
pub async fn branch_activate(state: State<'_, AppState>, name: String, branch: String) -> R<()> {
    let (name, p) = crate::profile(Some(&name))?;
    let s = crate::session(&state, &name, &p, false).await?;
    branches::set_active(&s, &branch).await.map_err(err)?;
    stillsuit_core::diag::log("info", &format!("{name}: the world now runs branch {branch}"));
    Ok(())
}
