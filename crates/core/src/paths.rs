use std::path::PathBuf;

/// Profiles and settings. `STILLSUIT_CONFIG_DIR` overrides it (tests, portable setups).
pub fn config_dir() -> PathBuf {
    std::env::var_os("STILLSUIT_CONFIG_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("stillsuit"))
}

/// Generated files such as the managed server's compose file. `STILLSUIT_DATA_DIR` overrides it.
pub fn data_dir() -> PathBuf {
    std::env::var_os("STILLSUIT_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("stillsuit"))
}

/// Folder of the server that `stillsuit setup` manages.
pub fn managed_server_dir() -> PathBuf {
    data_dir().join("server")
}

/// Tests that point `STILLSUIT_DATA_DIR` somewhere hold this, so they do not run at the same time (the variable is
/// global to the test process).
#[cfg(test)]
pub(crate) static TEST_ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());
