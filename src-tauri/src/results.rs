//! The Highscores of Speedrun, Scenario and Duel: results in one model (see stillsuit_core::results).

use stillsuit_core::results::{self, ResultBoard, BotSeen, EloRow, LevelRow, ResultMatrix, TestInfo, TestKind};

/// The scenarios and benchmarks, with how many results each has.
#[tauri::command]
#[specta::specta]
pub async fn results_tests() -> Result<Vec<TestInfo>, String> {
    tauri::async_runtime::spawn_blocking(|| results::tests(&[])).await.map_err(|e| e.to_string())
}

/// One test's board: bots and versions ranked, and its history.
#[tauri::command]
#[specta::specta]
pub async fn results_board(name: String) -> Result<ResultBoard, String> {
    tauri::async_runtime::spawn_blocking(move || results::board(results::of_test(&name))).await.map_err(|e| e.to_string())
}

/// A speedrun's highscores: every bot's best tick for each room level.
#[tauri::command]
#[specta::specta]
pub async fn results_levels(name: String) -> Result<Vec<LevelRow>, String> {
    tauri::async_runtime::spawn_blocking(move || results::levels(&stillsuit_core::scenario::load_reports(&name))).await.map_err(|e| e.to_string())
}

fn of_kind(kind: TestKind) -> Vec<results::ResultEntry> {
    results::all(&[]).into_iter().filter(|e| e.kind == kind).collect()
}

/// The bots that have results in tests of this kind, the most recently tested first.
#[tauri::command]
#[specta::specta]
pub async fn results_bots(kind: TestKind) -> Result<Vec<BotSeen>, String> {
    tauri::async_runtime::spawn_blocking(move || results::bots(&of_kind(kind))).await.map_err(|e| e.to_string())
}

/// A bot over its six newest versions: every test of this kind it ran.
#[tauri::command]
#[specta::specta]
pub async fn results_matrix(bot: String, kind: TestKind) -> Result<ResultMatrix, String> {
    tauri::async_runtime::spawn_blocking(move || results::matrix(&of_kind(kind), &bot, 6)).await.map_err(|e| e.to_string())
}

/// The bots ranked over all duels (Elo).
#[tauri::command]
#[specta::specta]
pub async fn results_elo() -> Result<Vec<EloRow>, String> {
    tauri::async_runtime::spawn_blocking(|| results::duel_ranking(&[])).await.map_err(|e| e.to_string())
}
