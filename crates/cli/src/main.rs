//! `stillsuit`: command line front end of the STILLSUIT core.

mod args;
mod bots;
mod live;
mod profiles;
mod scenarios;
mod servers;
mod settings;

use std::process::ExitCode;

use anyhow::Result;
use args::{Cli, Cmd, RulesCmd, ServerCmd, SettingsCmd, VoiceCmd};
use clap::Parser;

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
        Cmd::Doctor { profile, json } => servers::doctor_cmd(profile.as_deref(), json).await,
        Cmd::Status { profile } => servers::status_cmd(profile.as_deref()).await,
        Cmd::Setup { force, steam_key_stdin } => servers::setup_cmd(force, steam_key_stdin),
        Cmd::Server { action: ServerCmd::Version, profile } => servers::server_version(profile.as_deref()).await,
        Cmd::Server { action, profile } => servers::server_cmd(action, profile.as_deref()),
        Cmd::Profile { action } => profiles::profile_cmd(action).await,
        Cmd::Console { expression, profile, seconds } => live::console_cmd(expression, profile.as_deref(), seconds).await,
        Cmd::Watch { profile, silent, seconds, room_poll } => live::watch_cmd(profile.as_deref(), silent, seconds, room_poll).await,
        Cmd::Voice { action: VoiceCmd::Test { text, profile, wav } } => live::voice_test_cmd(text, profile.as_deref(), wav),
        Cmd::Settings { action: SettingsCmd::Export { file } } => settings::export_cmd(file),
        Cmd::Settings { action: SettingsCmd::Import { file, yes } } => settings::import_cmd(file, yes),
        Cmd::Rules { action: RulesCmd::Init { profile, force } } => settings::rules_init_cmd(profile, force),
        Cmd::Rules { action: RulesCmd::Check { profile } } => settings::rules_check_cmd(profile.as_deref()),
        Cmd::Scenario { action } => scenarios::scenario_cmd(action).await,
        Cmd::Results { bot, test } => scenarios::results_cmd(bot, test),
        Cmd::Bots { action } => bots::bots_cmd(action).await,
        Cmd::Bench { action } => bots::bench_cmd(action).await,
        Cmd::Mybot { action } => bots::mybot_cmd(action),
        Cmd::Deploy { profile, bot, yes, history, back } => bots::deploy_cmd(profile.as_deref(), bot, yes, history, back).await,
        Cmd::Room { room, profile, seconds, dump } => live::room_cmd(room, profile.as_deref(), seconds, dump).await,
        Cmd::Api { path, post, profile } => live::api_cmd(path, post, profile.as_deref()).await,
    }
}
