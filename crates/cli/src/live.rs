//! What talks to a running game: console, events and voice, rooms, API requests.

use std::{path::PathBuf, process::ExitCode};

use anyhow::{bail, Context, Result};
use stillsuit_core::{
    announce, monitor,
    profile::Profiles,
    rules,
    secrets::Keyring,
    session::Session,
    socket::{self, SocketEvent},
    voice,
};

/// Follows the console, or runs an expression in it and shows its result.
pub async fn console_cmd(expression: Option<String>, profile: Option<&str>, seconds: Option<u64>) -> Result<ExitCode> {
    let profiles = Profiles::load()?;
    let (name, p) = profiles.resolve(profile)?;
    let session = Session::open(&name, p, &Keyring).await?;
    let me = session.me().await?;
    let mut stream = socket::connect(&p.url, &session.token().await?, &me.id).await?;
    // Without an end: a hundred years (u64::MAX overflows the clock).
    let wait = seconds.unwrap_or(if expression.is_some() { 10 } else { 100 * 365 * 24 * 3600 });
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(wait);
    let mut sent = false;
    loop {
        let ev = match tokio::time::timeout_at(deadline, stream.events.recv()).await {
            Ok(Some(ev)) => ev,
            Ok(None) | Err(_) => break,
        };
        match ev {
            SocketEvent::Connected => {
                eprintln!("connected to {} as {}", p.url, me.username);
                if let Some(e) = &expression {
                    session.console(e).await?;
                    sent = true;
                }
            }
            SocketEvent::Log { lines, .. } if expression.is_none() => lines.iter().for_each(|l| println!("{l}")),
            SocketEvent::Result { lines, .. } => {
                lines.iter().for_each(|l| println!("{l}"));
                if sent {
                    break;
                }
            }
            SocketEvent::Error { message, .. } => eprintln!("error: {message}"),
            SocketEvent::Disconnected { reason } => bail!("disconnected: {reason}"),
            _ => {}
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub async fn watch_cmd(profile: Option<&str>, silent: bool, seconds: Option<u64>, room_poll: u64) -> Result<ExitCode> {
    let profiles = Profiles::load()?;
    let (name, p) = profiles.resolve(profile)?;
    let (mut file, from) = rules::load(&name)?;
    if silent {
        file.voice.backend = rules::Backend::None;
    }
    let engine = rules::Engine::new(&file)?;
    eprintln!("watching {name} ({}); rules: {from}; voice: {:?}", p.url, voice::resolve(file.voice.backend));
    let speaker = voice::Speaker::new(file.voice.clone(), |e| eprintln!("voice: {e}"));
    let (tx, rx) = tokio::sync::mpsc::channel(256);
    let monitor = tokio::spawn(monitor::run(
        name.clone(),
        p.clone(),
        std::sync::Arc::new(Keyring),
        tx,
        std::time::Duration::from_secs(room_poll.max(5)),
    ));
    let announcer = announce::run(rx, engine, speaker, |n| match n {
        announce::Notice::Event { event, matched } => {
            let room = event.room.as_deref().map(|r| format!(" [{r}]")).unwrap_or_default();
            let mark = if matched > 0 { "*" } else { " " };
            println!("{mark} {:7} {:12}{room} {}", format!("{:?}", event.source).to_lowercase(), event.kind, event.text);
        }
        announce::Notice::Utterance { utterance: u } => match &u.suppressed {
            None => println!("  >> say: {}", u.text),
            Some(why) => println!("  -- not said ({why}): {}", u.text),
        },
    });
    match seconds {
        Some(s) => {
            let _ = tokio::time::timeout(std::time::Duration::from_secs(s), announcer).await;
            // let the last message finish speaking
            tokio::time::sleep(std::time::Duration::from_secs(if silent { 0 } else { 3 })).await;
        }
        None => announcer.await,
    }
    monitor.abort();
    Ok(ExitCode::SUCCESS)
}

/// Speaks a test sentence (or writes it to a file).
pub fn voice_test_cmd(text: Option<String>, profile: Option<&str>, wav: Option<PathBuf>) -> Result<ExitCode> {
    let profiles = Profiles::load()?;
    let (name, _) = profiles.resolve(profile)?;
    let (rules, from) = rules::load(&name)?;
    let text = text.unwrap_or_else(|| "STILLSUIT voice test. Attack in W7N7.".into());
    match wav {
        Some(path) => {
            voice::speak_to_wav(&rules.voice, &text, &path)?;
            println!("wrote {}", path.display());
        }
        None => {
            let backend = voice::resolve(rules.voice.backend);
            println!("speaking with {backend:?} (settings from {from})");
            voice::speak(&rules.voice, &text)?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Follows one room over the websocket, for debugging.
pub async fn room_cmd(room: String, profile: Option<&str>, seconds: u64, dump: bool) -> Result<ExitCode> {
    let profiles = Profiles::load()?;
    let (name, p) = profiles.resolve(profile)?;
    let session = Session::open(&name, p, &Keyring).await?;
    let mut stream = socket::connect_rooms(&p.url, &session.token().await?, p.shard.as_deref()).await?;
    stream.watch(&room).await?;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(seconds);
    while let Ok(Some(frame)) = tokio::time::timeout_at(deadline, stream.frames.recv()).await {
        match frame {
            socket::RoomFrame::Data { room, data } if dump => {
                println!("{}", serde_json::json!({ "room": room, "data": data }));
            }
            socket::RoomFrame::Data { room, data } => {
                let objects = data["objects"].as_object();
                let n = objects.map(|o| o.len()).unwrap_or(0);
                let removed = objects.map(|o| o.values().filter(|v| v.is_null()).count()).unwrap_or(0);
                let sample = objects
                    .and_then(|o| o.iter().find(|(_, v)| !v.is_null()))
                    .map(|(k, v)| format!("{k}: {}", v.to_string().chars().take(160).collect::<String>()))
                    .unwrap_or_default();
                let keys: Vec<_> = data.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
                println!("{room} t={} objects={n} removed={removed} keys={keys:?}\n    {sample}", data["gameTime"]);
            }
            socket::RoomFrame::Disconnected { reason } => bail!("disconnected: {reason}"),
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// A signed-in API request, for debugging.
pub async fn api_cmd(path: String, post: Option<String>, profile: Option<&str>) -> Result<ExitCode> {
    if !path.starts_with("/api/") {
        bail!("path must start with /api/");
    }
    let profiles = Profiles::load()?;
    let (name, p) = profiles.resolve(profile)?;
    let session = Session::open(&name, p, &Keyring).await?;
    let answer = match post {
        Some(body) => {
            let body: serde_json::Value = serde_json::from_str(&body).context("--post is not valid JSON")?;
            session.post(&path, &body).await?
        }
        None => session.get(&path).await?,
    };
    println!("{}", serde_json::to_string_pretty(&answer)?);
    // What the server said about this endpoint's limit, if anything (stderr, so the JSON stays clean).
    let endpoint = stillsuit_core::ratelimit::endpoint_of(&path);
    for l in stillsuit_core::ratelimit::snapshot().0.into_iter().filter(|l| l.endpoint == endpoint) {
        eprintln!("limit {}: {:?} of {:?} left, resets {:?}", l.endpoint, l.remaining, l.limit, l.reset);
    }
    Ok(ExitCode::SUCCESS)
}
