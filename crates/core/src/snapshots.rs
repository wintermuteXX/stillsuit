//! Snapshots of a local server's world, kept next to the server (`<server folder>/snapshots/<name>.json.gz`).
//!
//! The world of a server STILLSUIT runs is one file in its volume: `db.json` (the server's LokiJS storage: rooms,
//! objects, users, their code and memory). The rest of the volume is installed software (hundreds of MB) and is not
//! part of a snapshot. The server writes the whole file every 10 seconds, so it can be read while the server runs;
//! a copy caught mid-write does not parse and is read again. Putting one back needs the server stopped (it holds the
//! world in memory), so [`restore`] stops it, writes the file and starts it again if it ran.
//!
//! Only for STILLSUIT's own servers (Settings → Servers), not for servers taken over with their own compose file.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use serde::Serialize;

use crate::error::{Error, Result};
use crate::profile::{Kind, Profile};
use crate::servers::{self, ServerInfo, LAUNCHER};

const WORLD: &str = "db.json";
const EXT: &str = ".json.gz";

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Snapshot {
    pub name: String,
    /// Unix seconds.
    pub created: u64,
    /// Size on disk (compressed).
    pub bytes: u64,
}

/// The server of STILLSUIT's a local profile uses; none for other profiles and servers taken over.
pub fn server_of(profile: &Profile) -> Option<ServerInfo> {
    if profile.kind != Kind::Local || profile.compose_file.is_some() {
        return None;
    }
    servers::get(profile.server.as_deref().unwrap_or(servers::DEFAULT))
}

pub fn dir(info: &ServerInfo) -> PathBuf {
    info.dir.join("snapshots")
}

/// Letters, digits, `-`, `_` and `.`, not starting with a dot, at most 64.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('.')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn file_of(info: &ServerInfo, name: &str) -> Result<PathBuf> {
    if !valid_name(name) {
        return Err(Error::Profile(format!("snapshot name {name:?}: letters, digits, - _ . only")));
    }
    Ok(dir(info).join(format!("{name}{EXT}")))
}

/// Its snapshots, newest first.
pub fn list(info: &ServerInfo) -> Vec<Snapshot> {
    let mut all: Vec<Snapshot> = std::fs::read_dir(dir(info))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_str()?.strip_suffix(EXT)?.to_string();
            let meta = e.metadata().ok()?;
            let created = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
            valid_name(&name).then_some(Snapshot { name, created, bytes: meta.len() })
        })
        .collect();
    all.sort_by(|a, b| b.created.cmp(&a.created).then(a.name.cmp(&b.name)));
    all
}

/// A name from the time now: `2026-12-15_22-40-05`.
pub fn default_name() -> String {
    chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string()
}

fn volume_exists(info: &ServerInfo) -> bool {
    servers::docker(&["volume", "inspect", &info.volume()]).map(|o| o.status.success()).unwrap_or(false)
}

/// A running server writes its world every 10 s, when something changed. This waits for the next write, so the file has
/// everything up to now; none in that time: nothing changed.
fn wait_for_save(info: &ServerInfo) -> Result<()> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    // Not a write that had begun already: at least a second from now.
    let script = format!("i=0; while [ $i -lt 13 ] && [ \"$(stat -c %Y /from/{WORLD} || echo 0)\" -lt {} ]; do sleep 1; i=$((i+1)); done", now + 2);
    servers::docker(&["run", "--rm", "--entrypoint", "sh", "-v", &format!("{}:/from:ro", info.volume()), LAUNCHER, "-c", &script]).map(|_| ())
}

