//! Voice rules, edited in the app.

use serde::Serialize;
use tauri::{State, AppHandle};
use crate::{err, CmdResult, profile, VoiceRuntime};

// ---- voice rules, edited in the app ----

/// The voice rules a profile uses, and where they come from (its own file, the shared one, or the defaults).
#[tauri::command]
#[specta::specta]
pub fn rules_get(name: String) -> CmdResult<stillsuit_core::rules::Editable> {
    let (name, _) = profile(Some(&name))?;
    stillsuit_core::rules::editable(&name).map_err(err)
}

/// The built-in default rules, to start over from.
#[tauri::command]
#[specta::specta]
pub fn rules_defaults() -> CmdResult<stillsuit_core::rules::RuleFile> {
    stillsuit_core::rules::RuleFile::parse(stillsuit_core::rules::DEFAULT_RULES, std::path::Path::new("rules/default.toml")).map_err(err)
}

/// Checks and saves rules for the profile alone or for all profiles; voice that runs picks them up at once.
#[tauri::command]
#[specta::specta]
pub async fn rules_save(app: AppHandle, voice: State<'_, VoiceRuntime>, name: String, all: bool, file: stillsuit_core::rules::RuleFile) -> CmdResult<String> {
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
#[specta::specta]
pub fn rules_try(voice: State<'_, VoiceRuntime>, rule: stillsuit_core::rules::Rule, line: Option<String>, config: stillsuit_core::rules::VoiceConfig) -> CmdResult<String> {
    let text = stillsuit_core::rules::try_text(&rule, line.as_deref()).map_err(err)?;
    voice.speaker.set_config(config);
    voice.speaker.say(10, &text);
    Ok(text)
}

/// Which lines a pattern matches: the last console lines of the profile (while voice runs for it) and `extra`.
#[tauri::command]
#[specta::specta]
pub async fn rules_pattern(voice: State<'_, VoiceRuntime>, name: String, pattern: String, extra: Vec<String>) -> CmdResult<RulesPattern> {
    let mut lines = voice.recent_lines(&name);
    let recent = lines.len();
    lines.extend(extra.into_iter().filter(|l| !l.trim().is_empty()));
    let hits = stillsuit_core::rules::try_pattern(&pattern, &lines).map_err(err)?;
    Ok(RulesPattern { recent, hits })
}

#[derive(Serialize, specta::Type)]
pub struct RulesPattern {
    /// How many recent lines were tried (0 while voice does not run for the profile).
    recent: usize,
    hits: Vec<stillsuit_core::rules::PatternHit>,
}
