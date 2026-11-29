//! "Connect Claude Code": STILLSUIT starts the community MCP server `screeps-mcp` for a profile, with the
//! profile's password or token from the keychain passed only as an environment variable. The config file it
//! writes has a `${…}` placeholder instead of the secret.
//!
//! Claude Code runs `<stillsuit> mcp-serve <profile>`; registration is `claude mcp add` when that CLI exists,
//! otherwise the user gets the command to run.

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde::Serialize;
use serde_json::{json, Value};

use crate::{
    paths,
    profile::{Auth, Profile, Profiles},
    secrets::{self, SecretStore},
    Error, Result,
};

/// Pinned, so an update of the package never runs unseen.
pub const SCREEPS_MCP: &str = "screeps-mcp@2026.4.91656";
const SECRET_ENV: &str = "STILLSUIT_SCREEPS_SECRET";

/// The name the server gets in Claude Code.
pub fn server_name(profile: &str) -> String {
    format!("stillsuit-{profile}")
}

/// screeps-mcp's config for one profile, with a placeholder for the secret.
pub fn config_for(name: &str, p: &Profile) -> Result<Value> {
    let rest = p.url.split_once("://").map(|(_, r)| r).unwrap_or(&p.url);
    let authority = rest.split('/').next().unwrap_or(rest);
    let secure = p.url.starts_with("https://");
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, port)) => (h.to_string(), port.parse::<u16>().ok()),
        None => (authority.to_string(), None),
    };
    let mut prof = json!({ "host": host, "secure": secure });
    if let Some(port) = port {
        prof["port"] = json!(port);
    }
    match p.auth {
        Auth::Token => prof["token"] = json!(format!("${{{SECRET_ENV}}}")),
        Auth::Password => {
            prof["username"] = json!(p.username.clone().unwrap_or_default());
            prof["password"] = json!(format!("${{{SECRET_ENV}}}"));
        }
        Auth::None => return Err(Error::Profile(format!("profile {name} has no login; Claude Code needs one"))),
    }
    if let Some(s) = &p.shard {
        prof["shardDefault"] = json!(s);
    }
    Ok(json!({ "defaultProfile": name, "profiles": { name: prof } }))
}

fn node_major(version: &str) -> Option<u32> {
    version.trim().trim_start_matches('v').split('.').next()?.parse().ok()
}

/// Node's version if installed (screeps-mcp needs 20 or newer).
pub fn node_version() -> Option<String> {
    let out = Command::new("node").arg("--version").stdin(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Runs screeps-mcp for the profile on this process's stdin/stdout (the MCP channel). Returns its exit code.
pub fn serve(name: &str, secrets: &dyn SecretStore) -> Result<i32> {
    let profiles = Profiles::load()?;
    let (name, p) = profiles.resolve(Some(name))?;
    let what = match p.auth {
        Auth::Token => "token",
        _ => "password",
    };
    let secret = secrets
        .get(&secrets::profile_key(&name, what))?
        .ok_or_else(|| Error::Secret(format!("no {what} stored for {name}; log in first")))?;
    let dir = paths::data_dir().join("mcp");
    std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    let config = dir.join(format!("{name}.json"));
    std::fs::write(&config, serde_json::to_string_pretty(&config_for(&name, p)?).expect("json")).map_err(|e| Error::io(&config, e))?;
    let npx = if cfg!(windows) { "npx.cmd" } else { "npx" };
    let status = Command::new(npx)
        .args(["-y", SCREEPS_MCP])
        .env("SCREEPS_MCP_CONFIG", &config)
        .env(SECRET_ENV, secret)
        .status()
        .map_err(|e| Error::Command(format!("npx (Node.js) not found: {e}")))?;
    Ok(status.code().unwrap_or(1))
}

#[derive(Debug, Clone, Serialize)]
pub struct McpStatus {
    pub node: Option<String>,
    pub node_ok: bool,
    pub claude_cli: bool,
    pub registered: bool,
    /// The command that registers the server, for copying when there is no `claude` CLI.
    pub command: String,
}

fn claude(args: &[&str]) -> Option<std::process::Output> {
    Command::new("claude").args(args).stdin(Stdio::null()).output().ok()
}

fn quote(p: &Path) -> String {
    let s = p.display().to_string();
    if s.contains(' ') {
        format!("\"{s}\"")
    } else {
        s
    }
}

/// `claude mcp add --scope user stillsuit-<profile> -- <exe> mcp-serve <profile>`
pub fn register_args(exe: &Path, name: &str) -> Vec<String> {
    vec![
        "mcp".into(),
        "add".into(),
        "--scope".into(),
        "user".into(),
        server_name(name),
        "--".into(),
        exe.display().to_string(),
        "mcp-serve".into(),
        name.into(),
    ]
}

pub fn status(exe: &Path, name: &str) -> McpStatus {
    let node = node_version();
    let node_ok = node.as_deref().and_then(node_major).is_some_and(|m| m >= 20);
    let list = claude(&["mcp", "list"]);
    let claude_cli = list.is_some();
    let registered = list.is_some_and(|o| String::from_utf8_lossy(&o.stdout).contains(&server_name(name)));
    let args = register_args(exe, name);
    let command = std::iter::once("claude".to_string())
        .chain(args.iter().map(|a| if a.contains(' ') { quote(Path::new(a)) } else { a.clone() }))
        .collect::<Vec<_>>()
        .join(" ");
    McpStatus { node, node_ok, claude_cli, registered, command }
}

pub fn register(exe: &Path, name: &str) -> Result<String> {
    let args = register_args(exe, name);
    let out = Command::new("claude")
        .args(&args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Error::Command(format!("Claude Code CLI not found: {e}")))?;
    if out.status.success() {
        Ok(format!("registered {} in Claude Code", server_name(name)))
    } else {
        Err(Error::Command(format!("claude mcp add failed: {}", String::from_utf8_lossy(&out.stderr).trim())))
    }
}

/// Path of the running executable, for registration.
pub fn current_exe() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("stillsuit"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_has_no_secret() {
        let mut p = Profile::local_default();
        p.auth = Auth::Password;
        p.username = Some("me".into());
        let c = config_for("local", &p).unwrap();
        assert_eq!(c["defaultProfile"], "local");
        assert_eq!(c["profiles"]["local"]["host"], "127.0.0.1");
        assert_eq!(c["profiles"]["local"]["port"], 21025);
        assert_eq!(c["profiles"]["local"]["secure"], false);
        assert_eq!(c["profiles"]["local"]["password"], "${STILLSUIT_SCREEPS_SECRET}");

        let mut mmo = Profile::local_default();
        mmo.kind = crate::profile::Kind::Mmo;
        mmo.url = "https://screeps.com".into();
        mmo.shard = Some("shard3".into());
        mmo.auth = Auth::Token;
        let c = config_for("mmo", &mmo).unwrap();
        assert_eq!(c["profiles"]["mmo"]["secure"], true);
        assert!(c["profiles"]["mmo"].get("port").is_none());
        assert_eq!(c["profiles"]["mmo"]["token"], "${STILLSUIT_SCREEPS_SECRET}");
        assert_eq!(c["profiles"]["mmo"]["shardDefault"], "shard3");

        assert!(config_for("x", &Profile::local_default()).is_err(), "no login");
    }

    #[test]
    fn register_command() {
        let args = register_args(Path::new("/opt/STILLSUIT/stillsuit-app"), "mmo");
        assert_eq!(args.join(" "), "mcp add --scope user stillsuit-mmo -- /opt/STILLSUIT/stillsuit-app mcp-serve mmo");
        assert_eq!(node_major("v24.22.1"), Some(24));
    }
}
