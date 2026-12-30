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
    announce, benchmark, bots, monitor, rules, scenario, settings_io,
    session::Session,
    voice,
    socket::{self, SocketEvent},
};

/// "5 min ago" style age of a unix timestamp.
fn ago(at: u64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(at);
    let s = now.saturating_sub(at);
    match s {
        0..=59 => format!("{s} s ago"),
        60..=3599 => format!("{} min ago", s / 60),
        3600..=86399 => format!("{} h ago", s / 3600),
        _ => format!("{} days ago", s / 86400),
    }
}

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
    /// Follow the live console; with an expression, run it and print the result
    Console {
        expression: Option<String>,
        #[arg(short, long)]
        profile: Option<String>,
        /// Stop after this many seconds
        #[arg(long)]
        seconds: Option<u64>,
    },
    /// Watch a profile live: console, bot events, room events; speak what the voice rules select
    Watch {
        #[arg(short, long)]
        profile: Option<String>,
        /// Print only, do not speak
        #[arg(long)]
        silent: bool,
        /// Stop after this many seconds
        #[arg(long)]
        seconds: Option<u64>,
        /// Seconds between room polls
        #[arg(long, default_value_t = 30)]
        room_poll: u64,
    },
    /// Voice output: test the configured voice
    Voice {
        #[command(subcommand)]
        action: VoiceCmd,
    },
    /// Voice rules: create an editable copy or check them
    Rules {
        #[command(subcommand)]
        action: RulesCmd,
    },
    /// Settings to another computer: export them into one file, or import such a file (no logins in it)
    Settings {
        #[command(subcommand)]
        action: SettingsCmd,
    },
    /// Test scenarios on a local server: list, run, show reports, compare runs
    Scenario {
        #[command(subcommand)]
        action: ScenarioCmd,
    },
    /// Results of scenarios, benchmarks and duels: the bots (ranked over all duels) and tests with results, one bot over its versions
    /// (--bot), or one test's board and history (--test)
    Results {
        /// mine:<name> or bot:<id>: every test it ran, over its newest versions
        #[arg(short, long, conflicts_with = "test")]
        bot: Option<String>,
        /// A scenario or benchmark name: bots and versions ranked, and the history
        #[arg(short, long)]
        test: Option<String>,
    },
    /// Open-source bots: list the catalogue, fetch (and build) one, remove one
    Bots {
        #[command(subcommand)]
        action: BotsCmd,
    },
    /// Your own bots (a code folder and build command): list, add, remove
    Mybot {
        #[command(subcommand)]
        action: MybotCmd,
    },
    /// Upload a bot (mine:<name> or bot:<id>) to a profile's branch; without --bot, the bot the profile suggests
    Deploy {
        /// List what went up to the profile before, newest first
        #[arg(long, conflicts_with_all = ["bot", "back"])]
        history: bool,
        /// Upload an earlier deploy again, by its number in --history (1 is the newest)
        #[arg(long, value_name = "N", conflicts_with = "bot")]
        back: Option<usize>,
        #[arg(short, long)]
        profile: Option<String>,
        #[arg(short, long)]
        bot: Option<String>,
        /// Do it without asking (the code in the profile's branch is replaced)
        #[arg(long)]
        yes: bool,
    },
    /// The benchmark server (where benchmarks and duels run: scenarios with place = "bench"): start or stop it
    Bench {
        #[command(subcommand)]
        action: BenchCmd,
    },
    /// Follow one room over the websocket and print what changes each tick (for debugging)
    Room {
        room: String,
        #[arg(short, long)]
        profile: Option<String>,
        #[arg(long, default_value_t = 10)]
        seconds: u64,
        /// Print each frame as received (one JSON line each) instead of a summary
        #[arg(long)]
        dump: bool,
    },
    /// Signed-in request to the server API, printed as JSON (for debugging)
    Api {
        /// Path, e.g. /api/auth/me
        path: String,
        /// Send a POST with this JSON body instead of a GET
        #[arg(long)]
        post: Option<String>,
        #[arg(short, long)]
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
    /// Show the server's version and whether a newer one is out (npm)
    Version,
    /// Update the server STILLSUIT runs: newest launcher image, server package and mods (data is kept)
    Update,
    /// Take a snapshot of the world (STILLSUIT's servers; the server may run). Default name: the time now
    Snapshot { name: Option<String> },
    /// List the world's snapshots and the disk they take
    Snapshots,
    /// Put a snapshot back (a running server is stopped and started again)
    Restore { name: String },
    /// Delete a snapshot
    SnapshotDelete { name: String },
}

#[derive(Subcommand)]
enum BotsCmd {
    /// The catalogue and what is fetched
    List,
    /// Fetch a bot from its source (Git bots are built in a throwaway container)
    Get { id: String },
    /// Remove a fetched bot
    Remove { id: String },
    /// Add a bot to the catalogue: a folder path, an npm package page (or npm:<name>), a GitHub repository or a
    /// .tar.gz URL. Writes <config>/bots/<id>.toml, which can be edited afterwards.
    Add {
        source: String,
        /// The id to use instead of the suggested one
        #[arg(long)]
        id: Option<String>,
    },
    /// Remove a bot you added from the catalogue (and its fetched code)
    Forget { id: String },
}

