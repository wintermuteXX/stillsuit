//! The server of a profile: checks, status, setup, start and stop, updates, snapshots.

use std::{io::IsTerminal, process::ExitCode};

use anyhow::{bail, Context, Result};
use stillsuit_core::{
    api::Api,
    doctor::{self, Level, RealSystem},
    paths,
    profile::{Profile, Profiles},
    secrets::{self, Keyring, SecretStore},
    server::{self, Compose},
};

use crate::{ago, args::ServerCmd, profiles::read_secret};

pub fn color() -> bool {
    std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none()
}

pub fn mark(level: Level) -> &'static str {
    let c = color();
    match (level, c) {
        (Level::Ok, true) => "\x1b[32m✔\x1b[0m",
        (Level::Warn, true) => "\x1b[33m!\x1b[0m",
        (Level::Fail, true) => "\x1b[31m✘\x1b[0m",
        (Level::Skip, true) => "\x1b[90m–\x1b[0m",
        (Level::Ok, false) => "ok  ",
        (Level::Warn, false) => "warn",
        (Level::Fail, false) => "FAIL",
        (Level::Skip, false) => "skip",
    }
}

pub async fn doctor_cmd(profile: Option<&str>, json: bool) -> Result<ExitCode> {
    let profiles = Profiles::load()?;
    let (name, p) = profiles.resolve(profile)?;
    let checks = doctor::run(&name, p, &Keyring, &RealSystem).await;
    let worst = doctor::worst(&checks);
    if json {
        println!("{}", serde_json::to_string_pretty(&serde_json::json!({ "profile": name, "result": worst, "checks": checks }))?);
    } else {
        println!("Profile {name} ({})\n", p.url);
        let width = checks.iter().map(|c| c.name.chars().count()).max().unwrap_or(0);
        for c in &checks {
            println!(" {} {:width$}  {}", mark(c.level), c.name, c.detail);
            if let Some(fix) = &c.fix {
                if matches!(c.level, Level::Fail | Level::Warn) {
                    let indent = if color() { 3 } else { 6 }; // space + mark + space
                    println!("{:indent$}{:width$}  → {fix}", "", "");
                }
            }
        }
        println!();
        println!(
            "{}",
            match worst {
                Level::Fail => "Some checks failed.",
                Level::Warn => "Works, with warnings.",
                _ => "All good.",
            }
        );
    }
    Ok(if worst == Level::Fail { ExitCode::FAILURE } else { ExitCode::SUCCESS })
}

pub async fn status_cmd(profile: Option<&str>) -> Result<ExitCode> {
    let profiles = Profiles::load()?;
    let (name, p) = profiles.resolve(profile)?;
    let api = Api::new(&p.url);
    let v = api.version().await.with_context(|| format!("profile {name}"))?;
    println!("{name}: {}", p.url);
    if let Some(proto) = v.protocol {
        println!("  protocol  {proto}");
    }
    if let Some(u) = v.users {
        println!("  users     {u}");
    }
    for t in api.shard_ticks().await.unwrap_or_default() {
        let shard = t.shard.as_deref().unwrap_or("(single shard)");
        let rooms = t.rooms.map(|r| format!(", {r} rooms")).unwrap_or_default();
        println!("  tick      {:.0} ms  {shard}{rooms}", t.tick_ms);
    }
    let mods: Vec<_> = v.features.iter().filter(|f| f.starts_with("screepsmod-")).cloned().collect();
    if !mods.is_empty() {
        println!("  mods      {}", mods.join(", "));
    }
    Ok(ExitCode::SUCCESS)
}

pub fn setup_cmd(force: bool, steam_key_stdin: bool) -> Result<ExitCode> {
    let dir = paths::managed_server_dir();
    let written = server::write_templates(&dir, force)?;
    if written.is_empty() {
        println!("Server files already in {} (use --force to overwrite).", dir.display());
    }
    for f in &written {
        println!("wrote {}", f.display());
    }

    match Keyring.get(secrets::STEAM_KEY)? {
        Some(_) if !steam_key_stdin => println!("Steam key: already in the keychain."),
        _ => {
            println!("Steam Web API key (https://steamcommunity.com/dev/apikey); empty to skip.");
            let key = read_secret("Steam key: ", steam_key_stdin)?;
            if key.is_empty() {
                println!("Skipped; `stillsuit server up` needs it.");
            } else if key.len() != 32 || !key.chars().all(|c| c.is_ascii_hexdigit()) {
                bail!("a Steam Web API key has 32 hex characters");
            } else {
                Keyring.set(secrets::STEAM_KEY, &key)?;
                println!("Steam key stored in the keychain.");
            }
        }
    }

    let mut profiles = Profiles::load()?;
    if !profiles.profiles.contains_key("local") {
        profiles.insert("local", Profile::local_default())?;
        profiles.save()?;
        println!("added profile local ({})", Profile::local_default().url);
    } else if !profiles.profiles["local"].is_managed() {
        println!("note: profile local uses its own compose file, not the server set up here.");
    }
    println!("\nNext: stillsuit server up, then stillsuit doctor");
    Ok(ExitCode::SUCCESS)
}

