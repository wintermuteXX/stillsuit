//! The command line: what can be typed, and its help texts.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(name = "stillsuit", version, about = "Screeps telemetry, insights, logs, launcher, spectator and testing")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Cmd,
}

#[derive(Subcommand)]
pub enum Cmd {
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
pub enum ServerCmd {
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
pub enum BotsCmd {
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
pub enum MybotCmd {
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
pub enum BenchCmd {
    /// Start the benchmark server
    Up,
    /// Stop the benchmark server
    Down,
}

#[derive(Subcommand)]
pub enum ScenarioCmd {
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
pub enum VoiceCmd {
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
pub enum SettingsCmd {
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
pub enum RulesCmd {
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
pub enum ProfileCmd {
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
pub enum KindArg {
    Local,
    Private,
    Mmo,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum AuthArg {
    None,
    Password,
    Token,
}

#[derive(Args)]
pub struct AddArgs {
    pub name: String,
    #[arg(long, value_enum)]
    pub kind: KindArg,
    #[arg(long)]
    pub url: String,
    #[arg(long)]
    pub shard: Option<String>,
    #[arg(long, default_value = "default")]
    pub branch: String,
    #[arg(long, value_enum, default_value = "none")]
    pub auth: AuthArg,
    #[arg(long)]
    pub username: Option<String>,
    /// Local only: use an existing docker-compose.yml instead of the one from `stillsuit setup`
    #[arg(long)]
    pub compose_file: Option<PathBuf>,
    /// The bot (stillsuit mybot) suggested for deploy to this profile
    #[arg(long)]
    pub bot: Option<String>,
    /// A code folder to make a bot of (named after its repository) and suggest for this profile
    #[arg(long)]
    pub code_dir: Option<PathBuf>,
    /// Build command for --code-dir
    #[arg(long)]
    pub build_command: Option<String>,
}