/// The world file as it is now (read only; the server may run).
fn read_world(info: &ServerInfo) -> Result<Vec<u8>> {
    if !volume_exists(info) {
        return Err(Error::Profile(format!("server {} has no world yet (start it once)", info.name)));
    }
    let from = format!("{}:/from:ro", info.volume());
    let file = format!("/from/{WORLD}");
    let mut last = String::new();
    for attempt in 0..5 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(1500));
        }
        let out = servers::docker(&["run", "--rm", "--entrypoint", "cat", "-v", &from, LAUNCHER, &file])?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if err.contains("No such file") {
                return Err(Error::Profile(format!("server {} has no world yet (start it once)", info.name)));
            }
            last = err;
            continue;
        }
        // Caught while the server wrote it: read again.
        if serde_json::from_slice::<serde::de::IgnoredAny>(&out.stdout).is_ok() {
            return Ok(out.stdout);
        }
        last = "the world file was being written".into();
    }
    Err(Error::Command(format!("could not read the world of server {}: {last}", info.name)))
}

/// Takes a snapshot (an existing one of the same name is replaced). The server may run; it then takes some seconds, see
/// [`wait_for_save`].
pub fn take(info: &ServerInfo, name: &str) -> Result<Snapshot> {
    let path = file_of(info, name)?;
    if servers::state(info).is_some() {
        wait_for_save(info)?;
    }
    let world = read_world(info)?;
    std::fs::create_dir_all(dir(info)).map_err(|e| Error::io(dir(info), e))?;
    let tmp = path.with_extension("tmp");
    let write = || -> std::io::Result<()> {
        let mut gz = GzEncoder::new(std::fs::File::create(&tmp)?, Compression::default());
        gz.write_all(&world)?;
        gz.finish()?.sync_all()
    };
    write().map_err(|e| Error::io(&tmp, e))?;
    std::fs::rename(&tmp, &path).map_err(|e| Error::io(&path, e))?;
    Ok(list(info).into_iter().find(|s| s.name == name).expect("just written"))
}

pub fn delete(info: &ServerInfo, name: &str) -> Result<()> {
    let path = file_of(info, name)?;
    std::fs::remove_file(&path).map_err(|e| Error::io(&path, e))
}

fn unpack(path: &Path) -> Result<Vec<u8>> {
    let mut world = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| GzDecoder::new(f).read_to_end(&mut world))
        .map_err(|e| Error::io(path, e))?;
    serde_json::from_slice::<serde::de::IgnoredAny>(&world).map_err(|e| Error::Profile(format!("{}: not a world ({e})", path.display())))?;
    Ok(world)
}

/// Puts a snapshot back. A running server is stopped for it and started again (`log` says what happens); then it
/// waits until the server answers (at most `wait`).
pub fn restore(info: &ServerInfo, name: &str, secrets: &dyn crate::secrets::SecretStore, wait: Duration, log: &mut dyn FnMut(&str)) -> Result<()> {
    let path = file_of(info, name)?;
    if !path.exists() {
        return Err(Error::Profile(format!("server {} has no snapshot {name}", info.name)));
    }
    let world = unpack(&path)?;
    if !volume_exists(info) {
        return Err(Error::Profile(format!("server {} has no world yet (start it once)", info.name)));
    }
    let was_running = servers::state(info).is_some();
    if was_running {
        log(&format!("Stopping server {}…", info.name));
        servers::stop(info)?;
    }
    log(&format!("Putting snapshot {name} back…"));
    write_world(info, &world)?;
    if was_running {
        log(&format!("Starting server {}…", info.name));
        servers::start(info, secrets)?;
        let since = Instant::now();
        while !servers::ready(info) {
            if since.elapsed() > wait {
                return Err(Error::Command(format!("server {} did not answer within {} s after the restore", info.name, wait.as_secs())));
            }
            std::thread::sleep(Duration::from_secs(2));
        }
        log(&format!("Server {} is back with snapshot {name}.", info.name));
    }
    Ok(())
}

