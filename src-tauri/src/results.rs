//! Tests → Results: scenario runs and benchmark scores in one model (see stillsuit_core::results).

use stillsuit_core::results::{self, ResultBoard, BotSeen, ResultMatrix, TestInfo, TestKind};

/// The scenarios and benchmarks, with how many results each has.
#[tauri::command]
#[specta::specta]
pub async fn results_tests() -> Result<Vec<TestInfo>, String> {
    tauri::async_runtime::spawn_blocking(|| results::tests(&[])).await.map_err(|e| e.to_string())
}

/// One test's board: bots and versions ranked, and its history.
#[tauri::command]
#[specta::specta]
pub async fn results_board(kind: TestKind, name: String) -> Result<ResultBoard, String> {
    tauri::async_runtime::spawn_blocking(move || results::board(results::of_test(kind, &name))).await.map_err(|e| e.to_string())
}

/// The bots that have results, the most recently tested first.
#[tauri::command]
#[specta::specta]
pub async fn results_bots() -> Result<Vec<BotSeen>, String> {
    tauri::async_runtime::spawn_blocking(|| results::bots(&results::all(&[]))).await.map_err(|e| e.to_string())
}

/// A bot over its six newest versions: every test it ran.
#[tauri::command]
#[specta::specta]
pub async fn results_matrix(bot: String) -> Result<ResultMatrix, String> {
    tauri::async_runtime::spawn_blocking(move || results::matrix(&results::all(&[]), &bot, 6)).await.map_err(|e| e.to_string())
}
