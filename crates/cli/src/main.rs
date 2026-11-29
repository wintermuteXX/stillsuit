//! `stillsuit`: command line front end of the STILLSUIT core.

use std::{io::IsTerminal, path::PathBuf, process::ExitCode};

use anyhow::{bail, Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};
use stillsuit_core::{
    api::Api,
    doctor::{self, Level, RealSystem},
    paths,
    profile::{Auth, Kind, Profile, Profiles},
    secrets::{self, Keyring, SecretStore},
    server::{self, Compose},
};

#[derive(Parser)]
#[command(name = "stillsuit", version, about = "Screeps telemetry, insights, logs, launcher, spectator and testing")]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Check everything a profile needs, with a fix for each problem
    Doctor {
        #[arg(short, long)]
        profile: Option<String>,
        /// Print the checks as JSON
        #[arg(long)]
        json: bool,
    },
    /// Show server status: version, users, tick rate
    Status {
        #[arg(short, long)]
        profile: Option<String>,
    },
    /// Set up the local private server (compose file, config, Steam key)
    Setup {
        /// Overwrite existing server files
        #[arg(long)]
        force: bool,
        /// Read the Steam key from stdin instead of prompting
        #[arg(long)]
        steam_key_stdin: bool,
    },
    /// Start, stop or inspect the local private server
    Server {
        #[command(subcommand)]
        action: ServerCmd,
        #[arg(short, long, global = true)]
        profile: Option<String>,
    },
    /// Manage server profiles
    Profile {
        #[command(subcommand)]
        action: ProfileCmd,
    },
}

#[derive(Subcommand)]
enum ServerCmd {
    /// Start the server in the background
    Up,
    /// Stop the server (data is kept)
    Down,
    /// Show the containers
    Ps,
}

#[derive(Subcommand)]
enum ProfileCmd {
    /// List profiles
    List,
    /// Show one profile
    Show { name: Option<String> },
    /// Add or replace a profile
    Add(AddArgs),
    /// Remove a profile and its stored secret
    Remove { name: String },
    /// Make a profile the default
    Default { name: String },
    /// Store the password or token in the keychain, after checking it with the server
    Login {
        name: Option<String>,
        /// Read the secret from stdin instead of prompting
        #[arg(long)]
        stdin: bool,
    },
    /// Delete the stored password or token
    Logout { name: Option<String> },
}

#[derive(Clone, Copy, ValueEnum)]
enum KindArg {
    Local,
    Private,
    Mmo,
}

#[derive(Clone, Copy, ValueEnum)]
enum AuthArg {
    None,
    Password,
    Token,
}

#[derive(Args)]
struct AddArgs {
    name: String,
    #[arg(long, value_enum)]
    kind: KindArg,
    #[arg(long)]
    url: String,
    #[arg(long)]
    shard: Option<String>,
    #[arg(long, default_value = "default")]
    branch: String,
    #[arg(long, value_enum, default_value = "none")]
    auth: AuthArg,
    #[arg(long)]
    username: Option<String>,
    /// Local only: use an existing docker-compose.yml instead of the one from `stillsuit setup`
    #[arg(long)]
    compose_file: Option<PathBuf>,
}