pub fn server_cmd(action: ServerCmd, profile: Option<&str>) -> Result<ExitCode> {
    let profiles = Profiles::load()?;
    let (name, p) = profiles.resolve(profile)?;
    let Some(file) = p.compose_file() else {
        bail!("profile {name} is not local; only local servers can be started here");
    };
    let compose = Compose::new(file);
    match action {
        ServerCmd::Up => {
            server::start(&name, p, &Keyring)?;
            println!("Server starting ({}). It can take a minute; check with `stillsuit doctor`.", compose.file().display());
        }
        ServerCmd::Down => {
            server::stop(&name, p)?;
            println!("Server stopped; data is kept.");
        }
        ServerCmd::Version => unreachable!("handled in main"),
        ServerCmd::Update => {
            server::update(&name, p, &Keyring, &mut |line| println!("{line}"))?;
            println!("Updated; the server is starting. Check the version with `stillsuit server version`.");
        }
        ServerCmd::Snapshot { .. } | ServerCmd::Snapshots | ServerCmd::Restore { .. } | ServerCmd::SnapshotDelete { .. } => {
            let info = stillsuit_core::snapshots::server_of(p)
                .ok_or_else(|| anyhow::anyhow!("snapshots are for STILLSUIT's own servers; profile {name} uses its own compose file"))?;
            snapshot_cmd(action, &info)?;
        }
        ServerCmd::Ps => {
            let states = compose.ps()?;
            if states.is_empty() {
                println!("No containers (server is down).");
            }
            for s in states {
                println!("{:12} {:10} {}", s.service, s.state, s.status);
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub async fn server_version(profile: Option<&str>) -> Result<ExitCode> {
    let profiles = Profiles::load()?;
    let (name, p) = profiles.resolve(profile)?;
    let installed = match stillsuit_core::api::Api::new(&p.url).version().await?.package {
        Some(v) => Some(v),
        // screepsmod-admin-utils leaves the version out of /api/version: ask the container.
        None => server::installed_version(p),
    };
    let latest = server::latest_release().await;
    match (&installed, &latest) {
        (Some(i), Ok(l)) if server::is_newer(&l.server, i) => println!("{name}: screeps {i}; {} is out (stillsuit server update)", l.server),
        (Some(i), Ok(_)) => println!("{name}: screeps {i}, up to date"),
        (Some(i), Err(e)) => println!("{name}: screeps {i} (could not check npm: {e})"),
        (None, _) => println!("{name}: the server does not report its version"),
    }
    if let Ok(l) = &latest {
        if let Some(e) = l.engine_ahead() {
            println!(
                "  engine {e} is published, but no server release has it yet (screeps {} comes with engine {}); an update brings it once one does",
                l.server,
                l.server_engine.as_deref().unwrap_or("?")
            );
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub fn snapshot_cmd(action: ServerCmd, info: &stillsuit_core::servers::ServerInfo) -> Result<()> {
    use stillsuit_core::snapshots;
    let size = |b: u64| if b >= 1 << 20 { format!("{:.1} MB", b as f64 / (1 << 20) as f64) } else { format!("{} KB", b.div_ceil(1024)) };
    match action {
        ServerCmd::Snapshot { name } => {
            let name = name.unwrap_or_else(snapshots::default_name);
            let s = snapshots::take(info, &name)?;
            println!("Snapshot {} of server {} ({}).", s.name, info.name, size(s.bytes));
        }
        ServerCmd::Snapshots => {
            let all = snapshots::list(info);
            if all.is_empty() {
                println!("Server {} has no snapshots.", info.name);
            }
            for s in &all {
                println!("{:32} {:>9}  {}", s.name, size(s.bytes), ago(s.created));
            }
            if !all.is_empty() {
                println!("{} in {}", size(all.iter().map(|s| s.bytes).sum()), snapshots::dir(info).display());
            }
        }
        ServerCmd::Restore { name } => {
            snapshots::restore(info, &name, &Keyring, std::time::Duration::from_secs(600), &mut |l| println!("{l}"))?;
            println!("Snapshot {name} is back.");
        }
        ServerCmd::SnapshotDelete { name } => {
            snapshots::delete(info, &name)?;
            println!("Snapshot {name} deleted.");
        }
        _ => unreachable!("only snapshot actions"),
    }
    Ok(())
}