/// Writes the world file into the (stopped) server's volume, owned like the volume's top folder.
fn write_world(info: &ServerInfo, world: &[u8]) -> Result<()> {
    let to = format!("{}:/to", info.volume());
    let script = format!("cat > /to/{WORLD}.restore && chown \"$(stat -c %u:%g /to)\" /to/{WORLD}.restore && mv /to/{WORLD}.restore /to/{WORLD}");
    let mut child = Command::new("docker")
        .args(["run", "--rm", "-i", "--user", "0:0", "--entrypoint", "sh", "-v", &to, LAUNCHER, "-c", &script])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Error::Command(format!("docker: {e}")))?;
    let written = child.stdin.take().expect("piped").write_all(world);
    let out = child.wait_with_output().map_err(|e| Error::Command(format!("docker: {e}")))?;
    if let Err(e) = written {
        return Err(Error::Command(format!("docker: writing the world: {e}")));
    }
    if !out.status.success() {
        return Err(Error::Command(format!("docker: writing the world failed: {}", String::from_utf8_lossy(&out.stderr).trim())));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert!(valid_name("2026-12-15_22-40-05"));
        assert!(valid_name("before.raid"));
        assert!(!valid_name(""));
        assert!(!valid_name(".hidden"));
        assert!(!valid_name("../x"));
        assert!(!valid_name("a b"));
        assert!(!valid_name(&"x".repeat(65)));
    }

    #[test]
    fn list_and_unpack() {
        let dir = std::env::temp_dir().join(format!("stillsuit-snap-{}", std::process::id()));
        let info = ServerInfo { name: "t".into(), dir: dir.clone(), project: "p".into(), port: 1, imported_from: None, volume: "v".into() };
        std::fs::create_dir_all(super::dir(&info)).unwrap();
        let path = file_of(&info, "one").unwrap();
        let mut gz = GzEncoder::new(std::fs::File::create(&path).unwrap(), Compression::default());
        gz.write_all(br#"{"collections":[]}"#).unwrap();
        gz.finish().unwrap();
        std::fs::write(super::dir(&info).join("junk.txt"), "x").unwrap();
        let all = list(&info);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].name, "one");
        assert!(all[0].bytes > 0);
        assert_eq!(unpack(&path).unwrap(), br#"{"collections":[]}"#);
        std::fs::write(&path, b"not gz").unwrap();
        assert!(unpack(&path).is_err());
        delete(&info, "one").unwrap();
        assert!(list(&info).is_empty());
        assert!(file_of(&info, "../x").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Snapshot and restore on a throwaway volume for real (Docker and the launcher image needed; no server is started):
/// `cargo test -p stillsuit-core --lib snapshots::live -- --ignored --nocapture`
#[cfg(test)]
mod live {
    use super::*;
    use crate::servers::docker_ok;

    #[test]
    #[ignore]
    fn snapshot_and_restore_a_throwaway_world() {
        let dir = tempfile::tempdir().unwrap();
        let volume = "stillsuit-snaptest_screeps-data";
        let info = ServerInfo { name: "snaptest".into(), dir: dir.path().into(), project: "stillsuit-snaptest".into(), port: 21998, imported_from: None, volume: volume.into() };
        // No world yet.
        assert!(take(&info, "x").is_err());
        docker_ok(&["volume", "create", volume]).unwrap();
        let sh = |script: &str| docker_ok(&["run", "--rm", "--user", "0:0", "--entrypoint", "sh", "-v", &format!("{volume}:/s"), LAUNCHER, "-c", script]);
        sh(r#"echo '{"world":1}' > /s/db.json && echo keep > /s/other && chown -R 1000:1000 /s"#).unwrap();
        let result = (|| {
            let s = take(&info, "one")?;
            println!("{s:?}");
            sh(r#"echo '{"world":2}' > /s/db.json"#)?;
            restore(&info, "one", &crate::secrets::MemoryStore::default(), Duration::from_secs(5), &mut |l| println!("{l}"))?;
            sh("cat /s/db.json; cat /s/other; stat -c %u /s/db.json")
        })();
        let _ = crate::servers::docker(&["volume", "rm", volume]);
        let out = result.unwrap();
        assert_eq!(out.split_whitespace().collect::<Vec<_>>(), [r#"{"world":1}"#, "keep", "1000"]);
    }
}
