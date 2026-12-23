//! Local servers STILLSUIT runs itself: the first one ("default", `<data>/server`, compose project `stillsuit`,
//! port 21025, as `stillsuit setup` made it) and any number of further ones, each in `<data>/servers/<name>/` with
//! its own compose project `stillsuit-<name>`, port and world (volume), so they can run side by side. And taking in an
//! existing server: a profile can keep using its compose file ("take over"), or its world is copied into a new
//! server of ours ("move in"; the old volume is only read).

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{paths, profile::valid_name, server, Error, Result};

/// The server `stillsuit setup` made, kept where it was.
pub const DEFAULT: &str = "default";
/// Its port; further servers get the next free one from [`FIRST_EXTRA_PORT`] in steps of 10.
pub const DEFAULT_PORT: u16 = 21025;
const FIRST_EXTRA_PORT: u16 = 21045;
/// The benchmark server's port (see [`crate::benchmark`]).
const BENCH_PORT: u16 = crate::benchmark::BENCH_PORT;
const META: &str = "server.toml";
pub(crate) const LAUNCHER: &str = "screepers/screeps-launcher:latest";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ServerInfo {
    pub name: String,
    /// Folder with docker-compose.yml and config.yml.
    pub dir: PathBuf,
    /// Docker Compose project (`stillsuit`, `stillsuit-<name>`).
    pub project: String,
    pub port: u16,
    /// Where its world came from when it was moved in (a volume name).
    pub imported_from: Option<String>,
    /// The Docker volume with its world (`<project>_screeps-data`, or as an adopted server had it).
    pub volume: String,
}

impl ServerInfo {
    pub fn compose_file(&self) -> PathBuf {
        self.dir.join("docker-compose.yml")
    }
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
    /// The mods its launcher config names.
    pub fn mods(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.join("config.yml")).map(|t| crate::mods::of_config(&t)).unwrap_or_default()
    }
    /// Sets its mods (the base ones always); the launcher installs them at the next start. True when that changed them.
    pub fn set_mods(&self, mods: &[String]) -> Result<bool> {
        let want = crate::mods::with_base(mods)?;
        if crate::mods::same(&self.mods(), &want) {
            return Ok(false);
        }
        let path = self.dir.join("config.yml");
        let text = std::fs::read_to_string(&path).map_err(|e| Error::io(&path, e))?;
        std::fs::write(&path, crate::mods::set_in_config(&text, &want)).map_err(|e| Error::io(&path, e))?;
        Ok(true)
    }
    /// The Docker volume with its world.
    pub fn volume(&self) -> String {
        self.volume.clone()
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
struct Meta {
    port: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    imported_from: Option<String>,
    /// Project and volume when they are not `stillsuit-<name>` and `<project>_screeps-data` (servers adopted as they
    /// were, e.g. the benchmark server of before).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    volume: Option<String>,
}

fn extra_root() -> PathBuf {
    paths::data_dir().join("servers")
}

/// Folder of a managed server (whether it exists or not).
pub fn dir_of(name: &str) -> PathBuf {
    if name == DEFAULT {
        paths::managed_server_dir()
    } else {
        extra_root().join(name)
    }
}

fn info_in(name: &str, dir: &Path) -> Option<ServerInfo> {
    if !dir.join("docker-compose.yml").exists() {
        return None;
    }
    if name == DEFAULT {
        return Some(ServerInfo {
            name: DEFAULT.into(),
            dir: dir.to_path_buf(),
            project: "stillsuit".into(),
            port: DEFAULT_PORT,
            imported_from: None,
            volume: "stillsuit_screeps-data".into(),
        });
    }
    let meta: Meta = std::fs::read_to_string(dir.join(META)).ok().and_then(|t| toml::from_str(&t).ok())?;
    let project = meta.project.unwrap_or_else(|| format!("stillsuit-{name}"));
    let volume = meta.volume.unwrap_or_else(|| format!("{project}_screeps-data"));
    Some(ServerInfo { name: name.into(), dir: dir.to_path_buf(), project, port: meta.port, imported_from: meta.imported_from, volume })
}

pub fn get(name: &str) -> Option<ServerInfo> {
    info_in(name, &dir_of(name))
}

/// The benchmark server's name among the servers.
pub const BENCH: &str = "bench";

/// Before servers were managed alike, the benchmark server had its own folder `<data>/bench` (project
/// `stillsuit-bench`, port 21035, volume `stillsuit-bench_bench-data`). Moves that folder to `<data>/servers/bench`
/// as it is, so it becomes the server "bench" with its world; nothing is copied or deleted. Once only.
pub fn adopt_old_bench() {
    let old = paths::data_dir().join("bench");
    let new = dir_of(BENCH);
    if !old.join("docker-compose.yml").exists() || new.exists() {
        return;
    }
    let moved = std::fs::create_dir_all(extra_root()).and_then(|_| std::fs::rename(&old, &new));
    if let Err(e) = moved {
        crate::diag::log("error", &format!("adopting the old benchmark server folder: {e}"));
        return;
    }
    let meta = Meta {
        port: BENCH_PORT,
        imported_from: None,
        project: Some("stillsuit-bench".into()),
        volume: Some("stillsuit-bench_bench-data".into()),
    };
    if let Err(e) = std::fs::write(new.join(META), toml::to_string(&meta).expect("meta serializes")) {
        crate::diag::log("error", &format!("adopting the old benchmark server: {e}"));
    }
    crate::diag::log("info", "the benchmark server's folder moved to servers/bench; it is the server \"bench\" now");
}

/// The managed servers there are: "default" first (if it was set up), then the others by name.
pub fn list() -> Vec<ServerInfo> {
    adopt_old_bench();
    let mut out: Vec<ServerInfo> = get(DEFAULT).into_iter().collect();
    let mut extra: Vec<ServerInfo> = std::fs::read_dir(extra_root())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            valid_name(&name).then(|| info_in(&name, &e.path())).flatten()
        })
        .collect();
    extra.sort_by(|a, b| a.name.cmp(&b.name));
    out.extend(extra);
    out
}

