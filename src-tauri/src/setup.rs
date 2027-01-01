//! Setup from the app: profiles (create, edit, rename, delete, default), logins, the local server's files and
//! Steam key, player accounts on private servers, and a test build of the profile's code.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use stillsuit_core::{
    doctor::{self, Check, RealSystem},
    paths,
    profile::{valid_name, Auth, Kind, Profile, Profiles},
    secrets::{self, Keyring, SecretStore},
    server,
    setup,
};
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

use crate::{err, CmdResult as R};

fn load() -> R<Profiles> {
    Profiles::load().map_err(err)
}

fn some(s: Option<String>) -> Option<String> {
    s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

#[derive(Deserialize, specta::Type)]
pub struct ProfileInput {
    pub kind: Kind,
    pub url: String,
    pub shard: Option<String>,
    pub branch: Option<String>,
    pub auth: Auth,
    pub username: Option<String>,
    pub compose_file: Option<String>,
    /// One of STILLSUIT's servers (local profiles without their own compose file); none: "default".
    #[serde(default)]
    pub server: Option<String>,
    /// The bot suggested for deploy (one of My bots).
    #[serde(default)]
    pub bot: Option<String>,
    /// The setup wizard's code step: a folder (and build command) that becomes one of My bots for this profile.
    #[serde(default)]
    pub code_dir: Option<String>,
    #[serde(default)]
    pub build_command: Option<String>,
}

#[derive(Serialize, specta::Type)]
pub struct ProfileDetail {
    pub name: String,
    pub is_default: bool,
    pub profile: Profile,
    pub has_login: bool,
    pub managed: bool,
    pub compose_in_use: Option<String>,
}

/// True before the first profile was ever saved (the wizard then opens).
#[tauri::command]
#[specta::specta]
pub fn first_run() -> bool {
    !Profiles::path().exists()
}

#[tauri::command]

#[specta::specta]
pub fn profile_details() -> R<Vec<ProfileDetail>> {
    stillsuit_core::mybots::adopt_from_profiles();
    let all = load()?;
    Ok(all
        .profiles
        .iter()
        .map(|(name, p)| ProfileDetail {
            name: name.clone(),
            is_default: all.default.as_deref() == Some(name),
            has_login: setup::has_login(name, p, &Keyring),
            managed: p.is_managed(),
            compose_in_use: p.compose_file().map(|f| f.display().to_string()),
            profile: p.clone(),
        })
        .collect())
}

fn taken(name: &str) -> String {
    format!("a profile {name} exists already: pick another name, or change that one under Settings → Profiles")
}

/// Creates or updates a profile; with `original` set to another name, renames it (and moves its secret).
#[tauri::command]
#[specta::specta]
pub fn profile_save(original: Option<String>, name: String, input: ProfileInput) -> R<()> {
    let name = name.trim().to_string();
    if !valid_name(&name) {
        return Err("name: letters, digits, - and _".into());
    }
    let mut all = load()?;
    // The wizard's first profile may replace the one that is there without a file.
    if original.is_none() && all.profiles.contains_key(&name) && Profiles::path().exists() {
        return Err(taken(&name));
    }
    // Shard colours are set apart (Settings → Profiles → Shards) and kept here.
    let before = all.profiles.get(original.as_deref().unwrap_or(&name));
    let shard_colors = before.map(|p| p.shard_colors.clone()).unwrap_or_default();
    let record_bucket = before.is_some_and(|p| p.record_bucket);
    let p = Profile {
        kind: input.kind,
        url: input.url.trim().trim_end_matches('/').to_string(),
        shard: some(input.shard),
        shard_colors,
        record_bucket,
        branch: some(input.branch).unwrap_or_else(|| "default".into()),
        auth: input.auth,
        username: some(input.username),
        compose_file: if input.kind == Kind::Local { some(input.compose_file.clone()).map(PathBuf::from) } else { None },
        server: if input.kind == Kind::Local && some(input.compose_file).is_none() {
            some(input.server).filter(|s| s != stillsuit_core::servers::DEFAULT)
        } else {
            None
        },
        bot: some(input.bot),
        code_dir: some(input.code_dir).map(PathBuf::from),
        build_command: some(input.build_command),
    };
    p.validate().map_err(err)?;
    if let Some(old) = original.filter(|o| *o != name) {
        if all.profiles.contains_key(&name) {
            return Err(taken(&name));
        }
        for what in ["password", "token"] {
            if let Some(s) = Keyring.get(&secrets::profile_key(&old, what)).map_err(err)? {
                Keyring.set(&secrets::profile_key(&name, what), &s).map_err(err)?;
            }
        }
        setup::logout(&old, &Keyring).map_err(err)?;
        let was_default = all.default.as_deref() == Some(old.as_str());
        all.remove(&old).map_err(err)?;
        if was_default {
            all.default = Some(name.clone());
        }
    }
    all.insert(&name, p).map_err(err)?;
    all.save().map_err(err)?;
    // A code folder from the wizard becomes one of My bots, suggested for this profile.
    stillsuit_core::mybots::adopt_from_profiles();
    Ok(())
}

#[tauri::command]

#[specta::specta]
pub fn profile_delete(name: String) -> R<()> {
    let mut all = load()?;
    all.remove(&name).map_err(err)?;
    setup::logout(&name, &Keyring).map_err(err)?;
    all.save().map_err(err)
}

#[tauri::command]

#[specta::specta]
pub fn profile_default(name: String) -> R<()> {
    let mut all = load()?;
    all.resolve(Some(&name)).map_err(err)?;
    all.default = Some(name);
    all.save().map_err(err)
}

/// Checks the password or token with the server and stores it in the keychain. Returns the username.
#[tauri::command]
#[specta::specta]
pub async fn profile_login(name: String, secret: String) -> R<String> {
    let all = load()?;
    let (name, p) = all.resolve(Some(&name)).map_err(err)?;
    setup::login(&name, p, secret.trim(), &Keyring).await.map_err(err)
}

#[tauri::command]

#[specta::specta]
pub fn profile_logout(name: String) -> R<()> {
    setup::logout(&name, &Keyring).map_err(err)
}

/// Logs a profile in with a username and password, switching it to password login (local servers start without).
#[tauri::command]
#[specta::specta]
pub async fn profile_login_as(name: String, username: String, password: String) -> R<String> {
    let username = username.trim().to_string();
    if username.is_empty() {
        return Err("a username is needed".into());
    }
    let mut all = load()?;
    let (name, p) = all.resolve(Some(&name)).map(|(n, p)| (n, p.clone())).map_err(err)?;
    let mut p = p;
    p.auth = Auth::Password;
    p.username = Some(username);
    // Check the login first; the profile only changes when it works.
    let user = setup::login(&name, &p, &password, &Keyring).await.map_err(err)?;
    all.insert(&name, p).map_err(err)?;
    all.save().map_err(err)?;
    Ok(user)
}

fn local_cli(name: &str) -> R<server::ServerCli> {
    let all = load()?;
    let (name, p) = all.resolve(Some(name)).map_err(err)?;
    if p.kind != Kind::Local {
        return Err("only on local servers".into());
    }
    server::ServerCli::for_profile(&name, p).map_err(err)
}

/// The players on a local server (not Invader, Source Keeper or bots STILLSUIT placed for a scenario).
#[tauri::command]
#[specta::specta]
pub async fn local_players(name: String) -> R<Vec<String>> {
    let cli = local_cli(&name)?;
    tauri::async_runtime::spawn_blocking(move || {
        let v = cli
            .json("storage.db.users.find({}).then((us) => us.filter((u) => u.username && u._id !== '2' && u._id !== '3' && !u.bot).map((u) => u.username))")
            .map_err(|e| format!("{e} (is the server running?)"))?;
        let mut names: Vec<String> = serde_json::from_value(v).map_err(err)?;
        names.sort_by_key(|n| n.to_lowercase());
        Ok(names)
    })
    .await
    .map_err(err)?
}

/// Sets a new password for a player on a local server (screepsmod-auth, through the server's CLI), then logs the
/// profile in with it. The password goes to the server over stdin, not on a command line, and is not logged.
#[tauri::command]
#[specta::specta]
pub async fn local_set_password(name: String, username: String, password: String) -> R<String> {
    if password.len() < 8 {
        return Err("the password needs 8 or more characters".into());
    }
    let cli = local_cli(&name)?;
    let user = username.trim().to_string();
    let u = user.clone();
    let pw = password.clone();
    tauri::async_runtime::spawn_blocking(move || -> R<()> {
        let quoted = serde_json::to_string(&u).map_err(err)?;
        let found = cli
            .json(&format!("storage.db.users.findOne({{ usernameLower: {}.toLowerCase() }}).then((u) => !!u)", quoted))
            .map_err(|e| format!("{e} (is the server running?)"))?;
        if found != serde_json::Value::Bool(true) {
            return Err(format!("no player {u} on this server"));
        }
        let pq = serde_json::to_string(&pw).map_err(err)?;
        cli.run(&format!("auth.setPassword({quoted}, {pq})"))
            .map_err(|e| format!("setting the password failed (does the server have screepsmod-auth?): {e}"))?;
        Ok(())
    })
    .await
    .map_err(err)??;
    stillsuit_core::diag::log("info", &format!("profile {name}: new password set for a player on its local server"));
    profile_login_as(name, user, password).await
}

/// The player a local profile logs in as when STILLSUIT does it on its own: the profile's username, else "player" (usernames need 3 or more characters).
fn auto_player(p: &Profile) -> String {
    p.username.clone().filter(|u| !u.trim().is_empty()).unwrap_or_else(|| "player".into())
}

/// Logs a local profile in without asking for a password: STILLSUIT sets a random one for the player (the
/// profile's username, else "player") through the server's CLI, creating the player first if there is none, and keeps
/// it in the keychain. Only for local servers; the UI asks first.
#[tauri::command]
#[specta::specta]
pub async fn local_auto_login(name: String) -> R<String> {
    let all = load()?;
    let (name, p) = all.resolve(Some(&name)).map(|(n, p)| (n, p.clone())).map_err(err)?;
    if p.kind != Kind::Local {
        return Err("only on local servers".into());
    }
    let user = auto_player(&p);
    let password = stillsuit_core::scenario::random_password();
    let exists = local_players(name.clone()).await?.iter().any(|u| u.eq_ignore_ascii_case(&user));
    if exists {
        local_set_password(name, user, password).await
    } else {
        stillsuit_core::diag::log("info", &format!("profile {name}: created a player on its local server and logged in"));
        account_create(name, user, password).await
    }
}

/// Creates a player account on the profile's server (screepsmod-auth), then logs the profile in with it.
#[tauri::command]
#[specta::specta]
pub async fn account_create(name: String, username: String, password: String) -> R<String> {
    let mut all = load()?;
    let (name, p) = all.resolve(Some(&name)).map(|(n, p)| (n, p.clone())).map_err(err)?;
    setup::register_account(&p.url, username.trim(), &password).await.map_err(err)?;
    let mut p = p;
    p.auth = Auth::Password;
    p.username = Some(username.trim().to_string());
    all.insert(&name, p.clone()).map_err(err)?;
    all.save().map_err(err)?;
    setup::login(&name, &p, &password, &Keyring).await.map_err(err)
}

#[derive(Serialize, specta::Type)]
pub struct LocalSetup {
    pub dir: String,
    pub written: Vec<String>,
    pub steam_key: bool,
}

#[tauri::command]

#[specta::specta]
pub fn local_status() -> LocalSetup {
    let dir = paths::managed_server_dir();
    LocalSetup {
        written: vec![],
        steam_key: Keyring.get(secrets::STEAM_KEY).ok().flatten().is_some(),
        dir: dir.display().to_string(),
    }
}

/// Writes the managed server's files (keeping existing ones) and stores the Steam key if one is given.
#[tauri::command]
#[specta::specta]
pub fn local_setup(steam_key: Option<String>) -> R<LocalSetup> {
    if let Some(key) = some(steam_key) {
        if key.len() != 32 || !key.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("a Steam Web API key has 32 hex characters".into());
        }
        Keyring.set(secrets::STEAM_KEY, &key).map_err(err)?;
    }
    let dir = paths::managed_server_dir();
    let written = server::write_templates(&dir, false).map_err(err)?;
    Ok(LocalSetup {
        dir: dir.display().to_string(),
        written: written.iter().map(|p| p.display().to_string()).collect(),
        steam_key: Keyring.get(secrets::STEAM_KEY).map_err(err)?.is_some(),
    })
}

