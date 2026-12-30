//! Fishbowl in the app: scans rooms, lets the chooser pick one, follows it over the websocket (or by polling
//! without a login) and streams the room state to the fishbowl window.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{Arc, Mutex as StdMutex},
    time::{Duration, Instant},
};

use serde::Serialize;
use serde_json::{json, Value};
use stillsuit_core::{
    api::Api,
    events::Event,
    fishbowl::{declared_rooms, discover_rooms, own_rooms, score_room, BoostMatcher, Chooser, Decision, FishbowlConfig, Preset, RoomState, ScanMemo, Scored},
    profile::{valid_room_name, Auth, Kind, Profile, Profiles},
    rooms::{self, Dir},
    secrets::Keyring,
    session::Session,
    socket::{self, RoomFrame},
};
use tauri::{async_runtime::JoinHandle, AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::{mpsc, Mutex};

const SCAN_EVERY: Duration = Duration::from_secs(30);
const POLL_EVERY: Duration = Duration::from_secs(1);
const POLL_EVERY_MMO: Duration = Duration::from_secs(3);
/// A private server that gave no answer this many times in a row: the room view signs in anew (see `feed_loop`).
const LOST_AFTER: u32 = 5;
/// The map asks the server for room owners at most this often per area.
const MAP_STATS_EVERY: Duration = Duration::from_secs(60);

struct Running {
    profile: String,
    /// The shard shown (MMO).
    shard: Option<String>,
    kind: Kind,
    picks: mpsc::Sender<String>,
    session: Option<Arc<Session>>,
    tasks: Vec<JoinHandle<()>>,
}

/// What the map shows for a room.
#[derive(Clone, Default, Serialize, specta::Type)]
pub struct RoomOwner {
    pub owner: Option<String>,
    pub level: Option<u64>,
    pub own: bool,
}

pub struct Fishbowl {
    running: Mutex<Option<Running>>,
    /// Held while starting, so that of two starts at once the later one replaces the earlier one.
    starting: Mutex<()>,
    pub chooser: Arc<StdMutex<Chooser>>,
    /// Server URL of the running profile, for the badge scheme.
    pub host: Arc<StdMutex<Option<String>>>,
    /// The logged-in player's id, so the room view draws own ramparts and structures in the owner colours.
    player: StdMutex<Option<String>>,
    /// Last `map-stats` answer (centre and radius, when, answer): the MMO allows few of these per hour.
    map_stats: StdMutex<Option<(String, i32, std::time::Instant, Value)>>,
    terrain: StdMutex<HashMap<String, String>>,
    config: Arc<StdMutex<FishbowlConfig>>,
    matcher: StdMutex<BoostMatcher>,
    /// Rooms the bot declared with the `rooms` event.
    declared: Arc<StdMutex<BTreeSet<String>>>,
    /// Where the bot says it keeps objects' memory (`memory` event): kind → path templates.
    declared_memory: StdMutex<BTreeMap<String, String>>,
    own: Arc<StdMutex<Vec<String>>>,
    owners: Arc<StdMutex<HashMap<String, RoomOwner>>>,
}

impl Default for Fishbowl {
    fn default() -> Self {
        let cfg = FishbowlConfig::default();
        Fishbowl {
            running: Mutex::new(None),
            starting: Mutex::new(()),
            chooser: Arc::new(StdMutex::new(Chooser::default())),
            host: Arc::new(StdMutex::new(None)),
            player: StdMutex::new(None),
            map_stats: StdMutex::new(None),
            terrain: StdMutex::new(HashMap::new()),
            matcher: StdMutex::new(BoostMatcher::new(&cfg)),
            config: Arc::new(StdMutex::new(cfg)),
            declared: Arc::new(StdMutex::new(BTreeSet::new())),
            declared_memory: StdMutex::new(BTreeMap::new()),
            own: Arc::new(StdMutex::new(vec![])),
            owners: Arc::new(StdMutex::new(HashMap::new())),
        }
    }
}

#[derive(Clone, Serialize, specta::Type)]
pub struct RoomChange {
    pub profile: String,
    pub room: String,
    pub reason: String,
}

#[derive(Clone, Serialize, specta::Type)]
pub struct RoomUpdate {
    pub room: String,
    pub objects: Vec<serde_json::Value>,
    pub users: serde_json::Map<String, serde_json::Value>,
    pub game_time: Option<u64>,
    /// While a test plays on this server: the game tick it counts from.
    pub run_start: Option<u64>,
    /// RoomVisuals of the last tick, one JSON object per line.
    pub visual: String,
}

#[derive(Serialize, specta::Type)]
pub struct Ranked {
    pub room: String,
    pub score: f64,
    pub reasons: Vec<String>,
}

#[derive(Serialize, specta::Type)]
pub struct FishbowlStatus {
    pub profile: Option<String>,
    /// The shard shown (MMO).
    pub shard: Option<String>,
    pub kind: Option<Kind>,
    pub url: Option<String>,
    pub current: Option<String>,
    pub locked: bool,
    pub autopilot: bool,
    pub preset: Preset,
    pub own_rooms: Vec<String>,
    pub bookmarks: Vec<String>,
    pub declared: Vec<String>,
    pub ranking: Vec<Ranked>,
    /// Id of the logged-in player (none without a login).
    pub player: Option<String>,
}

#[derive(Serialize, specta::Type)]
pub struct MapCell {
    pub room: String,
    /// `None` when unknown (no login and not scanned).
    pub exists: Option<bool>,
    pub owner: Option<String>,
    pub level: Option<u64>,
    pub own: bool,
    pub current: bool,
    pub pinned: bool,
    pub excluded: bool,
    pub bookmarked: bool,
    pub score: f64,
}

impl Fishbowl {
    pub async fn stop(&self) {
        if let Some(r) = self.running.lock().await.take() {
            r.tasks.into_iter().for_each(|t| t.abort());
        }
    }

    pub async fn status(&self) -> FishbowlStatus {
        let (profile, shard, kind) = {
            let r = self.running.lock().await;
            (r.as_ref().map(|r| r.profile.clone()), r.as_ref().and_then(|r| r.shard.clone()), r.as_ref().map(|r| r.kind))
        };
        let cfg = self.config.lock().unwrap().clone();
        let c = self.chooser.lock().unwrap();
        FishbowlStatus {
            profile,
            shard,
            kind,
            url: self.host.lock().unwrap().clone(),
            player: self.player.lock().unwrap().clone(),
            current: c.current().map(String::from),
            locked: c.locked,
            autopilot: c.autopilot,
            preset: cfg.preset,
            own_rooms: self.own.lock().unwrap().clone(),
            bookmarks: cfg.bookmarks.clone(),
            declared: self.declared.lock().unwrap().iter().cloned().collect(),
            ranking: c
                .ranking(Instant::now())
                .into_iter()
                .take(15)
                .map(|(room, score, reasons)| Ranked { room, score: (score * 10.0).round() / 10.0, reasons })
                .collect(),
        }
    }

    /// A manual move: shows `room` now and pauses the autopilot until the user hands back control.
    pub async fn pick(&self, app: &AppHandle, room: &str) -> Result<(), String> {
        if !valid_room_name(room) {
            return Err(format!("invalid room name {room:?}"));
        }
        let r = self.running.lock().await;
        let r = r.as_ref().ok_or("the room view is not running")?;
        self.chooser.lock().unwrap().autopilot = false;
        r.picks.send(room.to_string()).await.map_err(|e| e.to_string())?;
        let _ = app.emit("fishbowl-status", ());
        Ok(())
    }

    /// Steps to the neighbour room.
    pub async fn step(&self, app: &AppHandle, dir: Dir) -> Result<String, String> {
        let cur = self.chooser.lock().unwrap().current().map(String::from).ok_or("no room shown yet")?;
        let next = rooms::neighbour(&cur, dir).ok_or("no neighbour")?;
        self.pick(app, &next).await?;
        Ok(next)
    }

    pub fn set_autopilot(&self, app: &AppHandle, on: bool) {
        self.chooser.lock().unwrap().autopilot = on;
        let _ = app.emit("fishbowl-status", ());
    }

    /// An event of `profile` (from the monitor): boosts by kind and console rules, and declared rooms.
    pub async fn on_event(&self, profile: &str, ev: &Event) {
        if self.running.lock().await.as_ref().map(|r| r.profile.as_str()) != Some(profile) {
            return;
        }
        let boosts = self.matcher.lock().unwrap().matches(ev);
        let now = Instant::now();
        let mut c = self.chooser.lock().unwrap();
        for (room, amount, why) in boosts {
            if !c.is_excluded(&room) {
                c.boost(&room, amount, &why, now);
            }
        }
        let declared = declared_rooms(ev);
        if !declared.is_empty() {
            *self.declared.lock().unwrap() = declared.into_iter().collect();
        }
        let paths = stillsuit_core::memory::declared_paths(ev);
        if !paths.is_empty() {
            self.declared_memory.lock().unwrap().extend(paths);
        }
    }

    /// The memory paths the bot of `profile` declared, if the room view runs for it.
    pub async fn declared_memory(&self, profile: &str) -> BTreeMap<String, String> {
        if self.running.lock().await.as_ref().map(|r| r.profile.as_str()) != Some(profile) {
            return BTreeMap::new();
        }
        self.declared_memory.lock().unwrap().clone()
    }

    pub fn config_of(&self, profile: &str) -> Result<FishbowlConfig, String> {
        FishbowlConfig::load(profile).map_err(|e| e.to_string())
    }

    /// Saves the settings of `profile`; if the room view shows that profile, they apply at once.
    pub async fn save_config(&self, app: &AppHandle, profile: &str, cfg: FishbowlConfig) -> Result<(), String> {
        cfg.save(profile).map_err(|e| e.to_string())?;
        if self.running.lock().await.as_ref().map(|r| r.profile.as_str()) == Some(profile) {
            self.chooser.lock().unwrap().apply(&cfg);
            *self.matcher.lock().unwrap() = BoostMatcher::new(&cfg);
            *self.config.lock().unwrap() = cfg;
            let _ = app.emit("fishbowl-status", ());
        }
        Ok(())
    }

    /// Rooms around the current one with owner and level: from `map-stats` with a login, else from the scans.
    pub async fn map(&self, radius: i32) -> Result<Vec<MapCell>, String> {
        let center = self.chooser.lock().unwrap().current().map(String::from).ok_or("no room shown yet")?;
        let names = rooms::around(&center, radius.clamp(1, 7));
        let session = self.running.lock().await.as_ref().and_then(|r| r.session.clone());
        let mut info: HashMap<String, (Option<bool>, RoomOwner)> = HashMap::new();
        if let Some(s) = &session {
            let me = self.player.lock().unwrap().clone().unwrap_or_default();
            let cached = self
                .map_stats
                .lock()
                .unwrap()
                .as_ref()
                .filter(|(c, r, at, _)| *c == center && *r == radius && at.elapsed() < MAP_STATS_EVERY)
                .map(|(_, _, _, v)| v.clone());
            let answer = match cached {
                Some(v) => Some(v),
                None => {
                    let mut body = json!({ "rooms": names, "statName": "owner0" });
                    if let Some(sh) = &s.shard {
                        body["shard"] = json!(sh);
                    }
                    let v = s.post("/api/game/map-stats", &body).await.ok();
                    if let Some(v) = &v {
                        *self.map_stats.lock().unwrap() = Some((center.clone(), radius, std::time::Instant::now(), v.clone()));
                    }
                    v
                }
            };
            if let Some(v) = answer {
                for r in &names {
                    let st = &v["stats"][r];
                    let exists = st.is_object().then(|| st["status"].as_str() != Some("out of borders"));
                    let uid = st["own"]["user"].as_str();
                    let owner = uid.and_then(|u| v["users"][u]["username"].as_str()).map(String::from);
                    info.insert(r.clone(), (exists, RoomOwner { owner, level: st["own"]["level"].as_u64(), own: uid == Some(me.as_str()) }));
                }
            }
        }
        let owners = self.owners.lock().unwrap().clone();
        let cfg = self.config.lock().unwrap().clone();
        let c = self.chooser.lock().unwrap();
        let now = Instant::now();
        Ok(names
            .into_iter()
            .map(|r| {
                let (exists, o) = info.remove(&r).unwrap_or_else(|| match owners.get(&r) {
                    Some(o) => (Some(true), o.clone()),
                    None => (None, RoomOwner::default()),
                });
                MapCell {
                    exists,
                    owner: o.owner,
                    level: o.level,
                    own: o.own,
                    current: r == center,
                    pinned: cfg.pinned.contains(&r),
                    excluded: cfg.excluded.contains(&r),
                    bookmarked: cfg.bookmarks.contains(&r),
                    score: (c.effective(&r, now) * 10.0).round() / 10.0,
                    room: r,
                }
            })
            .collect())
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

    /// Starts on profile `name` (the default one without), on `shard` (MMO; without it the profile's start shard).
    pub async fn start(&self, app: &AppHandle, name: Option<&str>, shard: Option<&str>) -> Result<String, String> {
        let _starting = self.starting.lock().await;
        self.stop().await;
        let profiles = Profiles::load().map_err(|e| e.to_string())?;
        let (name, profile) = profiles.resolve(name).map_err(|e| e.to_string())?;
        let mut profile = profile.clone();
        if let Some(sh) = shard.filter(|s| !s.is_empty()) {
            profile.shard = Some(sh.to_string());
        }
        let cfg = FishbowlConfig::load(&name).map_err(|e| e.to_string())?;
        {
            let mut c = self.chooser.lock().unwrap();
            *c = Chooser::default();
            c.apply(&cfg);
        }
        *self.matcher.lock().unwrap() = BoostMatcher::new(&cfg);
        *self.config.lock().unwrap() = cfg;
        self.declared.lock().unwrap().clear();
        self.declared_memory.lock().unwrap().clear();
        self.own.lock().unwrap().clear();
        self.owners.lock().unwrap().clear();
        self.terrain.lock().unwrap().clear();
        *self.host.lock().unwrap() = Some(profile.url.clone());

        // A login gives the websocket (needed on the MMO) and the own rooms; without one, a private server
        // still works by polling.
        let session = if profile.auth != Auth::None {
            Some(Arc::new(Session::open(&name, &profile, &Keyring).await.map_err(|e| e.to_string())?))
        } else if profile.kind == Kind::Mmo {
            return Err(format!("profile {name}: the MMO needs a login for the room view"));
        } else {
            None
        };
        let me = match &session {
            Some(s) => Some(s.me().await.map_err(|e| e.to_string())?.id),
            None => None,
        };
        *self.player.lock().unwrap() = me.clone();
        // An MMO profile without a start shard: the session found one (the shard with the most rooms).
        if profile.shard.is_none() {
            profile.shard = session.as_ref().and_then(|s| s.shard.clone());
        }

        let (picks_tx, picks_rx) = mpsc::channel(8);
        let scan = tauri::async_runtime::spawn(scan_loop(ScanCtx {
            app: app.clone(),
            profile: profile.clone(),
            session: session.clone(),
            me,
            chooser: self.chooser.clone(),
            config: self.config.clone(),
            declared: self.declared.clone(),
            own: self.own.clone(),
            owners: self.owners.clone(),
        }));
        let feed = tauri::async_runtime::spawn(feed_loop(app.clone(), name.clone(), profile.clone(), session.clone(), self.chooser.clone(), picks_rx));
        *self.running.lock().await = Some(Running { profile: name.clone(), shard: profile.shard.clone(), kind: profile.kind, picks: picks_tx, session, tasks: vec![scan, feed] });
        Ok(name)
    }
}

struct ScanCtx {
    app: AppHandle,
    profile: Profile,
    session: Option<Arc<Session>>,
    me: Option<String>,
    chooser: Arc<StdMutex<Chooser>>,
    config: Arc<StdMutex<FishbowlConfig>>,
    declared: Arc<StdMutex<BTreeSet<String>>>,
    own: Arc<StdMutex<Vec<String>>>,
    owners: Arc<StdMutex<HashMap<String, RoomOwner>>>,
}

/// Scores candidate rooms every 30 s. Private servers: every room. The MMO: own and reserved rooms, rooms the
/// bot declared, pinned rooms (room data there costs a request each).
async fn scan_loop(cx: ScanCtx) {
    let api = Api::new(&cx.profile.url);
    let mut memo: HashMap<String, ScanMemo> = HashMap::new();
    let mut all_rooms: Option<Vec<String>> = None;
    loop {
        let own = match (&cx.session, &cx.me) {
            (Some(s), Some(id)) => own_rooms(s, id).await.unwrap_or_default(),
            _ => vec![],
        };
        *cx.own.lock().unwrap() = own.clone();
        let cfg = cx.config.lock().unwrap().clone();
        let weights = cfg.weights();
        let rooms: Vec<String> = if cx.profile.kind == Kind::Mmo {
            let mut r: BTreeSet<String> = own.iter().cloned().collect();
            r.extend(cx.declared.lock().unwrap().iter().cloned());
            r.extend(cfg.pinned.iter().cloned());
            r.into_iter().collect()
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
                let session = cx.session.clone();
                let shard = cx.profile.shard.clone();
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
                let Ok(v) = v else {
                    // No room data (e.g. the MMO has no room-objects for us): own rooms still count.
                    if own.contains(&room) && weights.own > 0.0 {
                        scored.push(Scored { room, score: 10.0 * weights.own, reasons: vec!["own room".into()] });
                    }
                    continue;
                };
                let objects = v["objects"].as_array().cloned().unwrap_or_default();
                if let Some(ctl) = objects.iter().find(|o| o["type"] == "controller") {
                    let uid = ctl["user"].as_str();
                    let owner = uid.and_then(|u| v["users"][u]["username"].as_str()).map(String::from);
                    cx.owners.lock().unwrap().insert(
                        room.clone(),
                        RoomOwner { owner, level: ctl["level"].as_u64().filter(|_| uid.is_some()), own: uid.is_some() && uid == cx.me.as_deref() },
                    );
                } else {
                    cx.owners.lock().unwrap().entry(room.clone()).or_default();
                }
                let (s, m) = score_room(&room, &objects, cx.me.as_deref(), memo.get(&room), &weights);
                memo.insert(room, m);
                if s.score > 0.0 {
                    scored.push(s);
                }
            }
        }
        cx.chooser.lock().unwrap().set_scores(scored);
        let _ = cx.app.emit("fishbowl-ranking", ());
        tokio::time::sleep(SCAN_EVERY).await;
    }
}

/// Parses a direction from the UI.
pub fn dir(s: &str) -> Option<Dir> {
    Dir::parse(s)
}

enum Feed {
    Socket(socket::RoomStream),
    Poll,
}

/// The rooms' websocket, with a token that is still good (a private server's ends after a minute).
async fn room_socket(profile: &Profile, s: &Session) -> stillsuit_core::Result<socket::RoomStream> {
    socket::connect_rooms(&profile.url, &s.token().await?, profile.shard.as_deref()).await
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
        Some(s) => match room_socket(&profile, s).await {
            Ok(stream) => Feed::Socket(stream),
            Err(e) => {
                let every = if profile.kind == Kind::Mmo { POLL_EVERY_MMO } else { POLL_EVERY }.as_secs();
                let _ = app.emit("fishbowl-error", format!("No live connection ({e}); asking the server every {every} s instead"));
                Feed::Poll
            }
        },
        None => Feed::Poll,
    };
    let mut state: Option<RoomState> = None;
    let mut failed = 0;
    let mut decide = tokio::time::interval(Duration::from_secs(1));
    // Polling the official servers (their websocket did not answer): every few seconds, a tick there takes as long.
    let mut poll = tokio::time::interval(if profile.kind == Kind::Mmo { POLL_EVERY_MMO } else { POLL_EVERY });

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
                    emit_state(&app, &name, st);
                }
                None
            }
            Step::Frame(other) => {
                let reason = match other {
                    Some(RoomFrame::Disconnected { reason }) => reason,
                    _ => "closed".into(),
                };
                // Reconnect (the MMO closes idle sockets and has no polling fallback); poll only on private servers.
                feed = Feed::Poll;
                if let Some(s) = &session {
                    for attempt in 0..5u64 {
                        tokio::time::sleep(Duration::from_secs(2 + attempt * 3)).await;
                        if let Ok(mut stream) = room_socket(&profile, s).await {
                            if let Some(st) = &state {
                                let _ = stream.watch(&st.room).await;
                            }
                            feed = Feed::Socket(stream);
                            break;
                        }
                    }
                }
                if matches!(feed, Feed::Poll) {
                    let _ = app.emit("fishbowl-error", format!("websocket closed ({reason}); {}", if profile.kind == Kind::Mmo { "could not reconnect" } else { "polling" }));
                }
                None
            }
            Step::Poll => {
                if let Some(st) = state.as_mut() {
                    let path = format!("/api/game/room-objects?room={}", st.room);
                    let v = match &session {
                        Some(s) => s.get(&path).await,
                        None => api.room_objects(&st.room).await,
                    };
                    if v.is_ok() {
                        failed = 0;
                    } else if session.is_some() && profile.kind != Kind::Mmo {
                        // Stopped, or started again since: its logins last a minute, so this one is no good any more.
                        // The window starts the room view anew, and keeps trying while the server is down.
                        failed += 1;
                        if failed >= LOST_AFTER {
                            app.state::<Fishbowl>().stop().await;
                            let _ = app.emit("fishbowl-lost", &name);
                            return;
                        }
                    }
                    if let Ok(v) = v {
                        st.objects = v["objects"]
                            .as_array()
                            .map(|a| a.iter().filter_map(|o| Some((o["_id"].as_str()?.to_string(), o.clone()))).collect())
                            .unwrap_or_default();
                        st.apply(&serde_json::json!({ "users": v["users"] }));
                        emit_state(&app, &name, st);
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

fn emit_state(app: &AppHandle, profile: &str, st: &RoomState) {
    let _ = app.emit_to(
        "fishbowl",
        "fishbowl-state",
        RoomUpdate {
            room: st.room.clone(),
            objects: st.objects_list(),
            users: st.users.clone(),
            game_time: st.game_time,
            run_start: stillsuit_core::scenario::run_start(profile),
            visual: st.visual.clone(),
        },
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