/// The compose file for a server: the template with its own project name and port.
pub fn compose_text(project: &str, port: u16) -> String {
    server::COMPOSE_TEMPLATE
        .replacen("name: stillsuit\n", &format!("name: {project}\n"), 1)
        .replacen("\"127.0.0.1:21025:21025\"", &format!("\"127.0.0.1:{port}:21025\""), 1)
}

/// The launcher config of another server without its Steam key (ours comes from the keychain).
pub fn without_steam_key(config: &str) -> String {
    config
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            !(t.starts_with("steamKey:") || t.starts_with("steamKeyFile:"))
        })
        .map(|l| format!("{l}\n"))
        .collect()
}

fn port_free(port: u16) -> bool {
    std::net::TcpListener::bind(("127.0.0.1", port)).is_ok()
}

/// The next port for a new server: not one of ours, not the benchmark server's, and free right now.
fn next_port(taken: &[u16], wanted: Option<u16>) -> Result<u16> {
    wanted
        .into_iter()
        .chain((0..100).map(|i| FIRST_EXTRA_PORT + i * 10))
        .find(|p| !taken.contains(p) && (Some(*p) == wanted || *p != BENCH_PORT) && port_free(*p))
        .ok_or_else(|| Error::Command("no free port for another server".into()))
}

fn check_new_name(name: &str) -> Result<()> {
    if !valid_name(name) || name == DEFAULT {
        return Err(Error::Profile(format!("server name {name:?}: letters, digits, - and _, not \"default\"")));
    }
    if dir_of(name).exists() {
        return Err(Error::Profile(format!("a server {name} exists already")));
    }
    Ok(())
}

/// Makes a new server's folder: compose file, launcher config (`config`, or the template) and its port.
pub fn create(name: &str, config: Option<&str>, imported_from: Option<String>) -> Result<ServerInfo> {
    create_on(name, config, imported_from, None)
}