#[tauri::command]

#[specta::specta]
pub fn docker_checks() -> Vec<Check> {
    doctor::docker_checks(&RealSystem)
}

/// A question with OK and Cancel (or own labels) in a native dialog; true for OK. The webview's `window.confirm` is
/// replaced by the dialog plugin with one that returns a promise, so `if (!confirm(…))` never stops; the UI asks here.
#[tauri::command]
#[specta::specta]
pub async fn confirm_dialog(app: AppHandle, message: String, ok: Option<String>, cancel: Option<String>) -> bool {
    use tauri_plugin_dialog::{MessageDialogButtons, MessageDialogKind};
    let buttons = match (ok, cancel) {
        (None, None) => MessageDialogButtons::OkCancel,
        (o, c) => MessageDialogButtons::OkCancelCustom(o.unwrap_or_else(|| "OK".into()), c.unwrap_or_else(|| "Cancel".into())),
    };
    tauri::async_runtime::spawn_blocking(move || {
        app.dialog().message(message).title("STILLSUIT").kind(MessageDialogKind::Warning).buttons(buttons).blocking_show()
    })
    .await
    .unwrap_or(false)
}

#[tauri::command]

#[specta::specta]
pub async fn pick_folder(app: AppHandle, title: String) -> R<Option<String>> {
    tauri::async_runtime::spawn_blocking(move || app.dialog().file().set_title(title).blocking_pick_folder())
        .await
        .map_err(err)
        .map(|f| f.map(|f| f.to_string()))
}

