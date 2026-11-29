//! STILLSUIT core: profiles, Screeps API client, secrets, `doctor` checks and the local Docker server.
//! It has no UI dependency; the CLI and (later) the Tauri app sit on top of it.

pub mod api;
pub mod deploy;
pub mod doctor;
pub mod error;
pub mod paths;
pub mod profile;
pub mod secrets;
pub mod server;
pub mod session;
pub mod socket;

pub use error::{Error, Result};