/// [`create`] with these mods besides the base ones.
pub fn create_with_mods(name: &str, mods: &[String]) -> Result<ServerInfo> {
    let config = crate::mods::set_in_config(server::CONFIG_TEMPLATE, &crate::mods::with_base(mods)?);
    create(name, Some(&config), None)
}

/// [`create`], on port `wanted` when it is free (else the next one).
pub fn create_on(name: &str, config: Option<&str>, imported_from: Option<String>, wanted: Option<u16>) -> Result<ServerInfo> {
    check_new_name(name)?;
    let taken: Vec<u16> = list().iter().map(|s| s.port).collect();
    let port = next_port(&taken, wanted)?;
    let dir = dir_of(name);
    std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    let project = format!("stillsuit-{name}");
    let files = [
        ("docker-compose.yml", compose_text(&project, port)),
        ("config.yml", config.map(String::from).unwrap_or_else(|| server::CONFIG_TEMPLATE.to_string())),
        (META, toml::to_string(&Meta { port, imported_from: imported_from.clone(), ..Meta::default() }).expect("meta serializes")),
    ];
    for (file, text) in files {
        let path = dir.join(file);
        std::fs::write(&path, text).map_err(|e| Error::io(&path, e))?;
    }
    let volume = format!("{project}_screeps-data");
    Ok(ServerInfo { name: name.into(), dir, project, port, imported_from, volume })
}

pub(crate) fn docker(args: &[&str]) -> Result<std::process::Output> {
    Command::new("docker").args(args).stdin(Stdio::null()).output().map_err(|e| Error::Command(format!("docker: {e}")))
}

pub(crate) fn docker_ok(args: &[&str]) -> Result<String> {
    let out = docker(args)?;
    if !out.status.success() {
        return Err(Error::Command(format!("docker {} failed: {}", args.first().unwrap_or(&""), String::from_utf8_lossy(&out.stderr).trim())));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Removes a server we made (not "default"): stops it, and with `delete_world` also deletes its volume, which
/// cannot be undone. Its folder goes either way.
pub fn remove(name: &str, delete_world: bool) -> Result<()> {
    if name == DEFAULT {
        return Err(Error::Profile("the default server is not removed here".into()));
    }
    let info = get(name).ok_or_else(|| Error::Profile(format!("no server {name}")))?;
    let compose = server::Compose::new(info.compose_file());
    compose.down()?;
    if delete_world {
        let out = docker(&["volume", "rm", &info.volume()])?;
        let err = String::from_utf8_lossy(&out.stderr);
        if !out.status.success() && !err.contains("no such volume") {
            return Err(Error::Command(format!("deleting the world failed: {}", err.trim())));
        }
    }
    std::fs::remove_dir_all(&info.dir).map_err(|e| Error::io(&info.dir, e))
}

/// Starts a server STILLSUIT runs (Steam key from the keychain, as an environment variable only).
pub fn start(info: &ServerInfo, secrets: &dyn crate::secrets::SecretStore) -> Result<()> {
    server::Compose::new(info.compose_file()).up(Some(&server::steam_key(secrets)?))
}

/// Stops it; the world stays in its volume.
pub fn stop(info: &ServerInfo) -> Result<()> {
    server::Compose::new(info.compose_file()).down()
}

/// Its container's state (`running`, `exited`, …), `None` when there is none (stopped) or Docker cannot say.
pub fn state(info: &ServerInfo) -> Option<String> {
    state_of(&info.compose_file(), "screeps")
}

/// The same for any compose file and service (servers taken over).
pub fn state_of(file: &Path, service: &str) -> Option<String> {
    server::Compose::new(file).ps().ok()?.into_iter().find(|s| s.service == service).map(|s| s.state)
}

/// Whether the server answers on its port (`/api/version`). A running container alone is not enough: on its first
/// start, and after an update, the launcher installs the server and mods for minutes before it listens.
pub fn ready(info: &ServerInfo) -> bool {
    ready_on(info.port)
}

/// [`ready`] for a port on this computer.
pub fn ready_on(port: u16) -> bool {
    use std::io::{Read, Write};
    use std::time::Duration;
    let Ok(addr) = format!("127.0.0.1:{port}").parse() else { return false };
    let Ok(mut s) = std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(800)) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_millis(1500)));
    let _ = s.set_write_timeout(Some(Duration::from_millis(800)));
    if s.write_all(b"GET /api/version HTTP/1.0\r\nHost: 127.0.0.1\r\n\r\n").is_err() {
        return false;
    }
    let mut buf = [0u8; 64];
    // Docker's port proxy accepts connections even while nothing listens inside; then it closes without an answer.
    matches!(s.read(&mut buf), Ok(n) if n > 0 && buf[..n].starts_with(b"HTTP/1.") && buf[..n].windows(3).any(|w| w == b"200"))
}