#[tokio::main]
async fn main() -> ExitCode {
    match run(Cli::parse()).await {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}

async fn run(cli: Cli) -> Result<ExitCode> {
    match cli.command {
        Cmd::Doctor { profile, json } => doctor_cmd(profile.as_deref(), json).await,
        Cmd::Status { profile } => status_cmd(profile.as_deref()).await,
        Cmd::Setup { force, steam_key_stdin } => setup_cmd(force, steam_key_stdin),
        Cmd::Server { action, profile } => server_cmd(action, profile.as_deref()),
        Cmd::Profile { action } => profile_cmd(action).await,
    }
}

fn color() -> bool {
    std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none()
}

fn mark(level: Level) -> &'static str {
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

async fn doctor_cmd(profile: Option<&str>, json: bool) -> Result<ExitCode> {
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

async fn status_cmd(profile: Option<&str>) -> Result<ExitCode> {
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

fn read_secret(prompt: &str, from_stdin: bool) -> Result<String> {
    let s = if from_stdin || !std::io::stdin().is_terminal() {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        line
    } else {
        rpassword::prompt_password(prompt)?
    };
    Ok(s.trim().to_string())
}

fn setup_cmd(force: bool, steam_key_stdin: bool) -> Result<ExitCode> {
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

fn server_cmd(action: ServerCmd, profile: Option<&str>) -> Result<ExitCode> {
    let profiles = Profiles::load()?;
    let (name, p) = profiles.resolve(profile)?;
    let Some(file) = p.compose_file() else {
        bail!("profile {name} is not local; only local servers can be started here");
    };
    let compose = Compose::new(file);
    match action {
        ServerCmd::Up => {
            let key = if p.is_managed() {
                let key = Keyring.get(secrets::STEAM_KEY)?;
                if key.is_none() {
                    bail!("no Steam key in the keychain; run `stillsuit setup`");
                }
                key
            } else {
                None // an external compose setup brings its own (.env)
            };
            compose.up(key.as_deref())?;
            println!("Server starting ({}). It can take a minute; check with `stillsuit doctor`.", compose.file().display());
        }
        ServerCmd::Down => {
            compose.down()?;
            println!("Server stopped; data is kept.");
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

async fn profile_cmd(action: ProfileCmd) -> Result<ExitCode> {
    let mut profiles = Profiles::load()?;
    match action {
        ProfileCmd::List => {
            for (name, p) in &profiles.profiles {
                let star = if profiles.default.as_deref() == Some(name) { "*" } else { " " };
                let shard = p.shard.as_deref().map(|s| format!(" {s}")).unwrap_or_default();
                println!("{star} {name:16} {:8} {}{shard}", format!("{:?}", p.kind).to_lowercase(), p.url);
            }
        }
        ProfileCmd::Show { name } => {
            let (name, p) = profiles.resolve(name.as_deref())?;
            println!("[{name}]");
            print!("{}", toml_string(p)?);
            if let Some(f) = p.compose_file() {
                println!("# compose file in use: {}", f.display());
            }
        }
        ProfileCmd::Add(a) => {
            let p = Profile {
                kind: match a.kind {
                    KindArg::Local => Kind::Local,
                    KindArg::Private => Kind::Private,
                    KindArg::Mmo => Kind::Mmo,
                },
                url: a.url.trim_end_matches('/').to_string(),
                shard: a.shard,
                branch: a.branch,
                auth: match a.auth {
                    AuthArg::None => Auth::None,
                    AuthArg::Password => Auth::Password,
                    AuthArg::Token => Auth::Token,
                },
                username: a.username,
                compose_file: a.compose_file.map(|f| f.canonicalize().unwrap_or(f)),
            };
            profiles.insert(&a.name, p)?;
            profiles.save()?;
            println!("saved profile {} in {}", a.name, Profiles::path().display());
        }
        ProfileCmd::Remove { name } => {
            let p = profiles.remove(&name)?;
            for what in ["password", "token"] {
                Keyring.delete(&secrets::profile_key(&name, what))?;
            }
            profiles.save()?;
            println!("removed profile {name} ({})", p.url);
        }
        ProfileCmd::Default { name } => {
            profiles.resolve(Some(&name))?;
            profiles.default = Some(name.clone());
            profiles.save()?;
            println!("default profile: {name}");
        }
        ProfileCmd::Login { name, stdin } => {
            let (name, p) = profiles.resolve(name.as_deref())?;
            let api = Api::new(&p.url);
            match p.auth {
                Auth::None => bail!("profile {name} has auth = none; add it again with --auth password or --auth token"),
                Auth::Password => {
                    let user = p.username.clone().unwrap_or_default();
                    let pw = read_secret(&format!("password for {user} on {}: ", p.url), stdin)?;
                    api.signin(&user, &pw).await.context("login failed")?;
                    Keyring.set(&secrets::profile_key(&name, "password"), &pw)?;
                    println!("signed in as {user}; password stored in the keychain");
                }
                Auth::Token => {
                    let token = read_secret(&format!("API token for {}: ", p.url), stdin)?;
                    let user = api.whoami(&token).await.context("token rejected")?;
                    Keyring.set(&secrets::profile_key(&name, "token"), &token)?;
                    println!("token of {user} stored in the keychain");
                }
            }
        }
        ProfileCmd::Logout { name } => {
            let (name, _) = profiles.resolve(name.as_deref())?;
            for what in ["password", "token"] {
                Keyring.delete(&secrets::profile_key(&name, what))?;
            }
            println!("removed stored secrets of {name}");
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn toml_string(p: &Profile) -> Result<String> {
    // Reuse the on-disk format so `show` prints exactly what is stored.
    let mut one = Profiles::default();
    one.profiles.insert("x".into(), p.clone());
    let text = toml::to_string_pretty(&one)?;
    Ok(text.split_once("[profiles.x]\n").map(|(_, r)| r.to_string()).unwrap_or(text))
}
