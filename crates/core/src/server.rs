//! The local private server: Docker Compose up/down/status and the templates `stillsuit setup` writes.

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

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
        let mut cmd = Command::new("docker");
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
        Ok(ServerCli { file, service: "screeps".into() })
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
    fn missing_compose_file() {
        let c = Compose::new("/nonexistent/docker-compose.yml");
        assert!(matches!(c.up(None), Err(Error::Command(m)) if m.contains("stillsuit setup")));
    }
}
