//! Holding a local server's simulation still while objects are changed (scenarios, duels, speedruns). The server
//! remembers a pause, even over a restart, so a run that ends with the app in the middle of one would leave it
//! standing. Each pause is therefore noted in `<data>/paused/` first; a note nobody holds any more is one left behind
//! ([`release_left`]).

use std::{
    fs::{File, OpenOptions},
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use crate::{
    scenario::cli_run,
    server::ServerCli,
    Error, Result,
};

/// Compose files of the servers this program holds paused now.
static HELD: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn dir() -> PathBuf {
    crate::paths::data_dir().join("paused")
}

/// The note of a paused server: its compose file's path, in a file that stays locked while its program lives.
struct Note {
    server: PathBuf,
    path: PathBuf,
    /// Held open for its lock; the system lets go of it when the program ends, however it ends.
    file: File,
}

impl Note {
    fn make(dir: &Path, server: &Path) -> std::io::Result<Note> {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut h = DefaultHasher::new();
        server.hash(&mut h);
        std::fs::create_dir_all(dir)?;
        let path = dir.join(format!("{:016x}.txt", h.finish()));
        let mut file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&path)?;
        file.try_lock()?;
        file.set_len(0)?;
        file.rewind()?;
        file.write_all(server.to_string_lossy().as_bytes())?;
        HELD.lock().unwrap().push(server.to_path_buf());
        Ok(Note { server: server.to_path_buf(), path, file })
    }

    /// The simulation runs again.
    fn done(self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

impl Drop for Note {
    fn drop(&mut self) {
        let _ = self.file.unlock();
        let mut held = HELD.lock().unwrap();
        if let Some(i) = held.iter().position(|s| *s == self.server) {
            held.swap_remove(i);
        }
    }
}

/// Runs `body` with the simulation paused, so the processors do not write objects back over the changes.
pub(crate) async fn paused<F, Fut, T>(cli: &Arc<ServerCli>, body: F) -> Result<T>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<T>>,
{
    // Without a note (a full disk) the pause works all the same.
    let note = Note::make(&dir(), cli.file()).ok();
    if let Err(e) = cli_run(cli, PAUSE.into()).await {
        if let Some(n) = note {
            n.done();
        }
        return Err(e);
    }
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let r = body().await;
    cli_run(cli, RESUME.into()).await?;
    if let Some(n) = note {
        n.done();
    }
    r
}

const PAUSE: &str = "system.pauseSimulation()";
const RESUME: &str = "system.resumeSimulation()";

fn resume(server: &Path) -> Result<()> {
    ServerCli::at(server.to_path_buf()).run(RESUME).map(|_| ())
}

/// Lets servers run on that a program which is gone left paused. Returns how many are still to do (their server does
/// not answer now). Blocks.
pub fn release_left() -> usize {
    release_in(&dir(), resume)
}

fn release_in(dir: &Path, resume: impl Fn(&Path) -> Result<()>) -> usize {
    let mut left = 0;
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = e.path();
        let Ok(mut file) = OpenOptions::new().read(true).write(true).open(&path) else { continue };
        // Locked: a run is at it right now.
        if file.try_lock().is_err() {
            continue;
        }
        let mut server = String::new();
        let server = file.read_to_string(&mut server).map(|_| PathBuf::from(server));
        let done = match &server {
            // The server was removed since.
            Ok(s) if !s.exists() => Ok(()),
            Ok(s) => resume(s).inspect(|_| crate::diag::log("info", &format!("a run ended while {} was paused; it runs on now", s.display()))),
            Err(e) => Err(Error::Command(e.to_string())),
        };
        match done {
            Ok(()) => {
                let _ = std::fs::remove_file(&path);
            }
            Err(_) => left += 1,
        }
    }
    left
}

/// Before this program quits in the middle of a run: lets the servers it holds paused run on. Blocks.
pub fn release_held() {
    let held = HELD.lock().unwrap().clone();
    for server in held {
        if let Err(e) = resume(&server) {
            // The note stays: the next start tries again.
            crate::diag::log("warn", &format!("{} stays paused until the next start: {e}", server.display()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn a_pause_left_behind_is_ended_and_a_running_one_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let server = dir.path().join("docker-compose.yml");
        std::fs::write(&server, "").unwrap();
        let notes = dir.path().join("paused");
        let resumed = RefCell::new(Vec::new());
        let ok = |s: &Path| {
            resumed.borrow_mut().push(s.to_path_buf());
            Ok(())
        };

        let note = Note::make(&notes, &server).unwrap();
        assert!(HELD.lock().unwrap().contains(&server));
        assert!(Note::make(&notes, &server).is_err(), "held once at a time");
        assert_eq!(release_in(&notes, ok), 0);
        assert!(resumed.borrow().is_empty(), "the run is still at it");

        // The program is gone: its lock too, the note stays.
        drop(note);
        assert!(!HELD.lock().unwrap().contains(&server));
        assert_eq!(release_in(&notes, |_| Err(Error::Command("not running".into()))), 1, "tried again later");
        assert_eq!(release_in(&notes, ok), 0);
        assert_eq!(*resumed.borrow(), std::slice::from_ref(&server));
        assert_eq!(release_in(&notes, ok), 0);
        assert_eq!(resumed.borrow().len(), 1, "once is enough");

        // A pause that ended as it should leaves nothing; neither does one of a server that is gone.
        Note::make(&notes, &server).unwrap().done();
        assert_eq!(std::fs::read_dir(&notes).unwrap().count(), 0);
        drop(Note::make(&notes, &server).unwrap());
        std::fs::remove_file(&server).unwrap();
        assert_eq!(release_in(&notes, ok), 0);
        assert_eq!(resumed.borrow().len(), 1);
        assert_eq!(std::fs::read_dir(&notes).unwrap().count(), 0);
    }
}
