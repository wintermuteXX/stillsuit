//! `stillsuit doctor`: checks everything a profile needs and gives a concrete fix for each problem.

use std::{
    net::{TcpStream, ToSocketAddrs},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

use serde::Serialize;

use crate::{
    api::Api,
    profile::{Auth, Kind, Profile},
    secrets::{self, SecretStore},
    Error,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Ok,
    Warn,
    Fail,
    /// Not applicable, or optional and absent.
    Skip,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Check {
    pub id: &'static str,
    pub name: &'static str,
    pub level: Level,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

impl Check {
    fn new(id: &'static str, name: &'static str, level: Level, detail: impl Into<String>) -> Self {
        Check { id, name, level, detail: detail.into(), fix: None }
    }
    fn fix(mut self, fix: impl Into<String>) -> Self {
        self.fix = Some(fix.into());
        self
    }
}

pub struct CmdOut {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// What the checks need from the machine; faked in tests.
pub trait System: Sync {
    /// `None` when the program is not installed.
    fn command(&self, program: &str, args: &[&str]) -> Option<CmdOut>;
    fn port_in_use(&self, host: &str, port: u16) -> bool;
    fn exists(&self, path: &Path) -> bool;
    fn os(&self) -> &'static str;
    fn home(&self) -> Option<PathBuf>;
}

pub struct RealSystem;

impl System for RealSystem {
    fn command(&self, program: &str, args: &[&str]) -> Option<CmdOut> {
        let out = Command::new(program).args(args).stdin(Stdio::null()).output().ok()?;
        Some(CmdOut {
            success: out.status.success(),
            stdout: String::from_utf8_lossy(&out.stdout).trim().to_string(),
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
        })
    }
    fn port_in_use(&self, host: &str, port: u16) -> bool {
        let Ok(addrs) = (host, port).to_socket_addrs() else { return false };
        addrs.into_iter().any(|a| TcpStream::connect_timeout(&a, Duration::from_millis(500)).is_ok())
    }
    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }
    fn os(&self) -> &'static str {
        std::env::consts::OS
    }
    fn home(&self) -> Option<PathBuf> {
        dirs::home_dir()
    }
}

fn install_docker_fix(os: &str) -> String {
    match os {
        "linux" => "install Docker Engine and the Compose plugin: https://docs.docker.com/engine/install/ \
                    (quick way: curl -fsSL https://get.docker.com | sh)"
            .into(),
        "windows" => "install Docker Desktop: winget install Docker.DockerDesktop".into(),
        "macos" => "install Docker Desktop: https://docs.docker.com/desktop/setup/install/mac-install/".into(),
        _ => "install Docker: https://docs.docker.com/get-docker/".into(),
    }
}

fn first_line(s: &str) -> &str {
    s.lines().next().unwrap_or("").trim()
}

/// Docker, daemon and Compose. Only for local profiles.
pub fn docker_checks(sys: &dyn System) -> Vec<Check> {
    let mut out = Vec::new();
    let Some(v) = sys.command("docker", &["--version"]) else {
        out.push(Check::new("docker", "Docker", Level::Fail, "not installed").fix(install_docker_fix(sys.os())));
        out.push(Check::new("daemon", "Docker daemon", Level::Skip, "needs Docker"));
        out.push(Check::new("compose", "Docker Compose", Level::Skip, "needs Docker"));
        return out;
    };
    out.push(Check::new("docker", "Docker", Level::Ok, first_line(&v.stdout)));

    match sys.command("docker", &["info", "--format", "{{.ServerVersion}}"]) {
        Some(o) if o.success && !o.stdout.is_empty() => {
            out.push(Check::new("daemon", "Docker daemon", Level::Ok, format!("running, version {}", o.stdout)))
        }
        Some(o) => {
            let msg = format!("{} {}", o.stdout, o.stderr);
            let fix = if msg.contains("permission denied") && sys.os() == "linux" {
                "add yourself to the docker group, then log in again: sudo usermod -aG docker $USER"
            } else if sys.os() == "linux" {
                "start the daemon: sudo systemctl enable --now docker"
            } else {
                "start Docker Desktop"
            };
            let detail = if msg.contains("permission denied") { "permission denied" } else { "not reachable" };
            out.push(Check::new("daemon", "Docker daemon", Level::Fail, detail).fix(fix));
        }
        None => out.push(Check::new("daemon", "Docker daemon", Level::Fail, "docker info failed")),
    }

    match sys.command("docker", &["compose", "version", "--short"]) {
        Some(o) if o.success => out.push(Check::new("compose", "Docker Compose", Level::Ok, first_line(&o.stdout))),
        _ => out.push(
            Check::new("compose", "Docker Compose", Level::Fail, "the compose plugin is missing").fix(
                if sys.os() == "linux" {
                    "install it: sudo apt install docker-compose-plugin (or your distribution's package)"
                } else {
                    "update Docker Desktop, it ships Compose"
                },
            ),
        ),
    }
    out
}

fn steam_client_paths(sys: &dyn System) -> Vec<PathBuf> {
    let Some(home) = sys.home() else { return vec![] };
    let rel = "steamapps/common/Screeps";
    match sys.os() {
        "linux" => vec![
            home.join(".steam/steam").join(rel),
            home.join(".local/share/Steam").join(rel),
            home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam").join(rel),
        ],
        "windows" => vec![PathBuf::from(r"C:\Program Files (x86)\Steam").join(rel)],
        "macos" => vec![home.join("Library/Application Support/Steam").join(rel)],
        _ => vec![],
    }
}

/// Runs every check for one profile, in display order.
pub async fn run(name: &str, profile: &Profile, secrets: &dyn SecretStore, sys: &dyn System) -> Vec<Check> {
    let mut checks = Vec::new();
    let local = profile.kind == Kind::Local;

    if local {
        checks.extend(docker_checks(sys));
        let file = profile.compose_file().expect("local profile");
        if sys.exists(&file) {
            checks.push(Check::new("compose-file", "Server files", Level::Ok, file.display().to_string()));
        } else if profile.is_managed() {
            checks.push(
                Check::new("compose-file", "Server files", Level::Fail, format!("{} is missing", file.display()))
                    .fix("stillsuit setup"),
            );
        } else {
            checks.push(
                Check::new("compose-file", "Server files", Level::Fail, format!("{} is missing", file.display()))
                    .fix(format!("fix compose_file in profile {name:?}, or remove it to use `stillsuit setup`")),
            );
        }

        if profile.is_managed() {
            checks.push(match secrets.get(secrets::STEAM_KEY) {
                Ok(Some(_)) => Check::new("steam-key", "Steam key", Level::Ok, "in the keychain"),
                Ok(None) => Check::new("steam-key", "Steam key", Level::Fail, "not set")
                    .fix("stillsuit setup (key from https://steamcommunity.com/dev/apikey)"),
                Err(e) => Check::new("steam-key", "Steam key", Level::Fail, e.to_string())
                    .fix("make sure a keychain is available (Secret Service on Linux)"),
            });
        }
    }

    // Server reachability.
    let api = Api::new(&profile.url);
    let version = api.version().await;
    let port_check = profile.host_port().map(|(host, port)| (host.clone(), port, sys.port_in_use(&host, port)));
    if local {
        if let Some((_, port, in_use)) = &port_check {
            checks.push(match (in_use, &version) {
                (false, _) => Check::new("port", "Port", Level::Ok, format!("{port} is free")),
                (true, Ok(_)) => Check::new("port", "Port", Level::Ok, format!("{port} is used by the Screeps server")),
                (true, Err(_)) => Check::new("port", "Port", Level::Fail, format!("{port} is used by another program"))
                    .fix(format!("stop that program, or change the port in the compose file and profile {name:?}")),
            });
        }
    }

    match &version {
        Ok(v) => {
            let mut detail = format!("{} answers", profile.url);
            if let Some(p) = v.protocol {
                detail += &format!(", protocol {p}");
            }
            if let Some(u) = v.users {
                detail += &format!(", {u} user(s)");
            }
            let mods: Vec<_> = v.features.iter().filter(|f| f.starts_with("screepsmod-")).cloned().collect();
            if !mods.is_empty() {
                detail += &format!(", mods: {}", mods.join(", "));
            }
            checks.push(Check::new("server", "Server", Level::Ok, detail));
        }
        Err(e) => {
            let fix = if local { "stillsuit server up".to_string() } else { format!("check the URL of profile {name:?}") };
            checks.push(Check::new("server", "Server", Level::Fail, e.to_string()).fix(fix));
        }
    }

    // Tick rate.
    if version.is_ok() {
        checks.push(match api.shard_ticks().await {
            Ok(ticks) => {
                let tick = match &profile.shard {
                    Some(s) => ticks.iter().find(|t| t.shard.as_deref() == Some(s.as_str())),
                    None => ticks.first(),
                };
                match tick {
                    Some(t) => {
                        let level = if local && t.tick_ms > 5000.0 { Level::Warn } else { Level::Ok };
                        let c = Check::new("tick", "Tick rate", level, format!("{:.0} ms per tick", t.tick_ms));
                        if level == Level::Warn {
                            c.fix("the server is slow; check CPU load, or lower tickRate in config.yml")
                        } else {
                            c
                        }
                    }
                    None => Check::new("tick", "Tick rate", Level::Warn, "shard not found")
                        .fix(format!("check the shard of profile {name:?}")),
                }
            }
            Err(e) => Check::new("tick", "Tick rate", Level::Warn, e.to_string()),
        });
    } else {
        checks.push(Check::new("tick", "Tick rate", Level::Skip, "server not reachable"));
    }

    checks.push(auth_check(name, profile, secrets, &api, version.is_ok()).await);

    // Optional extras.
    let steam = steam_client_paths(sys).into_iter().find(|p| sys.exists(p));
    checks.push(match steam {
        Some(p) => Check::new("steam-client", "Steam client", Level::Ok, p.display().to_string()),
        None => Check::new("steam-client", "Steam client", Level::Skip, "not found (optional, for the steamless client)"),
    });

    checks.push(match sys.command("claude", &["mcp", "list"]) {
        None => Check::new("mcp", "Claude Code MCP", Level::Skip, "Claude Code not found (optional)"),
        Some(o) if o.stdout.to_lowercase().contains("screeps") || o.stdout.contains("stillsuit-") => {
            Check::new("mcp", "Claude Code MCP", Level::Ok, "a Screeps MCP server is registered")
        }
        Some(_) => Check::new("mcp", "Claude Code MCP", Level::Skip, "no Screeps MCP server registered (optional)"),
    });

    checks
}

async fn auth_check(name: &str, profile: &Profile, secrets: &dyn SecretStore, api: &Api, reachable: bool) -> Check {
    const ID: &str = "auth";
    const NAME: &str = "Login";
    let login_fix = format!("stillsuit profile login {name}");
    let what = match profile.auth {
        Auth::None => {
            return Check::new(ID, NAME, Level::Skip, "no login configured (needed for deploy)").fix(login_fix)
        }
        Auth::Password => "password",
        Auth::Token => "token",
    };
    let secret = match secrets.get(&secrets::profile_key(name, what)) {
        Ok(Some(s)) => s,
        Ok(None) => return Check::new(ID, NAME, Level::Fail, format!("no {what} in the keychain")).fix(login_fix),
        Err(e) => return Check::new(ID, NAME, Level::Fail, e.to_string()),
    };
    if !reachable {
        return Check::new(ID, NAME, Level::Skip, format!("{what} stored; server not reachable"));
    }
    let result = match profile.auth {
        Auth::Password => {
            let user = profile.username.as_deref().unwrap_or_default();
            api.signin(user, &secret).await.map(|_| user.to_string())
        }
        _ => api.whoami(&secret).await,
    };
    match result {
        Ok(user) => Check::new(ID, NAME, Level::Ok, format!("signed in as {user}")),
        Err(Error::Api(m)) => Check::new(ID, NAME, Level::Fail, format!("{what} rejected: {m}")).fix(login_fix),
        Err(e) => Check::new(ID, NAME, Level::Warn, e.to_string()),
    }
}

/// Overall result: the worst level that counts (Skip does not).
pub fn worst(checks: &[Check]) -> Level {
    if checks.iter().any(|c| c.level == Level::Fail) {
        Level::Fail
    } else if checks.iter().any(|c| c.level == Level::Warn) {
        Level::Warn
    } else {
        Level::Ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::MemoryStore;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Fake {
        commands: HashMap<String, (bool, String, String)>,
        ports: Vec<u16>,
        files: Vec<PathBuf>,
        os: &'static str,
    }

    impl Fake {
        fn with(mut self, cmd: &str, ok: bool, out: &str, err: &str) -> Self {
            self.commands.insert(cmd.into(), (ok, out.into(), err.into()));
            self
        }
        fn docker_ok(self) -> Self {
            self.with("docker --version", true, "Docker version 29.1.3, build x", "")
                .with("docker info --format {{.ServerVersion}}", true, "29.1.3", "")
                .with("docker compose version --short", true, "2.40.0", "")
        }
    }

    impl System for Fake {
        fn command(&self, program: &str, args: &[&str]) -> Option<CmdOut> {
            let key = std::iter::once(program).chain(args.iter().copied()).collect::<Vec<_>>().join(" ");
            self.commands
                .get(&key)
                .map(|(ok, o, e)| CmdOut { success: *ok, stdout: o.clone(), stderr: e.clone() })
        }
        fn port_in_use(&self, _: &str, port: u16) -> bool {
            self.ports.contains(&port)
        }
        fn exists(&self, path: &Path) -> bool {
            self.files.iter().any(|f| f == path)
        }
        fn os(&self) -> &'static str {
            if self.os.is_empty() { "linux" } else { self.os }
        }
        fn home(&self) -> Option<PathBuf> {
            Some("/home/test".into())
        }
    }

    fn by_id<'a>(checks: &'a [Check], id: &str) -> &'a Check {
        checks.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("no check {id}"))
    }

    #[test]
    fn docker_missing_gives_os_specific_fix() {
        let checks = docker_checks(&Fake { os: "windows", ..Default::default() });
        assert_eq!(checks[0].level, Level::Fail);
        assert!(checks[0].fix.as_deref().unwrap().contains("winget"));
        assert_eq!(checks[1].level, Level::Skip);
    }

    #[test]
    fn docker_permission_denied() {
        let sys = Fake::default()
            .with("docker --version", true, "Docker version 29", "")
            .with("docker info --format {{.ServerVersion}}", false, "", "permission denied while trying to connect")
            .with("docker compose version --short", true, "2.40.0", "");
        let checks = docker_checks(&sys);
        assert_eq!(checks[1].detail, "permission denied");
        assert!(checks[1].fix.as_deref().unwrap().contains("usermod"));
        assert_eq!(checks[2].level, Level::Ok);
    }

    #[tokio::test]
    async fn managed_local_server_down() {
        // Nothing listens on port 1: server unreachable, port free, files and key missing.
        let mut p = Profile::local_default();
        p.url = "http://127.0.0.1:1".into();
        let checks = run("local", &p, &MemoryStore::default(), &Fake::default().docker_ok()).await;
        assert_eq!(by_id(&checks, "docker").level, Level::Ok);
        assert_eq!(by_id(&checks, "compose-file").fix.as_deref(), Some("stillsuit setup"));
        assert_eq!(by_id(&checks, "steam-key").level, Level::Fail);
        assert_eq!(by_id(&checks, "port").level, Level::Ok);
        assert_eq!(by_id(&checks, "server").fix.as_deref(), Some("stillsuit server up"));
        assert_eq!(by_id(&checks, "tick").level, Level::Skip);
        assert_eq!(by_id(&checks, "auth").level, Level::Skip);
        assert_eq!(by_id(&checks, "mcp").level, Level::Skip);
        assert_eq!(worst(&checks), Level::Fail);
    }

    #[tokio::test]
    async fn port_taken_by_something_else() {
        let mut p = Profile::local_default();
        p.url = "http://127.0.0.1:1".into();
        let sys = Fake { ports: vec![1], ..Fake::default().docker_ok() };
        let checks = run("local", &p, &MemoryStore::default(), &sys).await;
        assert_eq!(by_id(&checks, "port").level, Level::Fail);
    }

    #[tokio::test]
    async fn external_compose_and_stored_password() {
        let mut p = Profile::local_default();
        p.url = "http://127.0.0.1:1".into();
        p.compose_file = Some("/srv/screeps/docker-compose.yml".into());
        p.auth = Auth::Password;
        p.username = Some("me".into());
        let secrets = MemoryStore::default();
        secrets.set(&secrets::profile_key("local", "password"), "x").unwrap();
        let sys = Fake { files: vec!["/srv/screeps/docker-compose.yml".into()], ..Fake::default().docker_ok() }
            .with("claude mcp list", true, "screeps: npx screeps-mcp", "");
        let checks = run("local", &p, &secrets, &sys).await;
        assert_eq!(by_id(&checks, "compose-file").level, Level::Ok);
        assert!(checks.iter().all(|c| c.id != "steam-key"), "no Steam key check for an external server");
        assert_eq!(by_id(&checks, "auth").level, Level::Skip, "stored, but server down");
        assert_eq!(by_id(&checks, "mcp").level, Level::Ok);
    }

    #[tokio::test]
    async fn remote_profile_skips_docker() {
        let mut p = Profile::local_default();
        p.kind = Kind::Private;
        p.url = "http://127.0.0.1:1".into();
        let checks = run("remote", &p, &MemoryStore::default(), &Fake::default()).await;
        assert!(checks.iter().all(|c| !["docker", "port", "steam-key"].contains(&c.id)));
        assert!(by_id(&checks, "server").fix.as_deref().unwrap().contains("check the URL"));
    }

    #[test]
    fn steam_client_found() {
        let sys = Fake {
            files: vec!["/home/test/.local/share/Steam/steamapps/common/Screeps".into()],
            ..Default::default()
        };
        assert_eq!(steam_client_paths(&sys).into_iter().filter(|p| sys.exists(p)).count(), 1);
    }
}
