//! Fishbowl in the app: scans rooms, lets the chooser pick one, follows it over the websocket (or by polling
//! without a login) and streams the room state to the fishbowl window.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex as StdMutex},
    time::{Duration, Instant},
};

use serde::Serialize;
use stillsuit_core::{
    api::Api,
    fishbowl::{discover_rooms, own_rooms, score_room, Chooser, Decision, RoomState, ScanMemo},
    profile::{Auth, Kind, Profile, Profiles},
    secrets::Keyring,
    session::Session,
    socket::{self, RoomFrame},
};
use tauri::{async_runtime::JoinHandle, AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::{mpsc, Mutex};

const SCAN_EVERY: Duration = Duration::from_secs(30);
const POLL_EVERY: Duration = Duration::from_secs(1);

struct Running {
    profile: String,
    picks: mpsc::Sender<String>,
    tasks: Vec<JoinHandle<()>>,
}

pub struct Fishbowl {
    running: Mutex<Option<Running>>,
    pub chooser: Arc<StdMutex<Chooser>>,
    /// Server URL of the running profile, for the badge scheme.
    pub host: Arc<StdMutex<Option<String>>>,
    terrain: StdMutex<HashMap<String, String>>,
}

impl Default for Fishbowl {
    fn default() -> Self {
        Fishbowl {
            running: Mutex::new(None),
            chooser: Arc::new(StdMutex::new(Chooser::default())),
            host: Arc::new(StdMutex::new(None)),
            terrain: StdMutex::new(HashMap::new()),
        }
    }
}

#[derive(Clone, Serialize)]
pub struct RoomChange {
    pub profile: String,
    pub room: String,
    pub reason: String,
}

#[derive(Clone, Serialize)]
pub struct RoomUpdate {
    pub room: String,
    pub objects: Vec<serde_json::Value>,
    pub users: serde_json::Map<String, serde_json::Value>,
    pub game_time: Option<u64>,
}

#[derive(Serialize)]
pub struct Ranked {
    pub room: String,
    pub score: f64,
    pub reasons: Vec<String>,
}

#[derive(Serialize)]
pub struct FishbowlStatus {
    pub profile: Option<String>,
    pub url: Option<String>,
    pub current: Option<String>,
    pub locked: bool,
    pub ranking: Vec<Ranked>,
}

impl Fishbowl {
    pub async fn stop(&self) {
        if let Some(r) = self.running.lock().await.take() {
            r.tasks.into_iter().for_each(|t| t.abort());
        }
    }

    pub async fn status(&self) -> FishbowlStatus {
        let profile = self.running.lock().await.as_ref().map(|r| r.profile.clone());
        let c = self.chooser.lock().unwrap();
        FishbowlStatus {
            profile,
            url: self.host.lock().unwrap().clone(),
            current: c.current().map(String::from),
            locked: c.locked,
            ranking: c
                .ranking(Instant::now())
                .into_iter()
                .take(15)
                .map(|(room, score, reasons)| Ranked { room, score: (score * 10.0).round() / 10.0, reasons })
                .collect(),
        }
    }

    pub async fn pick(&self, room: &str) -> Result<(), String> {
        let r = self.running.lock().await;
        let r = r.as_ref().ok_or("fishbowl is not running")?;
        r.picks.send(room.to_string()).await.map_err(|e| e.to_string())
    }

    /// Boost a room after an event of the given profile (attack, nuke, a bot's focus event, …).
    pub async fn boost(&self, profile: &str, room: &str, amount: f64, why: &str) {
        if self.running.lock().await.as_ref().map(|r| r.profile.as_str()) == Some(profile) {
            self.chooser.lock().unwrap().boost(room, amount, why, Instant::now());
        }
    }

    pub async fn terrain(&self, room: &str) -> Result<String, String> {
        if let Some(t) = self.terrain.lock().unwrap().get(room) {
            return Ok(t.clone());
        }
        let profiles = Profiles::load().map_err(|e| e.to_string())?;
        let profile = {
            let r = self.running.lock().await;
            let name = r.as_ref().map(|r| r.profile.clone());
            profiles.resolve(name.as_deref()).map_err(|e| e.to_string())?.1.clone()
        };
        let t = Api::new(&profile.url).room_terrain(room, profile.shard.as_deref()).await.map_err(|e| e.to_string())?;
        self.terrain.lock().unwrap().insert(room.to_string(), t.clone());
        Ok(t)
    }

    pub async fn start(&self, app: &AppHandle, name: Option<&str>) -> Result<String, String> {
        self.stop().await;
        let profiles = Profiles::load().map_err(|e| e.to_string())?;
        let (name, profile) = profiles.resolve(name).map_err(|e| e.to_string())?;
        let profile = profile.clone();
        *self.chooser.lock().unwrap() = Chooser::default();
        self.terrain.lock().unwrap().clear();
        *self.host.lock().unwrap() = Some(profile.url.clone());

        // A login gives the websocket (needed on the MMO) and the own rooms; without one, a private server
        // still works by polling.
        let session = if profile.auth != Auth::None {
            Some(Arc::new(Session::open(&name, &profile, &Keyring).await.map_err(|e| e.to_string())?))
        } else if profile.kind == Kind::Mmo {
            return Err(format!("profile {name}: the MMO needs a login for the fishbowl"));
        } else {
            None
        };
        let me = match &session {
            Some(s) => Some(s.me().await.map_err(|e| e.to_string())?.id),
            None => None,
        };

        let (picks_tx, picks_rx) = mpsc::channel(8);
        let scan = tauri::async_runtime::spawn(scan_loop(app.clone(), profile.clone(), session.clone(), me.clone(), self.chooser.clone()));
        let feed = tauri::async_runtime::spawn(feed_loop(app.clone(), name.clone(), profile, session, self.chooser.clone(), picks_rx));
        *self.running.lock().await = Some(Running { profile: name.clone(), picks: picks_tx, tasks: vec![scan, feed] });
        Ok(name)
    }
}

/// Scores candidate rooms every 30 s: on private servers every room, on the MMO the own and reserved ones.
async fn scan_loop(app: AppHandle, profile: Profile, session: Option<Arc<Session>>, me: Option<String>, chooser: Arc<StdMutex<Chooser>>) {
    let api = Api::new(&profile.url);
    let mut memo: HashMap<String, ScanMemo> = HashMap::new();
    let mut all_rooms: Option<Vec<String>> = None;
    loop {
        let rooms = if profile.kind == Kind::Mmo {
            match (&session, &me) {
                (Some(s), Some(id)) => own_rooms(s, id).await.unwrap_or_default(),
                _ => vec![],
            }
        } else {
            if all_rooms.is_none() {
                let size = api.get_world_size().await.unwrap_or(12);
                all_rooms = Some(discover_rooms(&api, size).await);
            }
            all_rooms.clone().unwrap_or_default()
        };
        let mut scored = Vec::new();
        for chunk in rooms.chunks(16) {
            let results = futures_util::future::join_all(chunk.iter().map(|room| {
                let api = &api;
                let session = session.clone();
                let shard = profile.shard.clone();
                async move {
                    let v = match &session {
                        Some(s) => {
                            let mut path = format!("/api/game/room-objects?room={room}");
                            if let Some(sh) = &shard {
                                path += &format!("&shard={sh}");
                            }
                            s.get(&path).await
                        }
                        None => api.room_objects(room).await,
                    };
                    (room.clone(), v)
                }
            }))
            .await;
            for (room, v) in results {
                let Ok(v) = v else { continue };
                let objects = v["objects"].as_array().cloned().unwrap_or_default();
                let (s, m) = score_room(&room, &objects, me.as_deref(), memo.get(&room));
                memo.insert(room, m);
                if s.score > 0.0 {
                    scored.push(s);
                }
            }
        }
        chooser.lock().unwrap().set_scores(scored);
        let _ = app.emit("fishbowl-ranking", ());
        tokio::time::sleep(SCAN_EVERY).await;
    }
}

enum Feed {
    Socket(socket::RoomStream),
    Poll,
}

async fn feed_loop(
    app: AppHandle,
    name: String,
    profile: Profile,
    session: Option<Arc<Session>>,
    chooser: Arc<StdMutex<Chooser>>,
    mut picks: mpsc::Receiver<String>,
) {
    let api = Api::new(&profile.url);
    let mut feed = match &session {
        Some(s) => match socket::connect_rooms(&profile.url, &s.token, profile.shard.as_deref()).await {
            Ok(stream) => Feed::Socket(stream),
            Err(e) => {
                let _ = app.emit("fishbowl-error", format!("websocket: {e}; polling instead"));
                Feed::Poll
            }
        },
        None => Feed::Poll,
    };
    let mut state: Option<RoomState> = None;
    let mut decide = tokio::time::interval(Duration::from_secs(1));
    let mut poll = tokio::time::interval(POLL_EVERY);

    enum Step {
        Decide(Option<Decision>),
        Frame(Option<RoomFrame>),
        Poll,
    }

    loop {
        let polling = matches!(feed, Feed::Poll);
        let step = tokio::select! {
            _ = decide.tick() => Step::Decide(chooser.lock().unwrap().next(Instant::now())),
            p = picks.recv() => match p {
                Some(room) => Step::Decide(Some(chooser.lock().unwrap().pick(&room, Instant::now()))),
                None => return,
            },
            frame = async {
                match &mut feed {
                    Feed::Socket(s) => s.frames.recv().await,
                    Feed::Poll => std::future::pending().await,
                }
            } => Step::Frame(frame),
            _ = poll.tick(), if polling => Step::Poll,
        };
        let decision = match step {
            Step::Decide(d) => d,
            Step::Frame(Some(RoomFrame::Data { room, data })) => {
                if let Some(st) = state.as_mut().filter(|s| s.room == room) {
                    st.apply(&data);
                    emit_state(&app, st);
                }
                None
            }
            Step::Frame(other) => {
                let reason = match other {
                    Some(RoomFrame::Disconnected { reason }) => reason,
                    _ => "closed".into(),
                };
                let _ = app.emit("fishbowl-error", format!("websocket closed ({reason}); polling"));
                feed = Feed::Poll;
                None
            }
            Step::Poll => {
                if let Some(st) = state.as_mut() {
                    let path = format!("/api/game/room-objects?room={}", st.room);
                    let v = match &session {
                        Some(s) => s.get(&path).await,
                        None => api.room_objects(&st.room).await,
                    };
                    if let Ok(v) = v {
                        st.objects = v["objects"]
                            .as_array()
                            .map(|a| a.iter().filter_map(|o| Some((o["_id"].as_str()?.to_string(), o.clone()))).collect())
                            .unwrap_or_default();
                        st.apply(&serde_json::json!({ "users": v["users"] }));
                        emit_state(&app, st);
                    }
                }
                None
            }
        };
        if let Some(d) = decision {
            state = Some(RoomState::new(&d.room));
            if let Feed::Socket(s) = &mut feed {
                if s.watch(&d.room).await.is_err() {
                    feed = Feed::Poll;
                }
            }
            let _ = app.emit("fishbowl-room", RoomChange { profile: name.clone(), room: d.room, reason: d.reason });
            if matches!(feed, Feed::Poll) {
                poll.reset_immediately();
            }
        }
    }
}

fn emit_state(app: &AppHandle, st: &RoomState) {
    let _ = app.emit_to(
        "fishbowl",
        "fishbowl-state",
        RoomUpdate { room: st.room.clone(), objects: st.objects_list(), users: st.users.clone(), game_time: st.game_time },
    );
}

/// Shows the fishbowl window, creating it the first time.
pub fn open_window(app: &AppHandle) -> tauri::Result<()> {
    if let Some(w) = app.get_webview_window("fishbowl") {
        w.show()?;
        w.set_focus()?;
        return Ok(());
    }
    WebviewWindowBuilder::new(app, "fishbowl", WebviewUrl::App("fishbowl.html".into()))
        .title("STILLSUIT fishbowl")
        .inner_size(900.0, 900.0)
        .min_inner_size(300.0, 300.0)
        .build()?;
    Ok(())
}
