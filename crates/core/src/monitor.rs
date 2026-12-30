//! The monitor: one profile's live event stream. It signs in, follows the console websocket, polls the
//! owned rooms, notices when the server goes away and comes back, and reconnects on its own. What the room polls
//! find also goes into the rival radar ([`crate::rivals`]) and the diary ([`crate::diary`]).

use std::{sync::Arc, time::Duration};

use tokio::sync::mpsc;

use crate::{
    api::Api,
    events::{from_console_line, Event, Source},
    profile::Profile,
    secrets::SecretStore,
    session::Session,
    socket::{self, SocketEvent},
    watch::RoomWatcher,
};

pub const ROOM_POLL: Duration = Duration::from_secs(30);

/// Status events the monitor sends besides game and console events (kind `monitor`).
fn status(text: impl Into<String>) -> Event {
    Event::new(Source::Server, "monitor", None, text)
}

fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Notes a room poll in the rival radar and the diary (on disk; a failed write only costs this poll).
fn remember(profile: &str, watcher: &RoomWatcher, events: &[Event]) {
    let now = unix_now();
    if let Some(rooms) = watcher.last() {
        let mut rivals = crate::rivals::Rivals::load(profile);
        if rivals.observe(&rooms, events, now) {
            let _ = rivals.save(profile);
        }
    }
    note(profile, events);
}

/// Notes events in the diary.
fn note(profile: &str, events: &[Event]) {
    let mut diary = crate::diary::Diary::load(profile);
    if diary.note(events, unix_now()) {
        let _ = diary.save(profile);
    }
}

/// How long to wait before connecting again.
struct Backoff(Duration);

impl Backoff {
    const FIRST: Duration = Duration::from_secs(5);
    const MOST: Duration = Duration::from_secs(60);

    /// The wait after a connection (or a try at one) that lasted `held`: twice as long each time, but from the start
    /// again after one that stood for a while.
    fn after(&mut self, held: Duration) -> Duration {
        if held >= Self::MOST {
            self.0 = Self::FIRST;
        }
        let wait = self.0;
        self.0 = (wait * 2).min(Self::MOST);
        wait
    }
}

/// Runs until the receiver is dropped.
pub async fn run(name: String, profile: Profile, secrets: Arc<dyn SecretStore>, tx: mpsc::Sender<Event>, room_poll: Duration) {
    let mut backoff = Backoff(Backoff::FIRST);
    let mut server_up: Option<bool> = None;
    loop {
        if tx.is_closed() {
            return;
        }
        let started = tokio::time::Instant::now();
        let ended = connect_and_follow(&name, &profile, secrets.as_ref(), &tx, room_poll, &mut server_up).await;
        let wait = backoff.after(started.elapsed());
        if let Err(e) = ended {
            let _ = tx.send(status(format!("{e}; retrying in {} s", wait.as_secs()))).await;
        }
        // Is the server itself gone?
        let reachable = Api::new(&profile.url).version().await.is_ok();
        if server_up == Some(true) && !reachable {
            let down = Event::new(Source::Server, "server-down", None, format!("{} not reachable", profile.url));
            note(&name, std::slice::from_ref(&down));
            let _ = tx.send(down).await;
        }
        if !reachable {
            server_up = Some(false);
        }
        // Wait out the backoff, but reconnect as soon as a server that was down answers again.
        let until = tokio::time::Instant::now() + wait;
        while tokio::time::Instant::now() < until {
            tokio::time::sleep(Duration::from_secs(5).min(until - tokio::time::Instant::now())).await;
            if !reachable && Api::new(&profile.url).version().await.is_ok() {
                break;
            }
        }
    }
}