/// The last line the server printed (what it is doing while it starts), without colour codes.
pub fn last_log_line(info: &ServerInfo) -> Option<String> {
    last_log_line_of(&info.compose_file(), "screeps")
}

/// [`last_log_line`] for any compose file and service.
pub fn last_log_line_of(file: &Path, service: &str) -> Option<String> {
    let mut cmd = server::Compose::new(file).command(&["logs", "--tail", "5", "--no-log-prefix", service]).ok()?;
    cmd.env("STEAM_KEY", "unused");
    let out = cmd.stdin(Stdio::null()).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().rev().map(strip_ansi).map(|l| l.trim().to_string()).find(|l| !l.is_empty()).map(|l| l.chars().take(200).collect())
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\u{1b}' {
            if it.peek() == Some(&'[') {
                it.next();
                for d in it.by_ref() {
                    if d.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

// ---- taking in an existing server ----

/// What an existing compose setup is made of, as far as moving it in goes.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Existing {
    pub compose_file: PathBuf,
    pub project: String,
    /// The launcher service (one service with the screeps-launcher image).
    pub service: String,
    /// The Docker volume at /screeps (its world), when it is a named volume.
    pub volume: Option<String>,
    /// The launcher config on the host (bind-mounted at /screeps/config.yml).
    pub config: Option<PathBuf>,
    /// The port on 127.0.0.1 (or any address) that reaches the server's 21025.
    pub port: Option<u16>,
    /// Whether its containers run right now.
    pub running: bool,
    /// Why it cannot be moved in (it can still be taken over).
    pub problem: Option<String>,
}

/// Reads what [`inspect`] needs from `docker compose config --format json`. Only these fields are taken: the
/// output also holds the resolved environment (e.g. a Steam key from `.env`), which is never kept or shown.
pub fn parse_config(file: &Path, v: &Value) -> Existing {
    let mut e = Existing {
        compose_file: file.to_path_buf(),
        project: v["name"].as_str().unwrap_or_default().to_string(),
        service: String::new(),
        volume: None,
        config: None,
        port: None,
        running: false,
        problem: None,
    };
    let services = v["services"].as_object().cloned().unwrap_or_default();
    let launchers: Vec<(&String, &Value)> =
        services.iter().filter(|(_, s)| s["image"].as_str().is_some_and(|i| i.contains("screeps-launcher"))).collect();
    let Some((name, svc)) = launchers.first() else {
        e.problem = Some("no screeps-launcher service in it".into());
        return e;
    };
    e.service = (*name).clone();
    if services.len() > 1 {
        e.problem = Some("it has more services than the launcher (e.g. MongoDB, Redis); STILLSUIT moves in only a launcher with its world in one volume".into());
    }
    for m in svc["volumes"].as_array().into_iter().flatten() {
        let target = m["target"].as_str().unwrap_or_default();
        let source = m["source"].as_str().unwrap_or_default();
        match (m["type"].as_str(), target) {
            (Some("volume"), "/screeps") => {
                let full = v["volumes"][source]["name"].as_str().map(String::from);
                e.volume = full.or_else(|| Some(format!("{}_{source}", e.project)));
            }
            (Some("bind"), "/screeps/config.yml") => e.config = Some(PathBuf::from(source)),
            _ => {}
        }
    }
    for p in svc["ports"].as_array().into_iter().flatten() {
        if p["target"].as_u64() == Some(21025) {
            e.port = p["published"].as_str().and_then(|s| s.parse().ok()).or_else(|| p["published"].as_u64().map(|n| n as u16));
        }
    }
    if e.problem.is_none() && e.volume.is_none() {
        e.problem = Some("its world is not in a named volume at /screeps".into());
    }
    e
}

/// Looks at an existing compose setup (read only).
pub fn inspect(file: &Path) -> Result<Existing> {
    if !file.exists() {
        return Err(Error::Profile(format!("{} does not exist", file.display())));
    }
    let compose = server::Compose::new(file);
    // A Steam key requirement in the file must not stop the reading, and the file's own key is not needed here.
    let mut cmd = compose.command(&["config", "--format", "json"])?;
    cmd.env("STEAM_KEY", "unused");
    let out = cmd.stdin(Stdio::null()).output().map_err(|e| Error::Command(format!("docker: {e}")))?;
    if !out.status.success() {
        return Err(Error::Command(format!("docker compose config failed: {}", String::from_utf8_lossy(&out.stderr).trim())));
    }
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|e| Error::Command(format!("docker compose config: {e}")))?;
    let mut e = parse_config(file, &v);
    let mut ps = compose.command(&["ps", "-q"])?;
    ps.env("STEAM_KEY", "unused");
    e.running = ps.stdin(Stdio::null()).output().map(|o| !String::from_utf8_lossy(&o.stdout).trim().is_empty()).unwrap_or(false);
    Ok(e)
}

/// Copies an existing server's world (its volume) and launcher config into a new server of ours. The old setup is
/// only read; it must be stopped so its world is not copied half-written. `log` gets what happens.
pub fn move_in(file: &Path, name: &str, log: &mut dyn FnMut(&str)) -> Result<ServerInfo> {
    check_new_name(name)?;
    let e = inspect(file)?;
    if let Some(p) = &e.problem {
        return Err(Error::Profile(format!("cannot move it in: {p}")));
    }
    if e.running {
        return Err(Error::Profile(format!("stop it first (docker compose -f {} down); its world must not change while it is copied", file.display())));
    }
    let source = e.volume.clone().expect("checked by problem");
    docker_ok(&["volume", "inspect", &source]).map_err(|_| Error::Profile(format!("its volume {source} does not exist (was it ever started?)")))?;
    let config = match &e.config {
        Some(path) => Some(without_steam_key(&std::fs::read_to_string(path).map_err(|err| Error::io(path, err))?)),
        None => None,
    };
    log(&format!("Creating server {name}…"));
    let info = create(name, config.as_deref(), Some(source.clone()))?;
    let copied = (|| -> Result<()> {
        let target = info.volume();
        log(&format!("Creating its volume {target}…"));
        docker_ok(&[
            "volume",
            "create",
            "--label",
            &format!("com.docker.compose.project={}", info.project),
            "--label",
            "com.docker.compose.volume=screeps-data",
            &target,
        ])?;
        log(&format!("Copying the world from {source} (read only)…"));
        // As root, keeping owners; the new volume's top folder gets the owner of the old one, so the launcher can
        // write there as before.
        docker_ok(&[
            "run",
            "--rm",
            "--user",
            "0:0",
            "--entrypoint",
            "sh",
            "-v",
            &format!("{source}:/from:ro"),
            "-v",
            &format!("{target}:/to"),
            LAUNCHER,
            "-c",
            "cp -a /from/. /to/ && chown \"$(stat -c %u:%g /from)\" /to && du -sh /to",
        ])
        .map(|out| log(&format!("Copied: {}", out.trim())))
    })();
    if let Err(err) = copied {
        log("Failed; removing the half-made server again.");
        let _ = docker(&["volume", "rm", &info.volume()]);
        let _ = std::fs::remove_dir_all(&info.dir);
        return Err(err);
    }
    log(&format!("Done: server {name} on port {}.", info.port));
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn compose_text_sets_project_and_port() {
        let t = compose_text("stillsuit-test", 21045);
        assert!(t.contains("\nname: stillsuit-test\n"));
        assert!(t.contains("\"127.0.0.1:21045:21025\""));
        assert!(!t.contains("21025:21025"));
        // The template still has the lines this replaces.
        assert!(server::COMPOSE_TEMPLATE.contains("name: stillsuit\n"));
        assert!(server::COMPOSE_TEMPLATE.contains("\"127.0.0.1:21025:21025\""));
    }

    #[test]
    fn colour_codes_go() {
        assert_eq!(strip_ansi("\u{1b}[32m[4/4]\u{1b}[0m Building fresh packages..."), "[4/4] Building fresh packages...");
    }

    #[test]
    fn steam_key_stays_out() {
        let c = "steamKey: abc\nmods:\n  - screepsmod-auth\n  steamKeyFile: x\nserverConfig:\n  tickRate: 500\n";
        assert_eq!(without_steam_key(c), "mods:\n  - screepsmod-auth\nserverConfig:\n  tickRate: 500\n");
    }

    #[test]
    fn reads_a_launcher_compose() {
        let v = json!({
            "name": "mybot",
            "services": { "screeps": {
                "image": "screepers/screeps-launcher:latest",
                "environment": { "STEAM_KEY": "secret" },
                "volumes": [
                    { "type": "bind", "source": "/home/u/mybot/config.yml", "target": "/screeps/config.yml", "read_only": true },
                    { "type": "volume", "source": "screeps-data", "target": "/screeps" }
                ],
                "ports": [{ "target": 21025, "published": "21025", "host_ip": "127.0.0.1", "protocol": "tcp" }]
            }},
            "volumes": { "screeps-data": { "name": "mybot_screeps-data" } }
        });
        let e = parse_config(Path::new("/home/u/mybot/docker-compose.yml"), &v);
        assert_eq!(e.project, "mybot");
        assert_eq!(e.service, "screeps");
        assert_eq!(e.volume.as_deref(), Some("mybot_screeps-data"));
        assert_eq!(e.config.as_deref(), Some(Path::new("/home/u/mybot/config.yml")));
        assert_eq!(e.port, Some(21025));
        assert_eq!(e.problem, None);
        // Nothing of the environment is kept.
        assert!(!format!("{e:?}").contains("secret"));
    }

    #[test]
    fn refuses_what_it_cannot_move() {
        let mongo = json!({ "name": "x", "services": {
            "screeps": { "image": "screepers/screeps-launcher", "volumes": [{ "type": "volume", "source": "d", "target": "/screeps" }] },
            "mongo": { "image": "mongo" } }, "volumes": { "d": { "name": "x_d" } } });
        assert!(parse_config(Path::new("c.yml"), &mongo).problem.unwrap().contains("MongoDB"));
        let bind = json!({ "name": "x", "services": { "screeps": { "image": "screepers/screeps-launcher",
            "volumes": [{ "type": "bind", "source": "/srv/screeps", "target": "/screeps" }] } } });
        assert!(parse_config(Path::new("c.yml"), &bind).problem.unwrap().contains("named volume"));
        let none = json!({ "name": "x", "services": { "web": { "image": "nginx" } } });
        assert!(parse_config(Path::new("c.yml"), &none).problem.unwrap().contains("no screeps-launcher"));
    }

    #[test]
    fn create_list_and_names() {
        let tmp = tempfile::tempdir().unwrap();
        let _env = crate::paths::TEST_ENV.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("STILLSUIT_DATA_DIR", tmp.path());
        assert!(list().is_empty());
        assert!(create("default", None, None).is_err());
        assert!(create("bad name", None, None).is_err());
        let a = create("scratch", None, None).unwrap();
        assert_eq!(a.project, "stillsuit-scratch");
        assert_eq!(a.volume(), "stillsuit-scratch_screeps-data");
        assert!(a.port >= FIRST_EXTRA_PORT && a.port != BENCH_PORT);
        // The benchmark server of before: its folder becomes the server "bench", project and volume kept.
        let old = tmp.path().join("bench");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("docker-compose.yml"), "name: stillsuit-bench\n").unwrap();
        std::fs::write(old.join("rooms.json"), "{}").unwrap();
        let bench = list().into_iter().find(|s| s.name == BENCH).unwrap();
        assert_eq!((bench.port, bench.project.as_str(), bench.volume.as_str()), (BENCH_PORT, "stillsuit-bench", "stillsuit-bench_bench-data"));
        assert!(bench.dir.join("rooms.json").exists() && !old.exists());
        assert!(create("scratch", None, None).is_err());
        let b = create("world", Some("mods: []\n"), Some("old_screeps-data".into())).unwrap();
        assert_ne!(a.port, b.port);
        assert_eq!(std::fs::read_to_string(b.dir.join("config.yml")).unwrap(), "mods: []\n");
        let names: Vec<String> = list().into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["bench", "scratch", "world"]);
        assert_eq!(get("world").unwrap().imported_from.as_deref(), Some("old_screeps-data"));
        std::env::remove_var("STILLSUIT_DATA_DIR");
    }
}