#[derive(Subcommand)]
enum MybotCmd {
    /// Your bots
    List,
    /// Add or change a bot
    Add {
        name: String,
        /// Folder with the built code (main.js and other modules)
        dir: PathBuf,
        /// Command run before each upload, in the folder's repository root (e.g. "npm run build")
        #[arg(long)]
        build: Option<String>,
    },
    /// Remove a bot (its folder stays)
    Remove { name: String },
}

#[derive(Subcommand)]
enum BenchCmd {
    /// Start the benchmark server
    Up,
    /// Stop the benchmark server
    Down,
}

#[derive(Subcommand)]
enum ScenarioCmd {
    /// List scenario files (config folder and ./scenarios)
    List,
    /// The worldwide speedrun ranking on speedrun.com (ticks to RCL 5 in W7N3)
    World,
    /// Copy the example scenarios into the config folder
    Init,
    /// Run a scenario (file path or name) against a local profile
    Run {
        scenario: String,
        #[arg(short, long)]
        profile: Option<String>,
        /// What plays: mine:<name> or bot:<id>; default: the bot the profile suggests
        #[arg(short, long)]
        bot: Option<String>,
        /// A duel's second bot (B): mine:<name> or bot:<id>
        #[arg(long)]
        opponent: Option<String>,
        /// Snapshot the world before the run and put it back afterwards (default: as the scenario says)
        #[arg(long, conflicts_with = "keep_world")]
        restore: bool,
        /// Keep the run's changes to the world, even when the scenario says `restore = true`
        #[arg(long)]
        keep_world: bool,
        /// Benchmarks: another speedrun mod than the one the scenario names, e.g. screepsmod-server-speedrun
        #[arg(long)]
        speedrun_mod: Option<String>,
        /// A speedrun: the room level to run to (2 to 8)
        #[arg(long)]
        goal: Option<u8>,
        /// An answer to what the scenario asks, e.g. --set raid='Memory.raid = "$free_room_near_me"'
        #[arg(long = "set", value_name = "NAME=VALUE")]
        set: Vec<String>,
    },
    /// Show the last report of a scenario
    Report {
        scenario: String,
        /// Only the runs this bot played (mine:<name> or bot:<id>)
        #[arg(short, long)]
        bot: Option<String>,
    },
    /// Compare the last two runs of a scenario side by side
    Compare {
        scenario: String,
        /// Only the runs this bot played (mine:<name> or bot:<id>): its versions side by side
        #[arg(short, long)]
        bot: Option<String>,
    },
}

