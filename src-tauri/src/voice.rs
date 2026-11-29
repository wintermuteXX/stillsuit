//! Voice in the app: one background monitor (by default for the default profile) feeding the rules and the
//! speaker; every notice also goes to the UI.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex as StdMutex},
};

use serde::Serialize;
use stillsuit_core::{
    announce::{self, Notice},
    monitor,
    profile::{Auth, Profiles},
    rules::{self, Engine, VoiceConfig},
    secrets::Keyring,
    voice::{self, Speaker},
};
use tauri::{async_runtime::JoinHandle, AppHandle, Emitter, Manager};
use tokio::sync::{mpsc, Mutex};

const RECENT: usize = 200;

/// How strongly an event pulls the fishbowl to its room. `focus` is for bots: `@stillsuit {"type":"focus","room":"W1N1"}`.
fn boost_for(kind: &str) -> Option<f64> {
    match kind {
        "nuke" => Some(300.0),
        "focus" => Some(250.0),
        "attack" => Some(200.0),
        "room-lost" => Some(150.0),
        "room-gained" => Some(80.0),
        "rcl" => Some(60.0),
        _ => None,
    }
}

struct Running {
    profile: String,
    rules_from: String,
    backend: String,
    tasks: [JoinHandle<()>; 2],
}

pub struct VoiceRuntime {
    pub speaker: Speaker,
    running: Mutex<Option<Running>>,
    recent: Arc<StdMutex<VecDeque<Envelope>>>,
}

#[derive(Clone, Serialize)]
pub struct Envelope {
    pub profile: String,
    pub notice: Notice,
}

#[derive(Serialize)]
pub struct VoiceView {
    pub profile: Option<String>,
    pub rules_from: Option<String>,
    pub backend: Option<String>,
    pub muted: bool,
    pub recent: Vec<Envelope>,
}

impl VoiceRuntime {
    pub fn new(app: AppHandle) -> Self {
        let speaker = Speaker::new(VoiceConfig::default(), move |e| {
            let _ = app.emit("voice-error", e);
        });
        VoiceRuntime { speaker, running: Mutex::new(None), recent: Arc::new(StdMutex::new(VecDeque::new())) }
    }

    pub async fn stop(&self) {
        if let Some(r) = self.running.lock().await.take() {
            for t in r.tasks {
                t.abort();
            }
        }
    }

    /// Starts watching `name` (replacing what ran before).
    pub async fn start(&self, app: &AppHandle, name: &str) -> Result<(), String> {
        self.stop().await;
        let profiles = Profiles::load().map_err(|e| e.to_string())?;
        let (name, profile) = profiles.resolve(Some(name)).map_err(|e| e.to_string())?;
        if profile.auth == Auth::None {
            return Err(format!("profile {name} has no login; voice needs the live console"));
        }
        let (file, rules_from) = rules::load(&name).map_err(|e| e.to_string())?;
        let engine = Engine::new(&file).map_err(|e| e.to_string())?;
        self.speaker.set_config(file.voice.clone());
        let backend = format!("{:?}", voice::resolve(file.voice.backend));

        let (tx, rx) = mpsc::channel(256);
        let monitor = tauri::async_runtime::spawn(monitor::run(
            name.clone(),
            profile.clone(),
            Arc::new(Keyring),
            tx,
            monitor::ROOM_POLL,
        ));
        let recent = self.recent.clone();
        let emitter = app.clone();
        let profile_name = name.clone();
        let announcer = tauri::async_runtime::spawn(announce::run(rx, engine, self.speaker.clone(), move |notice| {
            // Events in a room pull the fishbowl there (if it shows the same profile).
            if let Notice::Event { event, .. } = &notice {
                if let (Some(room), Some(amount)) = (&event.room, boost_for(&event.kind)) {
                    let (app, profile, room, kind) = (emitter.clone(), profile_name.clone(), room.clone(), event.kind.clone());
                    tauri::async_runtime::spawn(async move {
                        app.state::<crate::fishbowl::Fishbowl>().boost(&profile, &room, amount, &kind).await;
                    });
                }
            }
            let env = Envelope { profile: profile_name.clone(), notice };
            {
                let mut r = recent.lock().unwrap();
                r.push_back(env.clone());
                while r.len() > RECENT {
                    r.pop_front();
                }
            }
            let _ = emitter.emit("voice", env);
        }));
        *self.running.lock().await = Some(Running { profile: name, rules_from, backend, tasks: [monitor, announcer] });
        Ok(())
    }

    pub async fn view(&self) -> VoiceView {
        let r = self.running.lock().await;
        VoiceView {
            profile: r.as_ref().map(|r| r.profile.clone()),
            rules_from: r.as_ref().map(|r| r.rules_from.clone()),
            backend: r.as_ref().map(|r| r.backend.clone()),
            muted: self.speaker.muted(),
            recent: self.recent.lock().unwrap().iter().cloned().collect(),
        }
    }
}
