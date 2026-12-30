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

use crate::sessions::{since, LoginOf, Since};

const RECENT: usize = 200;

struct Running {
    profile: String,
    login: LoginOf,
    rules_from: String,
    backend: String,
    tasks: [JoinHandle<()>; 2],
}

pub struct VoiceRuntime {
    pub speaker: Speaker,
    running: Mutex<Option<Running>>,
    recent: Arc<StdMutex<VecDeque<Envelope>>>,
}

#[derive(Clone, Serialize, specta::Type)]
pub struct Envelope {
    pub profile: String,
    pub notice: Notice,
}

#[derive(Serialize, specta::Type)]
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
        let login = LoginOf::new(&name, profile);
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
            // Events pull the room view's autopilot to their room (settings of the shown profile decide how much).
            if let Notice::Event { event, .. } = &notice {
                let (app, profile, event) = (emitter.clone(), profile_name.clone(), event.clone());
                tauri::async_runtime::spawn(async move {
                    app.state::<crate::fishbowl::Fishbowl>().on_event(&profile, &event).await;
                });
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
        *self.running.lock().await = Some(Running { profile: name, login, rules_from, backend, tasks: [monitor, announcer] });
        Ok(())
    }

    /// Starts again when the profile watched was changed since; ends when it is gone.
    pub async fn follow_changes(&self, app: &AppHandle) {
        let changed = {
            let r = self.running.lock().await;
            let Some(r) = r.as_ref() else { return };
            (r.profile.clone(), since(&r.profile, &r.login))
        };
        match changed {
            (_, Since::Same) => {}
            (_, Since::Gone) => self.stop().await,
            (name, Since::Changed) => {
                if let Err(e) = self.start(app, &name).await {
                    let _ = app.emit("voice-error", e);
                }
            }
        }
    }

    /// The profile voice runs for, if it runs.
    pub async fn running_profile(&self) -> Option<String> {
        self.running.lock().await.as_ref().map(|r| r.profile.clone())
    }

    /// The texts of the last events of `profile` (console lines and others), oldest first, for trying patterns.
    pub fn recent_lines(&self, profile: &str) -> Vec<String> {
        self.recent
            .lock()
            .unwrap()
            .iter()
            .filter(|e| e.profile == profile)
            .filter_map(|e| match &e.notice {
                Notice::Event { event, .. } if !event.text.is_empty() => Some(event.text.clone()),
                _ => None,
            })
            .collect()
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
