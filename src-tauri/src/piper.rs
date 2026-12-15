//! Piper voices, downloaded on request into STILLSUIT's data folder.

use serde::Serialize;
use tauri::{AppHandle, async_runtime, Emitter};
use crate::{err, CmdResult};

// ---- Piper voices, downloaded on request into STILLSUIT's data folder ----

#[tauri::command]

#[specta::specta]
pub fn piper_status() -> stillsuit_core::piper::Status {
    stillsuit_core::piper::status()
}

#[derive(Clone, Serialize, specta::Type)]
pub struct PiperProgress {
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
#[specta::specta]
pub async fn piper_install(app: AppHandle) -> CmdResult<stillsuit_core::piper::Status> {
    stillsuit_core::piper::install(&mut piper_progress(&app, "piper")).await.map_err(err)?;
    stillsuit_core::diag::log("info", "piper downloaded");
    Ok(stillsuit_core::piper::status())
}

/// Downloads a voice of the list.
#[tauri::command]
#[specta::specta]
pub async fn piper_voice_install(app: AppHandle, id: String) -> CmdResult<stillsuit_core::piper::Status> {
    stillsuit_core::piper::install_voice(&id, &mut piper_progress(&app, &id)).await.map_err(err)?;
    stillsuit_core::diag::log("info", &format!("piper voice downloaded: {id}"));
    Ok(stillsuit_core::piper::status())
}

#[tauri::command]

#[specta::specta]
pub fn piper_voice_remove(id: String) -> CmdResult<stillsuit_core::piper::Status> {
    stillsuit_core::piper::remove_voice(&id).map_err(err)?;
    Ok(stillsuit_core::piper::status())
}

/// Removes Piper and all its voices (the whole folder).
#[tauri::command]
#[specta::specta]
pub fn piper_remove_all() -> CmdResult<stillsuit_core::piper::Status> {
    stillsuit_core::piper::remove_all().map_err(err)?;
    Ok(stillsuit_core::piper::status())
}

/// Says `text` with one Piper voice, and waits until it is spoken.
#[tauri::command]
#[specta::specta]
pub async fn piper_try(id: String, rate: Option<i32>, text: String) -> CmdResult<()> {
    async_runtime::spawn_blocking(move || stillsuit_core::piper::speak(Some(&id), rate, &text)).await.map_err(err)?.map_err(err)
}
