//! Files the user picks: settings to another computer (export / import) and the own console commands.

use serde::Serialize;
use stillsuit_core::console_cmds::{self, Command};
use tauri::{AppHandle, async_runtime};
use crate::{err, CmdResult};


/// Asks where to save a JSON file (`None`: cancelled).
async fn save_dialog(app: AppHandle, title: &'static str, file_name: String, filter: &'static str) -> CmdResult<Option<std::path::PathBuf>> {
    use tauri_plugin_dialog::DialogExt;
    let picked = async_runtime::spawn_blocking(move || app.dialog().file().set_title(title).set_file_name(file_name).add_filter(filter, &["json"]).blocking_save_file())
        .await
        .map_err(err)?;
    picked.map(|f| f.into_path().map_err(err)).transpose()
}

/// Asks for a JSON file to read (`None`: cancelled).
async fn open_dialog(app: AppHandle, title: &'static str, filter: &'static str) -> CmdResult<Option<std::path::PathBuf>> {
    use tauri_plugin_dialog::DialogExt;
    let picked = async_runtime::spawn_blocking(move || app.dialog().file().set_title(title).add_filter(filter, &["json"]).blocking_pick_file())
        .await
        .map_err(err)?;
    picked.map(|f| f.into_path().map_err(err)).transpose()
}

/// Reads a picked file, refusing one larger than `max` bytes (`what` names the kind of file in the message).
fn read_limited(path: &std::path::Path, max: u64, what: &str) -> CmdResult<String> {
    let meta = std::fs::metadata(path).map_err(err)?;
    if meta.len() > max {
        return Err(format!("this file is too large to be a {what}"));
    }
    std::fs::read_to_string(path).map_err(err)
}

// ---- settings to another computer (export / import) ----

#[derive(Serialize, specta::Type)]
pub struct SettingsFile {
    path: String,
    app_version: String,
    created: String,
    changes: Vec<stillsuit_core::settings_io::Change>,
    /// View choices to put into the UI's storage.
    ui: std::collections::BTreeMap<String, String>,
}

fn read_settings(path: &std::path::Path) -> CmdResult<stillsuit_core::settings_io::Bundle> {
    stillsuit_core::settings_io::parse(&read_limited(path, 16 * 1024 * 1024, "STILLSUIT settings file")?).map_err(err)
}

/// Writes the settings to a file the user picks. Returns its path, or nothing when the dialog was cancelled.
#[tauri::command]
#[specta::specta]
pub async fn settings_export(app: AppHandle, ui: std::collections::BTreeMap<String, String>) -> CmdResult<Option<String>> {
    let b = stillsuit_core::settings_io::export(ui).map_err(err)?;
    let text = serde_json::to_string_pretty(&b).map_err(err)?;
    let name = stillsuit_core::settings_io::file_name();
    let Some(path) = save_dialog(app, "Export STILLSUIT settings", name, "STILLSUIT settings").await? else { return Ok(None) };
    std::fs::write(&path, text).map_err(err)?;
    Ok(Some(path.display().to_string()))
}

/// Lets the user pick a settings file and tells what importing it would change (nothing is written yet).
#[tauri::command]
#[specta::specta]
pub async fn settings_open(app: AppHandle) -> CmdResult<Option<SettingsFile>> {
    let Some(file) = open_dialog(app, "Import STILLSUIT settings", "STILLSUIT settings").await? else { return Ok(None) };
    let b = read_settings(&file)?;
    let path = file.display().to_string();
    let changes = stillsuit_core::settings_io::preview(&b);
    Ok(Some(SettingsFile { path, app_version: b.app_version, created: b.created, changes, ui: b.ui }))
}

/// Imports the chosen files of a settings file (read again, checked again). Returns the backup folder of the
/// replaced files, if any.
#[tauri::command]
#[specta::specta]
pub async fn settings_import(path: String, only: Vec<String>) -> CmdResult<Option<String>> {
    let b = read_settings(std::path::Path::new(&path))?;
    let backup = stillsuit_core::settings_io::apply(&b, &only).map_err(err)?;
    stillsuit_core::diag::log("info", &format!("settings imported: {} file(s)", only.len()));
    Ok(backup.map(|p| p.display().to_string()))
}

// ---- console commands: shipped ones, own ones (commands.toml), import and export ----

#[derive(Serialize, specta::Type)]
pub struct ConsoleCommands {
    shipped: Vec<Command>,
    own: Vec<Command>,
}

#[tauri::command]

#[specta::specta]
pub fn commands_get() -> CmdResult<ConsoleCommands> {
    Ok(ConsoleCommands { shipped: console_cmds::shipped(), own: console_cmds::own().map_err(err)? })
}

#[tauri::command]

#[specta::specta]
pub fn commands_save(own: Vec<Command>) -> CmdResult<()> {
    console_cmds::save(&own).map_err(err)
}

/// Writes the own commands to a file the user picks; returns its path (none when cancelled).
#[tauri::command]
#[specta::specta]
pub async fn commands_export(app: AppHandle) -> CmdResult<Option<String>> {
    let own = console_cmds::own().map_err(err)?;
    let text = console_cmds::export(&own).map_err(err)?;
    let Some(p) = save_dialog(app, "Export console commands", "stillsuit-commands.json".into(), "STILLSUIT commands").await? else { return Ok(None) };
    std::fs::write(&p, text).map_err(err)?;
    Ok(Some(p.display().to_string()))
}

#[derive(Serialize, specta::Type)]
pub struct CommandsImported {
    added: usize,
    replaced: usize,
    own: Vec<Command>,
}

/// Reads a commands file the user picks and adds its commands to the own ones (same name: replaced).
#[tauri::command]
#[specta::specta]
pub async fn commands_import(app: AppHandle) -> CmdResult<Option<CommandsImported>> {
    let Some(p) = open_dialog(app, "Import console commands", "STILLSUIT commands").await? else { return Ok(None) };
    let text = read_limited(&p, 2_000_000, "STILLSUIT commands file")?;
    let imported = console_cmds::import(&text).map_err(err)?;
    let mut own = console_cmds::own().map_err(err)?;
    let (added, replaced) = console_cmds::merge(&mut own, imported);
    console_cmds::save(&own).map_err(err)?;
    Ok(Some(CommandsImported { added, replaced, own }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picked_file_has_a_limit() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("x.json");
        std::fs::write(&f, "12345").unwrap();
        assert_eq!(read_limited(&f, 5, "settings file").unwrap(), "12345");
        assert!(read_limited(&f, 4, "settings file").unwrap_err().contains("too large to be a settings file"));
        assert!(read_settings(&f).is_err(), "not a settings file");
    }
}
