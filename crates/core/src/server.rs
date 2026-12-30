//! The local private server: Docker Compose up/down/status and the templates `stillsuit setup` writes.

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde::Serialize;
use serde_json::Value;

use crate::{Error, Result};

pub const COMPOSE_TEMPLATE: &str = include_str!("../../../templates/docker-compose.yml");
pub const CONFIG_TEMPLATE: &str = include_str!("../../../templates/config.yml");

/// Writes the compose file and launcher config into `dir`. Existing files are kept unless `force`.
/// Returns the files written.
pub fn write_templates(dir: &Path, force: bool) -> Result<Vec<PathBuf>> {
    std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    let mut written = Vec::new();
    for (name, text) in [("docker-compose.yml", COMPOSE_TEMPLATE), ("config.yml", CONFIG_TEMPLATE)] {
        let path = dir.join(name);
        if path.exists() && !force {
            continue;
        }
        std::fs::write(&path, text).map_err(|e| Error::io(&path, e))?;
        written.push(path);
    }
    Ok(written)
}

#[derive(Debug, Clone, PartialEq)]
pub struct ServiceState {
    pub service: String,
    pub state: String,
    pub status: String,
}

pub struct Compose {
    file: PathBuf,
}

impl Compose {
    pub fn new(file: impl Into<PathBuf>) -> Self {
        Compose { file: file.into() }
    }

    pub fn file(&self) -> &Path {
        &self.file
    }

    /// `docker compose -f <file> …`, run in the file's folder so a `.env` next to it applies.
    pub(crate) fn command(&self, args: &[&str]) -> Result<Command> {
        if !self.file.exists() {
            return Err(Error::Command(format!(
                "{} does not exist; run `stillsuit setup`",
                self.file.display()
            )));
        }
        let mut cmd = crate::proc::command("docker");
        cmd.arg("compose").arg("-f").arg(&self.file).args(args);
        if let Some(dir) = self.file.parent() {
            cmd.current_dir(dir);
        }
        Ok(cmd)
    }

    fn run(mut cmd: Command) -> Result<()> {
        let status = cmd
            .stdin(Stdio::null())
            .status()
            .map_err(|e| Error::Command(format!("docker: {e}")))?;
        if status.success() {
            Ok(())
        } else {
            Err(Error::Command(format!("docker compose failed ({status})")))
        }
    }

    /// Starts the server in the background. The Steam key, if given, goes in as an environment
    /// variable only (it overrides a `.env` value).
    pub fn up(&self, steam_key: Option<&str>) -> Result<()> {
        let mut cmd = self.command(&["up", "-d"])?;
        if let Some(k) = steam_key {
            cmd.env("STEAM_KEY", k);
        }
        Self::run(cmd)
    }

    /// Stops and removes the containers. The data volume stays.
    pub fn down(&self) -> Result<()> {
        let mut cmd = self.command(&["down"])?;
        // `${STEAM_KEY:?}` in the template would otherwise fail interpolation on `down`.
        cmd.env("STEAM_KEY", std::env::var("STEAM_KEY").unwrap_or_else(|_| "unused".into()));
        Self::run(cmd)
    }