/// Moves a throwaway server's world in for real (Docker and the launcher image needed):
/// `cargo test -p stillsuit-core --lib live::move_in -- --ignored --nocapture`
#[cfg(test)]
mod live {
    use super::*;

    #[test]
    #[ignore]
    fn move_in_a_throwaway_world() {
        let data = tempfile::tempdir().unwrap();
        let old = tempfile::tempdir().unwrap();
        let _env = crate::paths::TEST_ENV.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("STILLSUIT_DATA_DIR", data.path());
        let file = old.path().join("docker-compose.yml");
        std::fs::write(old.path().join("config.yml"), "steamKey: notreal\nmods: []\n").unwrap();
        std::fs::write(&file, "name: stillsuit-livetest-old\nservices:\n  screeps:\n    image: screepers/screeps-launcher:latest\n    environment:\n      STEAM_KEY: ${STEAM_KEY:?missing}\n    volumes:\n      - ./config.yml:/screeps/config.yml:ro\n      - screeps-data:/screeps\n    ports:\n      - \"127.0.0.1:21999:21025\"\nvolumes:\n  screeps-data:\n").unwrap();
        // A world with one file in it, owned like the launcher's.
        docker_ok(&["volume", "create", "stillsuit-livetest-old_screeps-data"]).unwrap();
        docker_ok(&["run", "--rm", "--user", "0:0", "--entrypoint", "sh", "-v", "stillsuit-livetest-old_screeps-data:/s", LAUNCHER, "-c", "echo world > /s/db.json && chown -R 1000:1000 /s"]).unwrap();
        let e = inspect(&file).unwrap();
        println!("{e:?}");
        assert_eq!(e.volume.as_deref(), Some("stillsuit-livetest-old_screeps-data"));
        assert_eq!(e.port, Some(21999));
        let r = move_in(&file, "livetest", &mut |l| println!("{l}"));
        let got = r.as_ref().ok().map(|info| docker_ok(&["run", "--rm", "--entrypoint", "sh", "-v", &format!("{}:/s:ro", info.volume()), LAUNCHER, "-c", "cat /s/db.json; stat -c %u /s"]));
        let cfg = std::fs::read_to_string(data.path().join("servers/livetest/config.yml")).ok();
        let _ = remove("livetest", true);
        let _ = docker(&["volume", "rm", "stillsuit-livetest-old_screeps-data"]);
        std::env::remove_var("STILLSUIT_DATA_DIR");
        r.unwrap();
        assert_eq!(got.unwrap().unwrap(), "world\n1000\n");
        assert_eq!(cfg.as_deref(), Some("mods: []\n"));
    }
}