#[tauri::command]

#[specta::specta]
pub async fn pick_file(app: AppHandle, title: String) -> R<Option<String>> {
    tauri::async_runtime::spawn_blocking(move || {
        app.dialog().file().set_title(title).add_filter("Compose file", &["yml", "yaml"]).blocking_pick_file()
    })
    .await
    .map_err(err)
    .map(|f| f.map(|f| f.to_string()))
}

/// Opens an https link in the system browser (help pages such as the Steam key or token page).
#[tauri::command]
#[specta::specta]
pub fn open_url(app: AppHandle, url: String) -> R<()> {
    use tauri_plugin_opener::OpenerExt;
    if !url.starts_with("https://") {
        return Err("only https links".into());
    }
    if let Some(done) = stillsuit_core::proc::open_from_appimage(&url) {
        return done.map_err(err);
    }
    app.opener().open_url(url, None::<&str>).map_err(err)
}

#[derive(Serialize, specta::Type)]
pub struct LinksView {
    pub groups: Vec<stillsuit_core::links::Group>,
    pub user_file: String,
    pub problem: Option<String>,
}

/// The Links tab: shipped links plus the user's `links.toml`.
#[tauri::command]
#[specta::specta]
pub fn links_list() -> LinksView {
    let (groups, problem) = stillsuit_core::links::load();
    LinksView { groups, user_file: stillsuit_core::links::user_path().display().to_string(), problem }
}