    pub fn ps(&self) -> Result<Vec<ServiceState>> {
        let mut cmd = self.command(&["ps", "--all", "--format", "json"])?;
        cmd.env("STEAM_KEY", std::env::var("STEAM_KEY").unwrap_or_else(|_| "unused".into()));
        let out = cmd
            .stdin(Stdio::null())
            .output()
            .map_err(|e| Error::Command(format!("docker: {e}")))?;
        if !out.status.success() {
            return Err(Error::Command(format!(
                "docker compose ps failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            )));
        }
        Ok(parse_ps(&String::from_utf8_lossy(&out.stdout)))
    }
}

/// Starts a local profile's server. The managed server gets the Steam key from the keychain; an external
/// compose setup brings its own (`.env`).
pub fn start(name: &str, profile: &crate::profile::Profile, secrets: &dyn crate::secrets::SecretStore) -> Result<PathBuf> {
    let file = profile
        .compose_file()
        .ok_or_else(|| Error::Profile(format!("profile {name} is not local; only local servers can be started here")))?;
    let key = if profile.is_managed() {
        Some(
            secrets
                .get(crate::secrets::STEAM_KEY)?
                .ok_or_else(|| Error::Secret("no Steam key in the keychain; run `stillsuit setup`".into()))?,
        )
    } else {
        None
    };
    Compose::new(&file).up(key.as_deref())?;
    Ok(file)
}

/// Stops a local profile's server; data is kept.
pub fn stop(name: &str, profile: &crate::profile::Profile) -> Result<PathBuf> {
    let file = profile
        .compose_file()
        .ok_or_else(|| Error::Profile(format!("profile {name} is not local; only local servers can be stopped here")))?;
    Compose::new(&file).down()?;
    Ok(file)
}

// ---- version and update ----

/// Where the newest release of the server package is announced in machine-readable form: the `latest` dist-tag of
/// the `screeps` package on npm (the developers announce releases on Discord; GitHub releases are not kept up).
pub const NPM_LATEST: &str = "https://registry.npmjs.org/screeps/latest";

/// The game engine's own package; it has its own version numbers and is released ahead of the server at times.
pub const NPM_ENGINE_LATEST: &str = "https://registry.npmjs.org/@screeps/engine/latest";

/// The newest server release, and the engine: the one that release comes with, and the newest engine published.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Latest {
    /// The newest `screeps` (server package) release.
    pub server: String,
    /// The `@screeps/engine` version that release comes with (it fixes one).
    pub server_engine: Option<String>,
    /// The newest `@screeps/engine` published; newer than `server_engine` when no server release has it yet.
    pub engine: Option<String>,
}

impl Latest {
    /// A newer engine than the newest server release comes with: one an update would not bring.
    pub fn engine_ahead(&self) -> Option<&str> {
        match (self.engine.as_deref(), self.server_engine.as_deref()) {
            (Some(e), Some(s)) if is_newer(e, s) => Some(e),
            _ => None,
        }
    }
}

async fn npm_json(client: &reqwest::Client, url: &str) -> Result<Value> {
    let http_err = |e: reqwest::Error| Error::Http { url: url.into(), message: e.to_string() };
    client.get(url).send().await.map_err(http_err)?.error_for_status().map_err(http_err)?.json().await.map_err(http_err)
}

/// The newest released version of the `screeps` server package and of the engine. Two requests to npm; nothing
/// about the user is sent. Only the server's version is needed: the engine's are left out when npm does not answer.
pub async fn latest_release() -> Result<Latest> {
    let client = reqwest::Client::builder()
        .user_agent(concat!("stillsuit/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| Error::Http { url: NPM_LATEST.into(), message: e.to_string() })?;
    let v = npm_json(&client, NPM_LATEST).await?;
    let server = parse_npm_latest(&v).ok_or_else(|| Error::Http { url: NPM_LATEST.into(), message: "no version in the answer".into() })?;
    let engine = npm_json(&client, NPM_ENGINE_LATEST).await.ok().and_then(|e| parse_npm_latest(&e));
    Ok(Latest { server_engine: release_engine(&v), server, engine })
}

/// The engine a server release comes with (its `@screeps/engine` dependency), without `^`/`~`.
pub fn release_engine(release: &Value) -> Option<String> {
    release["dependencies"]["@screeps/engine"].as_str().map(|s| s.trim_start_matches(['^', '~', '=']).to_string()).filter(|s| !s.is_empty())
}

pub fn parse_npm_latest(v: &Value) -> Option<String> {
    v["version"].as_str().filter(|s| !s.is_empty()).map(String::from)
}

/// Whether `latest` is a newer version than `installed` (`x.y.z`, a pre-release such as `4.3.0-beta` is older than
/// its release). Unreadable versions count as not newer.
pub fn is_newer(latest: &str, installed: &str) -> bool {
    fn parse(v: &str) -> Option<(Vec<u64>, bool)> {
        let v = v.trim().trim_start_matches('v');
        let (core, pre) = match v.split_once('-') {
            Some((c, _)) => (c, true),
            None => (v, false),
        };
        let nums = core.split('.').map(|n| n.parse().ok()).collect::<Option<Vec<u64>>>()?;
        Some((nums, pre))
    }
    let (Some((l, lpre)), Some((i, ipre))) = (parse(latest), parse(installed)) else { return false };
    match l.cmp(&i) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => ipre && !lpre,
    }
}

/// The installed version of the server package, read inside the running container (`node_modules/screeps/
/// package.json` in the launcher's folder). For servers whose `/api/version` does not say it: screepsmod-admin-utils
/// replaces that answer and leaves `packageVersion` out. `None` when the server is not running or laid out otherwise.
pub fn installed_version(profile: &crate::profile::Profile) -> Option<String> {
    let file = profile.compose_file()?;
    let mut cmd = Compose::new(&file).command(&["exec", "-T", "screeps", "cat", "node_modules/screeps/package.json"]).ok()?;
    cmd.env("STEAM_KEY", std::env::var("STEAM_KEY").unwrap_or_else(|_| "unused".into()));
    let out = cmd.stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let v: Value = serde_json::from_slice(&out.stdout).ok()?;
    v["version"].as_str().map(String::from)
}

impl Compose {
    /// Runs a command and hands every line it prints (stdout and stderr) to `log` as it comes.
    fn run_streamed(mut cmd: Command, log: &mut dyn FnMut(&str)) -> Result<()> {
        let mut child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| Error::Command(format!("docker: {e}")))?;
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let mut readers = Vec::new();
        let out: Box<dyn std::io::Read + Send> = Box::new(child.stdout.take().expect("piped"));
        let err: Box<dyn std::io::Read + Send> = Box::new(child.stderr.take().expect("piped"));
        for pipe in [out, err] {
            let tx = tx.clone();
            readers.push(std::thread::spawn(move || {
                use std::io::BufRead;
                for line in std::io::BufReader::new(pipe).lines().map_while(|l| l.ok()) {
                    if tx.send(line).is_err() {
                        break;
                    }
                }
            }));
        }
        drop(tx);
        for line in rx {
            log(&line);
        }
        for r in readers {
            let _ = r.join();
        }
        let status = child.wait().map_err(|e| Error::Command(e.to_string()))?;
        if status.success() {
            Ok(())
        } else {
            Err(Error::Command(format!("docker compose failed ({status})")))
        }
    }

    fn streamed(&self, args: &[&str], steam_key: &str, log: &mut dyn FnMut(&str)) -> Result<()> {
        log(&format!("$ docker compose {}", args.join(" ")));
        let mut cmd = self.command(args)?;
        cmd.env("STEAM_KEY", steam_key);
        Self::run_streamed(cmd, log)
    }
}

/// Upgrades the server package, mods and bots inside the launcher's folder with Yarn Classic, as
/// `screeps-launcher upgrade` means to. Its release v1.17.0 (May 2026) runs `yarn up *`, which Yarn 1 does not know
/// ("Command "up" not found"; fixed on its main branch, not released), so we run `yarn upgrade` ourselves with the
/// launcher's own Node and Yarn. `package.json` asks for `*`, so this takes the newest versions and keeps the
/// launcher's pinned `resolutions`. `apply` first sets up Node, Yarn and package.json if they are missing.
const UPGRADE_SCRIPT: &str = "PATH=\"$PWD/deps/node/bin:$PATH\" exec deps/node/bin/node deps/yarn/bin/yarn.js upgrade --non-interactive";

/// Updates the server STILLSUIT runs: stops it, pulls the newest launcher image, upgrades the server package, mods
/// and bots (a restart alone keeps the installed versions, they are locked in the launcher's `yarn.lock`), and
/// starts it again. Every line of output goes to `log`. On a failure the server is started again as it was and the
/// error names the step. The data (world, users, code) stays in its volume.
pub fn update(name: &str, profile: &crate::profile::Profile, secrets: &dyn crate::secrets::SecretStore, log: &mut dyn FnMut(&str)) -> Result<()> {
    if !profile.is_managed() {
        return Err(Error::Profile(format!(
            "profile {name} uses its own compose file; update it there (e.g. `screeps-launcher upgrade` in the server's folder)"
        )));
    }
    update_file(&profile.compose_file().expect("managed profiles are local"), secrets, log)
}

/// [`update`] for the server whose compose file is `file` (one STILLSUIT runs).
pub fn update_file(file: &Path, secrets: &dyn crate::secrets::SecretStore, log: &mut dyn FnMut(&str)) -> Result<()> {
    let key = steam_key(secrets)?;
    let compose = Compose::new(file);
    let step = |what: &str, r: Result<()>| r.map_err(|e| Error::Command(format!("{what} failed: {e}")));
    log("Stopping the server…");
    step("stopping the server", compose.streamed(&["down"], &key, log))?;
    let steps = (|| -> Result<()> {
        log("Fetching the newest launcher image…");
        step("fetching the launcher image", compose.streamed(&["pull"], &key, log))?;
        log("Upgrading the server package and mods (this can take a few minutes)…");
        step("preparing the upgrade", compose.streamed(&["run", "--rm", "--no-deps", "screeps", "apply"], &key, log))?;
        step(
            "upgrading the packages",
            compose.streamed(&["run", "--rm", "--no-deps", "--entrypoint", "sh", "screeps", "-c", UPGRADE_SCRIPT], &key, log),
        )
    })();
    log("Starting the server…");
    let started = step("starting the server", compose.streamed(&["up", "-d"], &key, log));
    steps?;
    started
}

/// The Steam key the servers STILLSUIT runs need (from the keychain).
pub fn steam_key(secrets: &dyn crate::secrets::SecretStore) -> Result<String> {
    secrets.get(crate::secrets::STEAM_KEY)?.ok_or_else(|| Error::Secret("no Steam key in the keychain; run `stillsuit setup`".into()))
}

/// The server's own CLI (JavaScript, port 21026 inside the container), reached through `docker compose exec`.
/// It changes the world directly, so it is only used for local profiles.
pub struct ServerCli {
    file: PathBuf,
    service: String,
}

impl ServerCli {
    pub fn for_profile(name: &str, profile: &crate::profile::Profile) -> Result<Self> {
        let file = profile
            .compose_file()
            .ok_or_else(|| Error::Profile(format!("profile {name} is not local; the server CLI is only used on local servers")))?;
        Ok(Self::at(file))
    }

    /// The CLI of the server with this compose file.
    pub(crate) fn at(file: PathBuf) -> Self {
        ServerCli { file, service: "screeps".into() }
    }

    pub(crate) fn file(&self) -> &Path {
        &self.file
    }

    /// Runs JavaScript in the server CLI and returns what it printed (promises are awaited by the CLI).
    pub fn run(&self, js: &str) -> Result<String> {
        let mut cmd = Compose::new(&self.file).command(&[
            "exec",
            "-T",
            &self.service,
            "sh",
            "-c",
            "curl -s -X POST --data-binary @- http://127.0.0.1:21026/cli",
        ])?;
        cmd.env("STEAM_KEY", std::env::var("STEAM_KEY").unwrap_or_else(|_| "unused".into()));
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| Error::Command(format!("docker: {e}")))?;
        {
            use std::io::Write;
            let mut stdin = child.stdin.take().expect("piped");
            stdin.write_all(js.as_bytes()).map_err(|e| Error::Command(e.to_string()))?;
        }
        let out = child.wait_with_output().map_err(|e| Error::Command(e.to_string()))?;
        if !out.status.success() {
            return Err(Error::Command(format!("server CLI failed: {}", String::from_utf8_lossy(&out.stderr).trim())));
        }
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if text.starts_with("Error") || text.contains("\nError:") {
            return Err(Error::Command(format!("server CLI: {text}")));
        }
        Ok(text)
    }

    /// Like [`run`](Self::run) for an expression whose value is JSON.
    pub fn json(&self, expr: &str) -> Result<Value> {
        let text = self.run(&format!("Promise.resolve({expr}).then((v) => JSON.stringify(v === undefined ? null : v))"))?;
        serde_json::from_str(&text).map_err(|_| Error::Command(format!("server CLI: not JSON: {text}")))
    }
}

/// `docker compose ps --format json` prints one object per line (newer) or one array (older).
pub fn parse_ps(text: &str) -> Vec<ServiceState> {
    let text = text.trim();
    let items: Vec<Value> = if text.starts_with('[') {
        serde_json::from_str(text).unwrap_or_default()
    } else {
        text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
    };
    items
        .iter()
        .map(|v| ServiceState {
            service: v["Service"].as_str().unwrap_or("?").to_string(),
            state: v["State"].as_str().unwrap_or("?").to_string(),
            status: v["Status"].as_str().unwrap_or("").to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_keep_secrets_out() {
        assert!(COMPOSE_TEMPLATE.contains("${STEAM_KEY:?"));
        assert!(COMPOSE_TEMPLATE.contains("127.0.0.1:21025:21025"), "local servers bind to 127.0.0.1");
        assert!(!CONFIG_TEMPLATE.contains("steamKey:"));
    }

    #[test]
    fn write_templates_keeps_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(write_templates(dir.path(), false).unwrap().len(), 2);
        std::fs::write(dir.path().join("config.yml"), "edited").unwrap();
        assert!(write_templates(dir.path(), false).unwrap().is_empty());
        assert_eq!(std::fs::read_to_string(dir.path().join("config.yml")).unwrap(), "edited");
        assert_eq!(write_templates(dir.path(), true).unwrap().len(), 2);
    }

    #[test]
    fn ps_both_formats() {
        let lines = r#"{"Service":"screeps","State":"running","Status":"Up 5 minutes"}
{"Service":"mongo","State":"exited","Status":"Exited (0)"}"#;
        let a = parse_ps(lines);
        assert_eq!(a.len(), 2);
        assert_eq!(a[0].state, "running");
        let array = r#"[{"Service":"screeps","State":"running","Status":"Up"}]"#;
        assert_eq!(parse_ps(array)[0].service, "screeps");
        assert!(parse_ps("").is_empty());
    }

    #[test]
    fn newer_versions() {
        assert!(is_newer("4.3.4", "4.3.2"));
        assert!(is_newer("4.10.0", "4.9.9"));
        assert!(is_newer("4.3.0", "4.3.0-beta.11"));
        assert!(!is_newer("4.3.4", "4.3.4"));
        assert!(!is_newer("4.3.2", "4.3.4"));
        assert!(!is_newer("4.3.0-beta", "4.3.0"));
        assert!(!is_newer("garbage", "4.3.4"));
        assert_eq!(parse_npm_latest(&serde_json::json!({"name":"screeps","version":"4.3.4"})).as_deref(), Some("4.3.4"));
        assert_eq!(parse_npm_latest(&serde_json::json!({"error":"Not found"})), None);
        let release = serde_json::json!({"version":"4.3.4","dependencies":{"@screeps/engine":"4.3.4","@screeps/driver":"5.3.0"}});
        assert_eq!(release_engine(&release).as_deref(), Some("4.3.4"));
        assert_eq!(release_engine(&serde_json::json!({"dependencies":{"@screeps/engine":"^4.2.0"}})).as_deref(), Some("4.2.0"));
        let l = |e: Option<&str>| Latest { server: "4.3.4".into(), server_engine: Some("4.3.4".into()), engine: e.map(String::from) };
        assert_eq!(l(Some("4.4.3")).engine_ahead(), Some("4.4.3"));
        assert_eq!(l(Some("4.3.4")).engine_ahead(), None);
        assert_eq!(l(None).engine_ahead(), None);
    }

    #[test]
    fn missing_compose_file() {
        let c = Compose::new("/nonexistent/docker-compose.yml");
        assert!(matches!(c.up(None), Err(Error::Command(m)) if m.contains("stillsuit setup")));
    }
}