async fn connect_and_follow(
    name: &str,
    profile: &Profile,
    secrets: &dyn SecretStore,
    tx: &mpsc::Sender<Event>,
    room_poll: Duration,
    server_up: &mut Option<bool>,
) -> crate::Result<()> {
    let session = Session::open(name, profile, secrets).await?;
    if *server_up == Some(false) {
        let up = Event::new(Source::Server, "server-up", None, format!("{} is back", profile.url));
        note(name, std::slice::from_ref(&up));
        let _ = tx.send(up).await;
    }
    *server_up = Some(true);
    let me = session.me().await?;
    let mut stream = socket::connect(&profile.url, &session.token().await?, &me.id).await?;
    let _ = tx.send(status(format!("watching {name} as {}", me.username))).await;

    // Beside each other: looking at many rooms takes a while, and console lines must not wait for it.
    tokio::select! {
        r = follow_console(&mut stream, tx) => r,
        _ = watch_rooms(name, &session, RoomWatcher::new(&me.id), tx, room_poll) => Ok(()),
    }
}

/// The console lines until the connection ends (an error) or the receiver is dropped.
async fn follow_console(stream: &mut socket::ConsoleStream, tx: &mpsc::Sender<Event>) -> crate::Result<()> {
    loop {
        tokio::select! {
            ev = stream.events.recv() => {
                let events: Vec<Event> = match ev {
                    Some(SocketEvent::Log { lines, .. }) => lines.iter().map(|l| from_console_line("log", l)).collect(),
                    Some(SocketEvent::Error { message, .. }) => vec![Event::new(Source::Console, "error", None, message.clone()).with("line", message)],
                    Some(SocketEvent::Disconnected { reason }) => return Err(crate::Error::Api(format!("websocket closed: {reason}"))),
                    None => return Err(crate::Error::Api("websocket closed".into())),
                    Some(_) => vec![],
                };
                for e in events {
                    if tx.send(e).await.is_err() {
                        return Ok(());
                    }
                }
            }
            _ = tx.closed() => return Ok(()),
        }
    }
}

/// Looks at the owned rooms again and again until the receiver is dropped.
async fn watch_rooms(name: &str, session: &Session, mut watcher: RoomWatcher, tx: &mpsc::Sender<Event>, every: Duration) {
    let official = reqwest::Url::parse(session.api.base()).is_ok_and(|u| u.host_str().is_some_and(crate::ratelimit::is_official));
    loop {
        let events = match watcher.poll(session).await {
            Ok(events) => {
                remember(name, &watcher, &events);
                events
            }
            Err(e) => vec![status(format!("room poll: {e}"))],
        };
        for e in events {
            if tx.send(e).await.is_err() {
                return;
            }
        }
        tokio::time::sleep(watcher.pause(every, official)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_longer_only_while_it_keeps_failing() {
        let mut b = Backoff(Backoff::FIRST);
        let short = Duration::from_secs(1);
        let waits: Vec<u64> = (0..6).map(|_| b.after(short).as_secs()).collect();
        assert_eq!(waits, [5, 10, 20, 40, 60, 60]);
        assert_eq!(b.after(Duration::from_secs(3600)).as_secs(), 5, "a connection that stood for an hour");
        assert_eq!(b.after(short).as_secs(), 10);
    }

    /// The diary hears of the server going away from the monitor itself (room polls do not see it).
    #[tokio::test]
    #[allow(clippy::await_holding_lock)]
    async fn the_server_going_away_is_noted() {
        let _env = crate::paths::TEST_ENV.lock().unwrap_or_else(|e| e.into_inner());
        let data = tempfile::tempdir().unwrap();
        std::env::set_var("STILLSUIT_DATA_DIR", data.path());
        // It takes the login, and nothing after that works: neither the player's data nor the version.
        let (url, _, _) = crate::session::tests::login_server();
        let p = Profile { url, auth: crate::profile::Auth::Password, username: Some("me".into()), ..Profile::local_default() };
        let secrets = crate::secrets::MemoryStore::default();
        secrets.set(&crate::secrets::profile_key("home", "password"), "pw").unwrap();
        let (tx, mut rx) = mpsc::channel(8);
        let run = tokio::spawn(run("home".into(), p, Arc::new(secrets), tx, ROOM_POLL));
        while rx.recv().await.expect("an event").kind != "server-down" {}
        run.abort();
        let kinds: Vec<String> = crate::diary::Diary::load("home").entries.into_iter().map(|e| e.kind).collect();
        std::env::remove_var("STILLSUIT_DATA_DIR");
        assert_eq!(kinds, ["server-down"]);
    }
}
