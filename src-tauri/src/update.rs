//! Auto-update from GitHub Releases (signed with the key whose public half is in tauri.conf.json).
//! Release builds check at start; the tray and the window can check on demand. Nothing installs without a
//! click.

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::UpdaterExt;

#[derive(Clone, Serialize, specta::Type)]
pub struct UpdateInfo {
    pub current: String,
    pub version: String,
    pub notes: Option<String>,
    pub date: Option<String>,
}

/// The updater; debug builds can point it at a local test server with `STILLSUIT_UPDATE_ENDPOINT`
/// (the signature is still checked against the public key from tauri.conf.json; a plain-http test server
/// also needs `--config '{"plugins":{"updater":{"dangerousInsecureTransportProtocol":true}}}'`).
fn updater(app: &AppHandle) -> Result<tauri_plugin_updater::Updater, String> {
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("STILLSUIT_UPDATE_ENDPOINT") {
        let url = url.parse().map_err(|e| format!("{e}"))?;
        return app
            .updater_builder()
            .endpoints(vec![url])
            .map_err(|e| e.to_string())?
            .build()
            .map_err(|e| e.to_string());
    }
    app.updater().map_err(|e| e.to_string())
}

/// Debug builds: download and verify the update without installing it. Returns the size in bytes.
#[cfg(debug_assertions)]
#[tauri::command]
#[specta::specta]
pub async fn dev_update_download(app: AppHandle) -> Result<usize, String> {
    let update = updater(&app)?.check().await.map_err(|e| e.to_string())?.ok_or("no update")?;
    let bytes = update.download(|_, _| {}, || {}).await.map_err(|e| e.to_string())?;
    Ok(bytes.len())
}

/// Looks for a newer release. `Ok(None)` when up to date.
pub async fn check(app: &AppHandle) -> Result<Option<UpdateInfo>, String> {
    let updater = updater(app)?;
    let update = updater.check().await.map_err(|e| e.to_string())?;
    Ok(update.map(|u| UpdateInfo {
        current: u.current_version.clone(),
        version: u.version.clone(),
        notes: u.body.clone(),
        date: u.date.map(|d| d.to_string()),
    }))
}

/// Checks and tells the window and the desktop when there is a new version.
pub async fn check_and_announce(app: &AppHandle, quiet_when_current: bool) {
    match check(app).await {
        Ok(Some(info)) => {
            let _ = app.emit("update-available", info.clone());
            let _ = app
                .notification()
                .builder()
                .title("STILLSUIT")
                .body(format!("Version {} is available (you have {}).", info.version, info.current))
                .show();
        }
        Ok(None) if !quiet_when_current => {
            let _ = app.notification().builder().title("STILLSUIT").body("STILLSUIT is up to date.").show();
        }
        Ok(None) => {}
        Err(e) if !quiet_when_current => {
            let _ = app.notification().builder().title("STILLSUIT").body(format!("Update check failed: {e}")).show();
        }
        Err(_) => {}
    }
}

#[tauri::command]

#[specta::specta]
pub async fn update_check(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    check(&app).await
}

/// Downloads, verifies the signature, installs and restarts.
#[tauri::command]
#[specta::specta]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    let updater = updater(&app)?;
    let update = updater.check().await.map_err(|e| e.to_string())?.ok_or("already up to date")?;
    let emitter = app.clone();
    let mut downloaded = 0usize;
    update
        .download_and_install(
            move |chunk, total| {
                downloaded += chunk;
                let _ = emitter.emit("update-progress", (downloaded, total));
            },
            || {},
        )
        .await
        .map_err(|e| e.to_string())?;
    app.restart();
}
