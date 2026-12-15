//! STILLSUIT core: profiles, Screeps API client, secrets, `doctor` checks and the local Docker server.
//! It has no UI dependency; the CLI and (later) the Tauri app sit on top of it.

pub mod actions;
pub mod announce;
pub mod benchmark;
pub mod api;
pub mod bots;
pub mod console_cmds;
pub mod deploy;
pub mod diag;
pub mod docs;
pub mod doctor;
pub mod events;
pub mod fishbowl;
pub mod history;
pub mod leaderboard;
pub mod links;
pub mod market;
pub mod memory;
pub mod monitor;
pub mod mybots;
pub mod overview;
pub mod power;
pub mod empire;
pub mod error;
pub mod paths;
pub mod piper;
pub mod results;
pub mod rooms;
pub mod rules;
pub mod scenario;
pub mod profile;
pub mod ratelimit;
pub mod secrets;
pub mod server;
pub mod servers;
pub mod session;
pub mod setup;
pub mod settings_io;
pub mod shards;
pub mod snapshots;
pub mod ui_prefs;
pub mod socket;
pub mod voice;
pub mod watch;
pub mod worldmap;

pub use error::{Error, Result};