#[derive(Subcommand)]
enum VoiceCmd {
    /// Speak a test sentence with the voice settings of a profile's rules
    Test {
        text: Option<String>,
        #[arg(short, long)]
        profile: Option<String>,
        /// Write a WAV file with espeak-ng instead of speaking
        #[arg(long)]
        wav: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum SettingsCmd {
    /// Write the settings into a file (default: stillsuit-settings-<date>.json here)
    Export { file: Option<std::path::PathBuf> },
    /// Show what importing a settings file would change; with --yes, import it (replaced files are backed up)
    Import {
        file: std::path::PathBuf,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
enum RulesCmd {
    /// Copy the default rules to the config folder for editing (all profiles, or one with --profile)
    Init {
        #[arg(short, long)]
        profile: Option<String>,
        #[arg(long)]
        force: bool,
    },
    /// Load and check the rules a profile uses
    Check {
        #[arg(short, long)]
        profile: Option<String>,
    },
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
    /// The bot (stillsuit mybot) suggested for deploy to this profile
    #[arg(long)]
    bot: Option<String>,
    /// A code folder to make a bot of (named after its repository) and suggest for this profile
    #[arg(long)]
    code_dir: Option<PathBuf>,
    /// Build command for --code-dir
    #[arg(long)]
    build_command: Option<String>,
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
        Cmd::Server { action: ServerCmd::Version, profile } => server_version(profile.as_deref()).await,
        Cmd::Server { action, profile } => server_cmd(action, profile.as_deref()),
        Cmd::Profile { action } => profile_cmd(action).await,
        Cmd::Console { expression, profile, seconds } => {
            let profiles = Profiles::load()?;
            let (name, p) = profiles.resolve(profile.as_deref())?;
            let session = Session::open(&name, p, &Keyring).await?;
            let me = session.me().await?;
            let mut stream = socket::connect(&p.url, &session.token().await?, &me.id).await?;
            // Without an end: a hundred years (u64::MAX overflows the clock).
            let wait = seconds.unwrap_or(if expression.is_some() { 10 } else { 100 * 365 * 24 * 3600 });
            let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(wait);
            let mut sent = false;
            loop {
                let ev = match tokio::time::timeout_at(deadline, stream.events.recv()).await {
                    Ok(Some(ev)) => ev,
                    Ok(None) | Err(_) => break,
                };
                match ev {
                    SocketEvent::Connected => {
                        eprintln!("connected to {} as {}", p.url, me.username);
                        if let Some(e) = &expression {
                            session.console(e).await?;
                            sent = true;
                        }
                    }
                    SocketEvent::Log { lines, .. } if expression.is_none() => lines.iter().for_each(|l| println!("{l}")),
                    SocketEvent::Result { lines, .. } => {
                        lines.iter().for_each(|l| println!("{l}"));
                        if sent {
                            break;
                        }
                    }
                    SocketEvent::Error { message, .. } => eprintln!("error: {message}"),
                    SocketEvent::Disconnected { reason } => bail!("disconnected: {reason}"),
                    _ => {}
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Watch { profile, silent, seconds, room_poll } => watch_cmd(profile.as_deref(), silent, seconds, room_poll).await,
        Cmd::Voice { action: VoiceCmd::Test { text, profile, wav } } => {
            let profiles = Profiles::load()?;
            let (name, _) = profiles.resolve(profile.as_deref())?;
            let (rules, from) = rules::load(&name)?;
            let text = text.unwrap_or_else(|| "STILLSUIT voice test. Attack in W7N7.".into());
            match wav {
                Some(path) => {
                    voice::speak_to_wav(&rules.voice, &text, &path)?;
                    println!("wrote {}", path.display());
                }
                None => {
                    let backend = voice::resolve(rules.voice.backend);
                    println!("speaking with {backend:?} (settings from {from})");
                    voice::speak(&rules.voice, &text)?;
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Settings { action: SettingsCmd::Export { file } } => {
            let file = file.unwrap_or_else(|| settings_io::file_name().into());
            if file.exists() {
                bail!("{} exists; name another file", file.display());
            }
            let b = settings_io::export(Default::default())?;
            std::fs::write(&file, serde_json::to_string_pretty(&b)?)?;
            println!("wrote {} ({} files). Logins are not in it: on another computer, `stillsuit profile login` each profile once.", file.display(), b.files.len());
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Settings { action: SettingsCmd::Import { file, yes } } => {
            let b = settings_io::parse(&std::fs::read_to_string(&file)?)?;
            println!("from STILLSUIT {}, written {}", b.app_version, b.created);
            let changes = settings_io::preview(&b);
            for c in &changes {
                let what = match c.state {
                    "new" => "new",
                    "changed" => "replaces this computer's",
                    _ => "the same",
                };
                println!("  {:<32} {what}", c.path);
            }
            let only: Vec<String> = changes.iter().filter(|c| c.state != "same").map(|c| c.path.clone()).collect();
            if only.is_empty() {
                println!("nothing to import");
            } else if !yes {
                println!("nothing written; run again with --yes to import {} file(s)", only.len());
            } else {
                match settings_io::apply(&b, &only)? {
                    Some(dir) => println!("imported {} file(s); the replaced ones are in {}", only.len(), dir.display()),
                    None => println!("imported {} file(s)", only.len()),
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Rules { action: RulesCmd::Init { profile, force } } => {
            let dir = paths::config_dir();
            let path = match &profile {
                Some(p) => dir.join("rules").join(format!("{p}.toml")),
                None => dir.join("rules.toml"),
            };
            if path.exists() && !force {
                bail!("{} exists (use --force to overwrite)", path.display());
            }
            std::fs::create_dir_all(path.parent().unwrap())?;
            std::fs::write(&path, rules::DEFAULT_RULES)?;
            println!("wrote {}; edit it, then check with `stillsuit rules check`", path.display());
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Rules { action: RulesCmd::Check { profile } } => {
            let profiles = Profiles::load()?;
            let (name, _) = profiles.resolve(profile.as_deref())?;
            let (file, from) = rules::load(&name)?;
            rules::Engine::new(&file)?;
            println!("rules for {name}: {from}");
            println!("voice: {:?} -> {:?}{}", file.voice.backend, voice::resolve(file.voice.backend), file.voice.voice.as_deref().map(|v| format!(", voice {v}")).unwrap_or_default());
            if let Some(q) = &file.quiet_hours {
                println!("quiet hours: {q}");
            }
            for r in &file.rules {
                let on = match (&r.event, &r.pattern) {
                    (Some(e), Some(p)) => format!("event {e} + /{p}/"),
                    (Some(e), None) => format!("event {e}"),
                    (None, Some(p)) => format!("/{p}/"),
                    (None, None) => unreachable!("checked"),
                };
                println!("  {:14} p{} {:28} \"{}\"{}", r.name, r.priority, on, r.say, if r.urgent { " (urgent)" } else { "" });
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Scenario { action } => scenario_cmd(action).await,
        Cmd::Results { bot, test } => results_cmd(bot, test),
        Cmd::Bots { action } => bots_cmd(action).await,
        Cmd::Bench { action } => bench_cmd(action).await,
        Cmd::Mybot { action } => mybot_cmd(action),
        Cmd::Deploy { profile, bot, yes, history, back } => {
            use stillsuit_core::mybots::{self, BotRef};
            stillsuit_core::mybots::adopt_from_profiles();
            let profiles = Profiles::load()?;
            let (name, p) = profiles.resolve(profile.as_deref())?;
            let past = stillsuit_core::deploy::history(&name);
            if history {
                if past.is_empty() {
                    println!("nothing was deployed to {name} yet");
                }
                for (i, d) in past.iter().enumerate() {
                    let r = &d.record;
                    let back = r.back_to.map(|t| format!(", back to the one of {}", ago(t))).unwrap_or_default();
                    let subject = r.git.as_ref().map(|g| format!("  {}", g.subject)).unwrap_or_default();
                    println!("{:3}  {:14} {}  branch {}{back}{}{subject}", i + 1, ago(r.at), r.bot.as_deref().unwrap_or("?"), r.branch, if d.kept { "" } else { "  (code no longer kept)" });
                }
                return Ok(ExitCode::SUCCESS);
            }
            let confirmed = |what: &str| -> Result<bool> {
                eprint!("replace the code in branch {} on {name} ({}) with {what}? [y/N] ", p.branch, p.url);
                let mut answer = String::new();
                std::io::stdin().read_line(&mut answer)?;
                Ok(matches!(answer.trim(), "y" | "Y" | "yes"))
            };
            if let Some(n) = back {
                let d = n.checked_sub(1).and_then(|i| past.get(i)).ok_or_else(|| anyhow::anyhow!("no deploy {n} to {name} (see --history)"))?;
                let what = format!("{} of {}", d.record.bot.as_deref().unwrap_or("the code"), ago(d.record.at));
                if !yes && !confirmed(&what)? {
                    println!("not deployed");
                    return Ok(ExitCode::FAILURE);
                }
                let session = stillsuit_core::session::Session::open(&name, p, &Keyring).await?;
                let r = stillsuit_core::deploy::back(&name, p, &session, d.record.at, |l| println!("  {l}")).await?;
                println!("deployed {what} to {name}, branch {}", r.branch);
                return Ok(ExitCode::SUCCESS);
            }
            let bot = match bot {
                Some(b) => BotRef::parse(&b)?,
                None => BotRef::Mine(p.bot.clone().ok_or_else(|| anyhow::anyhow!("profile {name} suggests no bot; pass --bot mine:<name> or bot:<id>"))?),
            };
            if !yes && !confirmed(&bot.key())? {
                println!("not deployed");
                return Ok(ExitCode::FAILURE);
            }
            let session = stillsuit_core::session::Session::open(&name, p, &Keyring).await?;
            let code = mybots::code(&bot, &mut |l| println!("  {l}")).await?;
            let r = stillsuit_core::deploy::deploy(&name, p, &session, &code, |l| println!("  {l}")).await?;
            println!("deployed {} {} to {name}, branch {}", code.label, code.version, r.branch);
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Room { room, profile, seconds, dump } => {
            let profiles = Profiles::load()?;
            let (name, p) = profiles.resolve(profile.as_deref())?;
            let session = Session::open(&name, p, &Keyring).await?;
            let mut stream = socket::connect_rooms(&p.url, &session.token().await?, p.shard.as_deref()).await?;
            stream.watch(&room).await?;
            let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(seconds);
            while let Ok(Some(frame)) = tokio::time::timeout_at(deadline, stream.frames.recv()).await {
                match frame {
                    socket::RoomFrame::Data { room, data } if dump => {
                        println!("{}", serde_json::json!({ "room": room, "data": data }));
                    }
                    socket::RoomFrame::Data { room, data } => {
                        let objects = data["objects"].as_object();
                        let n = objects.map(|o| o.len()).unwrap_or(0);
                        let removed = objects.map(|o| o.values().filter(|v| v.is_null()).count()).unwrap_or(0);
                        let sample = objects
                            .and_then(|o| o.iter().find(|(_, v)| !v.is_null()))
                            .map(|(k, v)| format!("{k}: {}", v.to_string().chars().take(160).collect::<String>()))
                            .unwrap_or_default();
                        let keys: Vec<_> = data.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
                        println!("{room} t={} objects={n} removed={removed} keys={keys:?}\n    {sample}", data["gameTime"]);
                    }
                    socket::RoomFrame::Disconnected { reason } => bail!("disconnected: {reason}"),
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Api { path, post, profile } => {
            if !path.starts_with("/api/") {
                bail!("path must start with /api/");
            }
            let profiles = Profiles::load()?;
            let (name, p) = profiles.resolve(profile.as_deref())?;
            let session = Session::open(&name, p, &Keyring).await?;
            let answer = match post {
                Some(body) => {
                    let body: serde_json::Value = serde_json::from_str(&body).context("--post is not valid JSON")?;
                    session.post(&path, &body).await?
                }
                None => session.get(&path).await?,
            };
            println!("{}", serde_json::to_string_pretty(&answer)?);
            // What the server said about this endpoint's limit, if anything (stderr, so the JSON stays clean).
            let endpoint = stillsuit_core::ratelimit::endpoint_of(&path);
            for l in stillsuit_core::ratelimit::snapshot().0.into_iter().filter(|l| l.endpoint == endpoint) {
                eprintln!("limit {}: {:?} of {:?} left, resets {:?}", l.endpoint, l.remaining, l.limit, l.reset);
            }
            Ok(ExitCode::SUCCESS)
        }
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

async fn server_version(profile: Option<&str>) -> Result<ExitCode> {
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
                shard_colors: Default::default(),
                branch: a.branch,
                auth: match a.auth {
                    AuthArg::None => Auth::None,
                    AuthArg::Password => Auth::Password,
                    AuthArg::Token => Auth::Token,
                },
                username: a.username,
                compose_file: a.compose_file.map(|f| f.canonicalize().unwrap_or(f)),
                server: None,
                bot: a.bot,
                code_dir: a.code_dir.map(|f| f.canonicalize().unwrap_or(f)),
                build_command: a.build_command,
            };
            profiles.insert(&a.name, p)?;
            profiles.save()?;
            stillsuit_core::mybots::adopt_from_profiles();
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

async fn watch_cmd(profile: Option<&str>, silent: bool, seconds: Option<u64>, room_poll: u64) -> Result<ExitCode> {
    let profiles = Profiles::load()?;
    let (name, p) = profiles.resolve(profile)?;
    let (mut file, from) = rules::load(&name)?;
    if silent {
        file.voice.backend = rules::Backend::None;
    }
    let engine = rules::Engine::new(&file)?;
    eprintln!("watching {name} ({}); rules: {from}; voice: {:?}", p.url, voice::resolve(file.voice.backend));
    let speaker = voice::Speaker::new(file.voice.clone(), |e| eprintln!("voice: {e}"));
    let (tx, rx) = tokio::sync::mpsc::channel(256);
    let monitor = tokio::spawn(monitor::run(
        name.clone(),
        p.clone(),
        std::sync::Arc::new(Keyring),
        tx,
        std::time::Duration::from_secs(room_poll.max(5)),
    ));
    let announcer = announce::run(rx, engine, speaker, |n| match n {
        announce::Notice::Event { event, matched } => {
            let room = event.room.as_deref().map(|r| format!(" [{r}]")).unwrap_or_default();
            let mark = if matched > 0 { "*" } else { " " };
            println!("{mark} {:7} {:12}{room} {}", format!("{:?}", event.source).to_lowercase(), event.kind, event.text);
        }
        announce::Notice::Utterance { utterance: u } => match &u.suppressed {
            None => println!("  >> say: {}", u.text),
            Some(why) => println!("  -- not said ({why}): {}", u.text),
        },
    });
    match seconds {
        Some(s) => {
            let _ = tokio::time::timeout(std::time::Duration::from_secs(s), announcer).await;
            // let the last message finish speaking
            tokio::time::sleep(std::time::Duration::from_secs(if silent { 0 } else { 3 })).await;
        }
        None => announcer.await,
    }
    monitor.abort();
    Ok(ExitCode::SUCCESS)
}

fn mybot_cmd(action: MybotCmd) -> Result<ExitCode> {
    use stillsuit_core::mybots::{self, MyBot};
    match action {
        MybotCmd::List => {
            let all = mybots::load()?;
            if all.is_empty() {
                println!("no bots yet; stillsuit mybot add <name> <folder> [--build \"npm run build\"]");
            }
            for b in all {
                println!("{:16} {}{}", b.name, b.dir.display(), b.build.map(|c| format!("  (build: {c})")).unwrap_or_default());
            }
        }
        MybotCmd::Add { name, dir, build } => {
            let dir = dir.canonicalize().unwrap_or(dir);
            let original = mybots::get(&name).map(|b| b.name);
            mybots::save(original.as_deref(), MyBot { name: name.clone(), dir, build })?;
            println!("saved bot {name} in {}", mybots::path().display());
        }
        MybotCmd::Remove { name } => {
            mybots::remove(&name)?;
            println!("removed bot {name} (its folder is untouched)");
        }
    }
    Ok(ExitCode::SUCCESS)
}

async fn bots_cmd(action: BotsCmd) -> Result<ExitCode> {
    match action {
        BotsCmd::List => {
            for b in bots::catalogue() {
                let inst = bots::installed(&b.id).map(|i| format!("fetched {} ({} modules, {} KB)", i.version, i.modules, i.bytes / 1024)).unwrap_or_else(|| "not fetched".into());
                let kind = match &b.source {
                    bots::Source::Npm { .. } => "npm",
                    bots::Source::Git { .. } => "git",
                    bots::Source::Archive { .. } => "tgz",
                    bots::Source::Local { .. } => "dir",
                };
                println!("{:10} {:10} {:4} {:9} {}{}\n{:10} {}", b.id, b.name, kind, b.license, inst, if b.copyleft() { "  (copyleft)" } else { "" }, "", b.about);
            }
        }
        BotsCmd::Get { id } => {
            let entry = bots::find(&id)?;
            let by = if entry.author.is_empty() { String::new() } else { format!(" by {}", entry.author) };
            let at = if entry.homepage.is_empty() { String::new() } else { format!(" from {}", entry.homepage) };
            println!("{}{by} ({}){at}", entry.name, entry.license);
            if entry.copyleft() {
                println!("note: {} requires sharing the source of changed versions you pass on", entry.license);
            }
            let i = bots::fetch(&entry, |l| println!("  {l}")).await?;
            println!("fetched {} {}", i.id, i.version);
        }
        BotsCmd::Remove { id } => {
            bots::remove(&id)?;
            println!("removed {id}");
        }
        BotsCmd::Add { source, id } => {
            let mut e = bots::detect(&source).await?;
            if let Some(id) = id {
                e.id = id;
            }
            let p = bots::save_user(&e)?;
            println!("added {} ({}, {}) as {}\n  {}", e.name, e.license, e.version(), e.id, p.display());
            if e.needs_docker() {
                println!("  it is built in a Docker container when fetched; check the build line in the file");
            }
            println!("fetch it with: stillsuit bots get {}", e.id);
        }
        BotsCmd::Forget { id } => {
            if !bots::user_ids().contains(&id) {
                return Err(stillsuit_core::Error::Command(format!("{id} is not a bot you added")).into());
            }
            bots::remove_user(&id)?;
            println!("removed {id} from the catalogue");
        }
    }
    Ok(ExitCode::SUCCESS)
}

async fn bench_cmd(action: BenchCmd) -> Result<ExitCode> {
    match action {
        BenchCmd::Up => {
            benchmark::ensure_running(&Keyring, None, |l| println!("{l}")).await?;
            println!("benchmark server up at {}", benchmark::bench_url());
        }
        BenchCmd::Down => {
            benchmark::stop_server()?;
            println!("benchmark server stopped");
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn scenario_dirs() -> Vec<PathBuf> {
    vec![PathBuf::from("scenarios")]
}

/// A path, or the name of a scenario in the known folders.
fn find_scenario(arg: &str) -> Result<PathBuf> {
    let p = PathBuf::from(arg);
    if p.is_file() {
        return Ok(p);
    }
    scenario::list(&scenario_dirs())
        .into_iter()
        .find(|l| l.scenario.as_ref().map(|s| s.name == arg).unwrap_or(false) || l.path.file_stem().is_some_and(|f| f == arg))
        .map(|l| l.path)
        .ok_or_else(|| anyhow::anyhow!("no scenario {arg:?} (try `stillsuit scenario list`)"))
}

fn value_text(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn snapshot_cmd(action: ServerCmd, info: &stillsuit_core::servers::ServerInfo) -> Result<()> {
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

fn results_cmd(bot: Option<String>, test: Option<String>) -> Result<ExitCode> {
    use stillsuit_core::results;
    let extra = scenario_dirs();
    let ticks = |v: Option<f64>| v.map(num).unwrap_or_default();
    if let Some(b) = bot {
        let key = stillsuit_core::mybots::BotRef::parse(&b)?.key();
        let m = results::matrix(&results::all(&extra), &key, 6);
        if m.rows.is_empty() {
            println!("No results for {key}.");
            return Ok(ExitCode::SUCCESS);
        }
        println!("{} ({key})", m.label);
        print!("{:28}", "");
        for v in &m.versions {
            print!(" {v:>14}");
        }
        println!();
        for r in &m.rows {
            print!("{:28}", format!("{} ({:?})", r.test, r.kind).to_lowercase());
            for c in &r.cells {
                let text = match c {
                    None => "—".to_string(),
                    Some(c) => {
                        let rate = if c.runs == 1 { (if c.passed == 1 { "PASS" } else { "FAIL" }).to_string() } else { format!("{}/{}", c.passed, c.runs) };
                        c.best.map(|b| format!("{rate} {}", num(b))).unwrap_or(rate)
                    }
                };
                print!(" {text:>14}");
            }
            println!();
        }
    } else if let Some(name) = test {
        let found = results::tests(&extra).into_iter().find(|t| t.name == name).ok_or_else(|| anyhow::anyhow!("no scenario {name}"))?;
        let b = results::board(results::of_test(&found.name));
        println!("{} ({:?}): {}", found.name, found.kind, found.about);
        let levels = results::levels(&scenario::load_reports(&found.name));
        if !levels.is_empty() {
            println!("ticks to each room level:");
            println!("     {:20} {:12} {}", "", "", (2..=8).map(|r| format!("{:>9}", format!("RCL {r}"))).collect::<String>());
            for (i, r) in levels.iter().enumerate() {
                let cells = (2..=8).map(|rcl| format!("{:>9}", r.levels.iter().find(|l| l.rcl == rcl).map(|l| l.tick.to_string()).unwrap_or("—".into()))).collect::<String>();
                println!("{:>3}. {:20} {:12} {cells}", i + 1, r.label, r.version);
            }
            println!();
        }
        for (i, r) in b.rows.iter().enumerate() {
            println!("{:>3}. {:20} {:12} {:>3}/{:<3} {:>12}  {}", i + 1, r.label, r.version, r.passed, r.runs, ticks(r.best), ago(r.last.date));
        }
        if !b.history.is_empty() {
            println!("\nhistory:");
        }
        for e in b.history.iter().take(20) {
            println!("  {:12} {:20} {:12} {} {:>12}  {}", ago(e.date), e.label, e.version, if e.ok { "PASS" } else { "FAIL" }, ticks(e.value), e.note);
        }
    } else {
        let all = results::all(&extra);
        println!("bots:");
        for b in results::bots(&all) {
            println!("  {:24} {:20} {:>4} results, last {}", b.bot, b.label, b.results, ago(b.last));
        }
        let ranking = results::duel_ranking(&extra);
        if !ranking.is_empty() {
            println!("duels (Elo):");
        }
        for (i, r) in ranking.iter().enumerate() {
            println!("  {:>3}. {:20} {:12} {:>5.0} ({:+.0})  won {}, lost {}, drawn {}, last {}", i + 1, r.label, r.version, r.rating, r.change, r.won, r.lost, r.drawn, ago(r.last));
        }
        println!("tests:");
        for t in results::tests(&extra) {
            println!("  {:24} {:10} {:>4} results", t.name, format!("{:?}", t.kind).to_lowercase(), t.results);
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// A scenario's runs, oldest first; with `bot`, only that bot's.
fn runs_of(name: &str, bot: Option<&str>) -> Result<Vec<scenario::Report>> {
    Ok(match bot {
        Some(b) => scenario::reports_of(name, &stillsuit_core::mybots::BotRef::parse(b)?.key()),
        None => scenario::load_reports(name),
    })
}

/// A value without needless decimals.
fn num(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 { format!("{}", v as i64) } else { format!("{v:.2}") }
}

fn print_report(r: &scenario::Report) {
    let commit = r.git.as_ref().map(|g| format!("{}{} {}", g.commit, if g.dirty { "+" } else { "" }, g.subject)).unwrap_or_else(|| "no git".into());
    println!("{} {}  (started {}, {} ticks in {} s, ended by {})", if r.ok { "PASS" } else { "FAIL" }, r.scenario, ago(r.started), r.ticks_run, r.seconds, r.ended_by);
    println!("  code: {commit}");
    if let Some(p) = &r.played {
        println!("  played by: {} {} ({})", p.label, p.version, p.key);
    } else if let Some(b) = &r.bot {
        println!("  played by: {b}");
    }
    if let Some(o) = &r.opponent {
        println!("  against: {} {} ({})", o.label, o.version, o.key);
    }
    if r.runs.len() > 1 || r.duel.is_some() {
        for (i, run) in r.runs.iter().enumerate() {
            let how = match (run.error.as_deref(), run.winner.as_deref()) {
                (Some(e), _) => format!("error: {e}"),
                (_, Some(w)) => format!("{} won", w.to_uppercase()),
                _ if r.duel.is_some() => "draw".into(),
                _ => (if run.ok { "passed" } else { "failed" }).into(),
            };
            println!("  run {}: {how} ({}, {} ticks{}) in {}", i + 1, run.ended_by, run.ticks, run.value.map(|v| format!(", value {}", num(v))).unwrap_or_default(), run.rooms.join(", "));
        }
    }
    for run in r.runs.iter().filter(|x| !x.splits.is_empty()) {
        for s in &run.splits {
            let stats = s.stats.map(|x| format!("  (extensions {}, spawn use {:.0} %, CPU/tick {:.1}, code errors {})", x.extensions, x.spawn_use * 100.0, x.cpu, x.errors)).unwrap_or_default();
            println!("  RCL {} at {}{stats}", s.rcl, s.tick);
        }
    }
    for (what, value) in &r.filled {
        println!("  {}: {}", stillsuit_core::placeholders::about(what), if value.is_empty() { "—" } else { value });
    }
    if !r.mods.is_empty() {
        println!("  server mods: {}", r.mods.join(", "));
    }
    if let Some(v) = r.value {
        println!("  value: {} ({} is better)", num(v), if r.better == scenario::Better::Lower { "lower" } else { "higher" });
    }
    for c in &r.checks {
        println!("  {} {:24} {:>10}   expected {}", if c.ok { "✔" } else { "✘" }, c.name, value_text(&c.value), c.expect);
    }
    if let Some(e) = &r.error {
        println!("  error: {e}");
    }
    if let Some(s) = &r.restored {
        println!("  world put back to snapshot {s}");
    }
    let errors: Vec<_> = r.events.iter().filter(|e| e.kind == "error").collect();
    if !errors.is_empty() {
        println!("  {} code errors, first at tick {}: {}", errors.len(), errors[0].tick, errors[0].text.lines().next().unwrap_or(""));
    }
}

async fn scenario_cmd(action: ScenarioCmd) -> Result<ExitCode> {
    match action {
        ScenarioCmd::List => {
            for l in scenario::list(&scenario_dirs()) {
                let path = if l.shipped { "(shipped with STILLSUIT)".to_string() } else { l.path.display().to_string() };
                match l.scenario {
                    Ok(s) => {
                        let last = scenario::load_reports(&s.name).pop().map(|r| format!("last: {} {}", if r.ok { "PASS" } else { "FAIL" }, ago(r.started))).unwrap_or_default();
                        println!("{:18} {:50} {last}\n{:18} {path}", s.name, s.about, "");
                    }
                    Err(e) => println!("{path:18} invalid: {e}"),
                }
            }
        }
        ScenarioCmd::World => {
            for r in stillsuit_core::speedrun::board().await? {
                println!("{:>3}  {:24} {:>6} ticks  {}", r.place, r.player, r.ticks, r.date.unwrap_or_default());
            }
            println!("{}", stillsuit_core::speedrun::BOARD_PAGE);
        }
        ScenarioCmd::Init => {
            let written = scenario::init_examples()?;
            for p in &written {
                println!("wrote {}", p.display());
            }
            if written.is_empty() {
                println!("examples already there: {}", paths::config_dir().join("scenarios").display());
            }
        }
        ScenarioCmd::Run { scenario: arg, profile, bot, opponent, restore, keep_world, speedrun_mod, goal, set } => {
            let bot = bot.map(|b| stillsuit_core::mybots::BotRef::parse(&b)).transpose()?;
            let opponent = opponent.map(|b| stillsuit_core::mybots::BotRef::parse(&b)).transpose()?;
            let path = find_scenario(&arg)?;
            let profiles = Profiles::load()?;
            let s = scenario::Scenario::load(&path)?;
            let (name, p) = if s.place == scenario::Place::Bench {
                // On the benchmark server; no profile of yours is used.
                ("bench".to_string(), profiles.resolve(profile.as_deref()).map(|(_, p)| p.clone()).unwrap_or_else(|_| Profile::local_default()))
            } else {
                let (n, p) = profiles.resolve(profile.as_deref())?;
                (n.to_string(), p.clone())
            };
            println!("scenario {} on {name}: {}", s.name, s.about);
            let mut answers = std::collections::BTreeMap::new();
            for a in &set {
                let (k, v) = a.split_once('=').ok_or_else(|| anyhow::anyhow!("--set {a:?}: NAME=VALUE"))?;
                answers.insert(k.trim().to_string(), v.to_string());
            }
            let before = stillsuit_core::placeholders::answers(&s);
            if std::io::IsTerminal::is_terminal(&std::io::stdin()) {
                for a in s.asks.iter().filter(|a| !answers.contains_key(&a.name)).collect::<Vec<_>>() {
                    eprint!("{} [{}] ", a.question, before[&a.name]);
                    let mut line = String::new();
                    std::io::stdin().read_line(&mut line)?;
                    if !line.trim().is_empty() {
                        answers.insert(a.name.clone(), line.trim().to_string());
                    }
                }
            }
            // Ctrl+C ends the run and keeps what it reached; a second one ends the program.
            tokio::spawn(async {
                let _ = tokio::signal::ctrl_c().await;
                println!("  stopping (Ctrl+C again: at once)…");
                scenario::stop();
                let _ = tokio::signal::ctrl_c().await;
                // Not in the middle of a pause: the server would stand still.
                stillsuit_core::pause::release_held();
                std::process::exit(130);
            });
            let r = scenario::run(&path, &name, &p, bot, opponent, (restore || keep_world).then_some(restore), scenario::BenchOptions { speedrun_mod, goal }, &answers, std::sync::Arc::new(Keyring), |line| println!("  {line}")).await?;
            println!();
            print_report(&r);
            return Ok(if r.ok { ExitCode::SUCCESS } else { ExitCode::FAILURE });
        }
        ScenarioCmd::Report { scenario: name, bot } => {
            let r = runs_of(&name, bot.as_deref())?.pop().ok_or_else(|| anyhow::anyhow!("no reports for {name}"))?;
            print_report(&r);
        }
        ScenarioCmd::Compare { scenario: name, bot } => {
            let reports = runs_of(&name, bot.as_deref())?;
            let [.., a, b] = reports.as_slice() else { bail!("{name} needs at least two runs to compare") };
            let col = |r: &scenario::Report| r.played.as_ref().map(|p| format!("{} {}", p.label, p.version)).or_else(|| r.git.as_ref().map(|g| format!("{}{}", g.commit, if g.dirty { "+" } else { "" }))).or_else(|| r.bot.clone()).unwrap_or_else(|| ago(r.started));
            println!("{:26} {:>18} {:>18}", name, col(a), col(b));
            println!("{:26} {:>18} {:>18}", "result", if a.ok { "PASS" } else { "FAIL" }, if b.ok { "PASS" } else { "FAIL" });
            println!("{:26} {:>18} {:>18}", "ticks", a.ticks_run, b.ticks_run);
            println!("{:26} {:>18} {:>18}", "ended by", a.ended_by, b.ended_by);
            for c in &a.checks {
                let other = b.checks.iter().find(|x| x.name == c.name);
                let fmt = |x: &scenario::CheckResult| format!("{} {}", value_text(&x.value), if x.ok { "✔" } else { "✘" });
                println!("{:26} {:>18} {:>18}", c.name, fmt(c), other.map(fmt).unwrap_or_else(|| "—".into()));
            }
            let errs = |r: &scenario::Report| r.events.iter().filter(|e| e.kind == "error").count();
            println!("{:26} {:>18} {:>18}", "(error events)", errs(a), errs(b));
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
