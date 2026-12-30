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
    events::{Event, Source},
    fishbowl::{declared_rooms, discover_rooms, own_rooms, score_room, BoostMatcher, Chooser, Decision, FishbowlConfig, Preset, RoomState, ScanMemo, Scored},
    profile::{valid_room_name, Auth, Kind, Profile, Profiles},
    rooms::{self, Dir},
    secrets::Keyring,
    session::Session,
    socket::{self, RoomFrame},
};
use tauri::{async_runtime::JoinHandle, AppHandle, Emitter, Manager, Runtime, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::{mpsc, Mutex};

use crate::sessions::{since, LoginOf, Since};

const SCAN_EVERY: Duration = Duration::from_secs(30);
const POLL_EVERY: Duration = Duration::from_secs(1);
const POLL_EVERY_MMO: Duration = Duration::from_secs(3);
/// A private server without any answer for this long: the room view signs in anew (see `feed_loop`).
const LOST_AFTER: Duration = Duration::from_secs(45);
/// Servers close connections now and then: only one that stays away this long is worth a message.
const TELL_AFTER: Duration = Duration::from_secs(20);
/// The longest wait between two tries to get the live connection back.
const RECONNECT_MAX: Duration = Duration::from_secs(60);
/// The map asks the server for room owners at most this often per area.
const MAP_STATS_EVERY: Duration = Duration::from_secs(60);

struct Running {
    profile: String,
    login: LoginOf,
    /// The shard asked for; none: the profile's own.
    asked: Option<String>,
    url: String,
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

/// Server, shard and room.
type TerrainKey = (String, Option<String>, String);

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
    /// By server, shard and room: rooms have the same names on every shard.
    terrain: StdMutex<HashMap<TerrainKey, String>>,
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

    /// Starts again when the profile on show was changed since, with the room it shows; ends when it is gone.
    pub async fn follow_changes(&self, app: &AppHandle) {
        let (name, asked, what) = {
            let r = self.running.lock().await;
            let Some(r) = r.as_ref() else { return };
            (r.profile.clone(), r.asked.clone(), since(&r.profile, &r.login))
        };
        match what {
            Since::Same => return,
            Since::Gone => self.stop().await,
            Since::Changed => {
                // The room somebody picked stays; the autopilot finds its own.
                let room = {
                    let c = self.chooser.lock().unwrap();
                    c.current().filter(|_| !c.autopilot).map(String::from)
                };
                match self.start(app, Some(&name), asked.as_deref()).await {
                    Ok(_) => {
                        if let Some(room) = room {
                            let _ = self.pick(app, &room).await;
                        }
                    }
                    Err(e) => stillsuit_core::diag::log("warn", &format!("room view of {name}: {e}")),
                }
            }
        }
        let _ = app.emit("fishbowl-status", ());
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
        {
            let r = self.running.lock().await;
            let Some(r) = r.as_ref().filter(|r| r.profile == profile) else { return };
            // The rooms of another shard have the same names, but are not on show here.
            if ev.fields.get("shard").is_some_and(|s| ev.source == Source::Game && r.shard.as_ref() != Some(s)) {
                return;
            }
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
        // The server and shard on show, which need not be the ones the profile starts with.
        let shown = self.running.lock().await.as_ref().map(|r| (r.url.clone(), r.shard.clone()));
        let (url, shard) = match shown {
            Some(s) => s,
            None => {
                let (_, p) = Profiles::load().and_then(|all| all.resolve(None).map(|(n, p)| (n, p.clone()))).map_err(|e| e.to_string())?;
                (p.url, p.shard)
            }
        };
        let key = (url, shard, room.to_string());
        if let Some(t) = self.terrain.lock().unwrap().get(&key) {
            return Ok(t.clone());
        }
        let t = Api::new(&key.0).room_terrain(room, key.1.as_deref()).await.map_err(|e| e.to_string())?;
        self.terrain.lock().unwrap().insert(key, t.clone());
        Ok(t)
    }

    /// Starts on profile `name` (the default one without), on `shard` (MMO; without it the profile's start shard).
    pub async fn start(&self, app: &AppHandle, name: Option<&str>, shard: Option<&str>) -> Result<String, String> {
        let _starting = self.starting.lock().await;
        self.stop().await;
        let profiles = Profiles::load().map_err(|e| e.to_string())?;
        let (name, profile) = profiles.resolve(name).map_err(|e| e.to_string())?;
        let mut profile = profile.clone();
        let login = LoginOf::new(&name, &profile);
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
        *self.running.lock().await = Some(Running { profile: name.clone(), login, asked: shard.map(String::from), url: profile.url.clone(), shard: profile.shard.clone(), kind: profile.kind, picks: picks_tx, session, tasks: vec![scan, feed] });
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
                async move {
                    let v = match &session {
                        Some(s) => s.room_objects(room).await,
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

/// Tries to get the live connection back, for as long as it takes.
async fn reconnect(profile: Profile, session: Arc<Session>) -> socket::RoomStream {
    let mut wait = Duration::from_secs(2);
    loop {
        tokio::time::sleep(wait).await;
        if let Ok(stream) = room_socket(&profile, &session).await {
            return stream;
        }
        wait = (wait * 2).min(RECONNECT_MAX);
    }
}

/// Follows the room on show: over the websocket, and by asking the server while there is none. The websocket is tried
/// again all the while.
async fn feed_loop<R: Runtime>(
    app: AppHandle<R>,
    name: String,
    profile: Profile,
    session: Option<Arc<Session>>,
    chooser: Arc<StdMutex<Chooser>>,
    mut picks: mpsc::Receiver<String>,
) {
    let api = Api::new(&profile.url);
    // Dropped with this loop, so a stopped room view does not go on trying.
    type Reconnect = std::pin::Pin<Box<dyn std::future::Future<Output = socket::RoomStream> + Send>>;
    let retry = || session.clone().map(|s| Box::pin(reconnect(profile.clone(), s)) as Reconnect);
    let every = if profile.kind == Kind::Mmo { POLL_EVERY_MMO } else { POLL_EVERY };
    let tell = |why: &str| {
        let _ = app.emit("fishbowl-error", format!("No live connection ({why}); asking the server every {} s until it is back", every.as_secs()));
    };
    let mut again: Option<Reconnect> = None;
    // Why the connection went, and when, until that was told.
    let mut untold: Option<(String, Instant)> = None;
    let mut told = false;
    let mut feed = match &session {
        Some(s) => match room_socket(&profile, s).await {
            Ok(stream) => Feed::Socket(stream),
            Err(e) => {
                tell(&e.to_string());
                told = true;
                again = retry();
                Feed::Poll
            }
        },
        None => Feed::Poll,
    };
    let mut state: Option<RoomState> = None;
    let mut silent_since: Option<Instant> = None;
    let mut decide = tokio::time::interval(Duration::from_secs(1));
    // Polling the official servers (their websocket did not answer): every few seconds, a tick there takes as long.
    let mut poll = tokio::time::interval(every);
    poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    enum Step {
        Decide(Option<Decision>),
        Frame(Option<RoomFrame>),
        Back(socket::RoomStream),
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
            stream = async {
                match &mut again {
                    Some(r) => r.await,
                    None => std::future::pending().await,
                }
            } => Step::Back(stream),
            _ = poll.tick(), if polling => Step::Poll,
        };
        let decision = match step {
            Step::Decide(d) => {
                if let Some((why, _)) = untold.take_if(|(_, since)| since.elapsed() >= TELL_AFTER) {
                    tell(&why);
                    told = true;
                }
                d
            }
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
                feed = Feed::Poll;
                again = retry();
                untold = Some((reason, Instant::now()));
                None
            }
            Step::Back(mut stream) => {
                again = None;
                let watched = match &mut state {
                    Some(st) => {
                        // The first frame has everything there is now. What went while the connection was away is not in
                        // it, so nothing old may stay.
                        *st = RoomState::new(&st.room);
                        stream.watch(&st.room).await.is_ok()
                    }
                    None => true,
                };
                if watched {
                    feed = Feed::Socket(stream);
                    untold = None;
                    silent_since = None;
                    if std::mem::take(&mut told) {
                        let _ = app.emit("fishbowl-error", "");
                    }
                } else {
                    again = retry();
                }
                None
            }
            Step::Poll => {
                if let Some(st) = state.as_mut() {
                    let v = match &session {
                        Some(s) => s.room_objects(&st.room).await,
                        None => api.room_objects(&st.room).await,
                    };
                    if v.is_ok() {
                        silent_since = None;
                    } else if session.is_some() && profile.kind != Kind::Mmo {
                        // Stopped for longer, maybe with another world since. The window starts the room view anew, and
                        // keeps trying while the server is down.
                        if silent_since.get_or_insert_with(Instant::now).elapsed() >= LOST_AFTER {
                            app.state::<Fishbowl>().stop().await;
                            let _ = app.emit("fishbowl-lost", &name);
                            return;
                        }
                    }
                    if let Ok(v) = v {
                        // An answer has neither the bot's drawings nor the game time: those of the connection are old.
                        *st = RoomState::new(&st.room);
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
                    again = retry();
                    untold = Some(("closed".into(), Instant::now()));
                }
            }
            let _ = app.emit("fishbowl-room", RoomChange { profile: name.clone(), room: d.room, reason: d.reason });
            if matches!(feed, Feed::Poll) {
                poll.reset_immediately();
            }
        }
    }
}

fn emit_state<R: Runtime>(app: &AppHandle<R>, profile: &str, st: &RoomState) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::{SinkExt, StreamExt};
    use stillsuit_core::secrets::{profile_key, MemoryStore, SecretStore};
    use tauri::Listener;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::{TcpListener, TcpStream},
    };
    use tokio_tungstenite::tungstenite::Message;

    /// A server with one room, over the websocket and by request; it refuses requests without a shard, as the MMO does.
    /// The first connection ends after its first frame, with creeps a and b there; later only b is left.
    async fn server(listener: TcpListener, asked: Arc<StdMutex<Vec<String>>>) {
        let mut first = true;
        loop {
            let (mut tcp, _) = listener.accept().await.unwrap();
            let first = std::mem::take(&mut first);
            let asked = asked.clone();
            tokio::spawn(async move {
                let mut head = [0u8; 2048];
                let len = tcp.peek(&mut head).await.unwrap();
                let head = String::from_utf8_lossy(&head[..len]).to_string();
                let path = head.split(' ').nth(1).unwrap_or_default().to_string();
                if path.starts_with("/socket") {
                    socket(tcp, first).await;
                    return;
                }
                let body = if path.contains("shard=shard1") {
                    json!({ "ok": 1, "objects": [creep("b")], "users": {} })
                } else {
                    json!({ "error": "invalid shard" })
                }
                .to_string();
                asked.lock().unwrap().push(path);
                let _ = tcp.read(&mut [0u8; 4096]).await;
                let _ = tcp.write_all(format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
            });
        }
    }

    fn creep(id: &str) -> Value {
        json!({ "_id": id, "type": "creep", "x": 1, "y": 1 })
    }

    async fn socket(tcp: TcpStream, first: bool) {
        let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
        while let Some(Ok(m)) = ws.next().await {
            let text = m.to_string();
            if text.starts_with("auth") {
                ws.send(Message::text("auth ok x")).await.unwrap();
            } else if let Some(channel) = text.strip_prefix("subscribe ") {
                let objects = if first { json!({ "a": creep("a"), "b": creep("b") }) } else { json!({ "b": creep("b") }) };
                ws.send(Message::text(json!([channel, { "gameTime": if first { 1 } else { 9 }, "objects": objects }]).to_string())).await.unwrap();
                if first {
                    return;
                }
            }
        }
    }

    #[tokio::test]
    async fn a_lost_connection_comes_back_without_the_dead() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(StdMutex::new(vec![]));
        tokio::spawn(server(listener, asked.clone()));
        let profile = Profile { kind: Kind::Mmo, url, shard: Some("shard1".into()), auth: Auth::Token, ..Profile::local_default() };
        let secrets = MemoryStore::default();
        secrets.set(&profile_key("p", "token"), "t").unwrap();
        let session = Arc::new(Session::open("p", &profile, &secrets).await.unwrap());

        let app = tauri::test::mock_app();
        let (tx, mut states) = mpsc::unbounded_channel::<Value>();
        app.listen_any("fishbowl-state", move |e| {
            let _ = tx.send(serde_json::from_str(e.payload()).unwrap());
        });
        let (picks, picked) = mpsc::channel(8);
        tokio::spawn(feed_loop(app.handle().clone(), "p".into(), profile, Some(session), Arc::new(StdMutex::new(Chooser::default())), picked));
        picks.send("W1N1".into()).await.unwrap();

        let mut next = async || {
            let s = tokio::time::timeout(Duration::from_secs(20), states.recv()).await.expect("a room state").unwrap();
            let ids: Vec<String> = s["objects"].as_array().unwrap().iter().map(|o| o["_id"].as_str().unwrap().to_string()).collect();
            (s["game_time"].as_u64(), ids)
        };
        assert_eq!(next().await, (Some(1), vec!["a".to_string(), "b".to_string()]));
        // Meanwhile the server is asked, with the shard, until the connection is back: with it the game time.
        let mut polled = 0;
        loop {
            let (time, ids) = next().await;
            assert_eq!(ids, ["b"], "what died in between is gone");
            if time == Some(9) {
                break;
            }
            polled += 1;
        }
        assert!(polled > 0, "the server was asked meanwhile");
        assert!(asked.lock().unwrap().iter().all(|p| p.contains("room=W1N1&shard=shard1")), "{asked:?}");
    }
}