/// Examples from the official API documentation, read from docs.screeps.com at runtime (cached for a week).
#[tauri::command]
#[specta::specta]
pub async fn api_examples(refresh: bool) -> stillsuit_core::docs::Examples {
    stillsuit_core::docs::examples(refresh).await
}

#[derive(Serialize, specta::Type)]
pub struct UiPrefsView {
    pub prefs: stillsuit_core::ui_prefs::UiPrefs,
    pub file: String,
    pub problem: Option<String>,
}

/// The tab bar's settings: hidden tabs and own tabs.
#[tauri::command]
#[specta::specta]
pub fn ui_prefs_get() -> UiPrefsView {
    let (prefs, problem) = stillsuit_core::ui_prefs::UiPrefs::load();
    UiPrefsView { prefs, file: stillsuit_core::ui_prefs::path().display().to_string(), problem }
}

#[tauri::command]

#[specta::specta]
pub fn ui_prefs_save(prefs: stillsuit_core::ui_prefs::UiPrefs) -> R<()> {
    prefs.save().map_err(err)
}

/// Opens a web page (an own tab that does not allow embedding) in a window of its own. The window is in no
/// capability, so the page gets no access to the app's commands.
#[tauri::command]
#[specta::specta]
pub fn open_web_window(app: AppHandle, name: String, url: String) -> R<()> {
    use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
    if !url.starts_with("https://") {
        return Err("only https addresses".into());
    }
    let parsed: tauri::Url = url.parse().map_err(err)?;
    let label = format!("web-{}", name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect::<String>());
    if let Some(w) = app.get_webview_window(&label) {
        w.navigate(parsed).map_err(err)?;
        w.show().map_err(err)?;
        return w.set_focus().map_err(err);
    }
    WebviewWindowBuilder::new(&app, label, WebviewUrl::External(parsed))
        .title(format!("{name} · STILLSUIT"))
        .inner_size(1100.0, 800.0)
        .build()
        .map_err(err)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::{since, LoginOf, Since};

    fn input(url: &str) -> ProfileInput {
        ProfileInput {
            kind: Kind::Mmo, url: url.into(), shard: Some(" shard3 ".into()), branch: None, auth: stillsuit_core::profile::Auth::Token, username: None,
            compose_file: None, server: None, bot: None, code_dir: None, build_command: None,
        }
    }

    // (Renaming is left out: it moves the login in the real keychain.)
    #[test]
    fn a_new_profile_never_replaces_another() {
        let _dirs = crate::test_dirs();
        assert!(first_run());
        assert!(profile_save(None, "no spaces".into(), input("https://a.example")).is_err());
        assert!(first_run(), "nothing written");
        profile_save(None, " one ".into(), input("https://a.example/")).unwrap();
        let one = load().unwrap().profiles["one"].clone();
        assert_eq!((one.url.as_str(), one.shard.as_deref(), one.branch.as_str()), ("https://a.example", Some("shard3"), "default"), "tidied up");

        let refused = profile_save(None, "one".into(), input("https://b.example")).unwrap_err();
        assert!(refused.contains("a profile one exists already"), "{refused}");
        profile_save(None, "two".into(), input("https://b.example")).unwrap();
        assert!(profile_save(Some("two".into()), "one".into(), input("https://b.example")).is_err(), "nor by a new name");
        let all = load().unwrap();
        assert_eq!((all.profiles["one"].url.as_str(), all.profiles["two"].url.as_str()), ("https://a.example", "https://b.example"));
    }

    #[test]
    fn what_became_of_a_profile() {
        let _dirs = crate::test_dirs();
        profile_save(None, "one".into(), input("https://a.example")).unwrap();
        let then = LoginOf::new("one", &load().unwrap().profiles["one"]);
        assert_eq!(since("one", &then), Since::Same);
        // Another branch is no other login.
        profile_save(Some("one".into()), "one".into(), ProfileInput { branch: Some("dev".into()), ..input("https://a.example") }).unwrap();
        assert_eq!(since("one", &then), Since::Same);
        profile_save(Some("one".into()), "one".into(), input("https://b.example")).unwrap();
        assert_eq!(since("one", &then), Since::Changed);
        assert_eq!(since("two", &then), Since::Gone);
    }
}
