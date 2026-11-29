//! STILLSUIT prototype (step 0): `@screeps/renderer` in a Tauri window.
//!
//! The UI never talks to the Screeps server directly (the server sends no CORS headers).
//! Rust fetches room data, and a small `srv://` scheme serves player badges with CORS headers
//! so PixiJS can use them as WebGL textures. Only fixed, read-only endpoints are reachable.

use std::{collections::HashMap, path::PathBuf, sync::Mutex};

use base64::Engine;
use serde::Serialize;
use serde_json::Value;
use tauri::{http, AppHandle, State};

struct Server {
    host: String,
    client: reqwest::Client,
    terrain: Mutex<HashMap<String, String>>,
}

impl Server {
    async fn get_json(&self, path: &str) -> Result<Value, String> {
        let url = format!("{}{}", self.host, path);
        let res = self.client.get(&url).send().await.map_err(|e| format!("{url}: {e}"))?;
        let status = res.status();
        let body: Value = res.json().await.map_err(|e| format!("{url}: {e}"))?;
        if !status.is_success() || body.get("error").is_some() {
            return Err(format!("{url}: {status} {body}"));
        }
        Ok(body)
    }
}

fn valid_room(room: &str) -> bool {
    let b = room.as_bytes();
    let mut i = 0;
    let mut part = |letters: &[u8]| -> bool {
        if i >= b.len() || !letters.contains(&b[i]) {
            return false;
        }
        i += 1;
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        i > start && i - start <= 3
    };
    part(b"WE") && part(b"NS") && i == b.len()
}

#[derive(Serialize)]
struct ServerInfo {
    host: String,
    width: u64,
    height: u64,
    bench: bool,
}

#[tauri::command]
async fn server_info(srv: State<'_, Server>) -> Result<ServerInfo, String> {
    let size = srv.get_json("/api/game/world-size").await?;
    Ok(ServerInfo {
        host: srv.host.clone(),
        width: size["width"].as_u64().unwrap_or(0),
        height: size["height"].as_u64().unwrap_or(0),
        bench: std::env::var_os("STILLSUIT_BENCH").is_some(),
    })
}

/// Encoded terrain: 2500 digits, index y*50+x, bit 1 = wall, bit 2 = swamp. Cached, it never changes.
#[tauri::command]
async fn room_terrain(srv: State<'_, Server>, room: String) -> Result<String, String> {
    if !valid_room(&room) {
        return Err(format!("invalid room name {room:?}"));
    }
    if let Some(t) = srv.terrain.lock().unwrap().get(&room) {
        return Ok(t.clone());
    }
    let body = srv.get_json(&format!("/api/game/room-terrain?room={room}&encoded=1")).await?;
    let terrain = body["terrain"][0]["terrain"]
        .as_str()
        .ok_or_else(|| format!("no terrain for {room}"))?
        .to_string();
    srv.terrain.lock().unwrap().insert(room, terrain.clone());
    Ok(terrain)
}

/// `{ objects: [...], users: {...} }` as the server returns it.
#[tauri::command]
async fn room_objects(srv: State<'_, Server>, room: String) -> Result<Value, String> {
    if !valid_room(&room) {
        return Err(format!("invalid room name {room:?}"));
    }
    srv.get_json(&format!("/api/game/room-objects?room={room}")).await
}

/// Measurement lines go to stdout so a headless run can be read from the terminal.
#[tauri::command]
fn report(line: String) {
    println!("[stillsuit] {line}");
}

/// Saves a PNG data URL to `$STILLSUIT_OUT` (default `out/`), for checking a run without watching it.
#[tauri::command]
fn save_snapshot(name: String, data_url: String) -> Result<String, String> {
    let safe: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' })
        .collect();
    let b64 = data_url
        .strip_prefix("data:image/png;base64,")
        .ok_or("expected a PNG data URL")?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| e.to_string())?;
    let dir = PathBuf::from(std::env::var("STILLSUIT_OUT").unwrap_or_else(|_| "out".into()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{safe}.png"));
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0);
}

fn main() {
    let host = std::env::var("STILLSUIT_HOST").unwrap_or_else(|_| "http://127.0.0.1:21025".into());
    let client = reqwest::Client::builder()
        .user_agent("stillsuit-prototype")
        .build()
        .expect("http client");

    let badge_client = client.clone();
    let badge_host = host.clone();

    tauri::Builder::default()
        .manage(Server { host, client, terrain: Mutex::new(HashMap::new()) })
        // srv://localhost/badge/<username>.svg -><host>/api/user/badge-svg?username=<username>
        .register_asynchronous_uri_scheme_protocol("srv", move |_ctx, request, responder| {
            let client = badge_client.clone();
            let host = badge_host.clone();
            let path = request.uri().path().to_string();
            tauri::async_runtime::spawn(async move {
                let reply = |status: u16, ctype: &str, body: Vec<u8>| {
                    http::Response::builder()
                        .status(status)
                        .header("Content-Type", ctype)
                        .header("Access-Control-Allow-Origin", "*")
                        .body(body)
                        .unwrap()
                };
                let Some(user) = path.strip_prefix("/badge/").and_then(|p| p.strip_suffix(".svg")) else {
                    return responder.respond(reply(404, "text/plain", b"not found".to_vec()));
                };
                let url = format!("{host}/api/user/badge-svg?username={user}");
                match client.get(url).send().await {
                    Ok(r) if r.status().is_success() => {
                        let body = r.bytes().await.map(|b| b.to_vec()).unwrap_or_default();
                        responder.respond(reply(200, "image/svg+xml", body));
                    }
                    Ok(r) => responder.respond(reply(r.status().as_u16(), "text/plain", vec![])),
                    Err(e) => responder.respond(reply(502, "text/plain", e.to_string().into_bytes())),
                }
            });
        })
        .invoke_handler(tauri::generate_handler![
            server_info,
            room_terrain,
            room_objects,
            report,
            save_snapshot,
            quit
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::valid_room;

    #[test]
    fn room_names() {
        for ok in ["W7N7", "E0S0", "W123N45"] {
            assert!(valid_room(ok), "{ok}");
        }
        for bad in ["", "W7", "N7W7", "W7N7&x=1", "W1234N1", "w7n7", "W N7"] {
            assert!(!valid_room(bad), "{bad}");
        }
    }
}
