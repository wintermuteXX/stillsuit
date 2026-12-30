//! Secrets (Steam key, passwords, tokens) live only in the OS keychain, never in config files.

use std::{
    collections::{BTreeMap, HashMap},
    sync::Mutex,
};

use crate::{Error, Result};

const SERVICE: &str = "stillsuit";

/// Keychain entry of the Steam Web API key for the managed local server.
pub const STEAM_KEY: &str = "steam-key";

/// Keychain entry of a profile's password or token.
pub fn profile_key(profile: &str, what: &str) -> String {
    format!("profile/{profile}/{what}")
}

/// How often each profile's login was changed since the start (see [`changes`]).
static CHANGES: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());

/// Counts up with every new, changed or removed login of a profile in the keychain: what signed in before is out of
/// date then.
pub fn changes(profile: &str) -> u64 {
    CHANGES.lock().unwrap().get(profile).copied().unwrap_or(0)
}

fn changed(key: &str) {
    if let Some((profile, _)) = key.strip_prefix("profile/").and_then(|k| k.rsplit_once('/')) {
        *CHANGES.lock().unwrap().entry(profile.to_string()).or_default() += 1;
    }
}

pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> Result<Option<String>>;
    fn set(&self, key: &str, value: &str) -> Result<()>;
    fn delete(&self, key: &str) -> Result<()>;
}

/// The OS keychain: Secret Service on Linux, Credential Manager on Windows, Keychain on macOS.
pub struct Keyring;

impl Keyring {
    fn entry(key: &str) -> Result<keyring::Entry> {
        keyring::Entry::new(SERVICE, key).map_err(|e| Error::Secret(e.to_string()))
    }
}

impl SecretStore for Keyring {
    fn get(&self, key: &str) -> Result<Option<String>> {
        match Self::entry(key)?.get_password() {
            Ok(v) => Ok(Some(v)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(Error::Secret(e.to_string())),
        }
    }

    fn set(&self, key: &str, value: &str) -> Result<()> {
        // Logging in with what is stored already changes nothing for those signed in.
        if self.get(key).ok().flatten().as_deref() == Some(value) {
            return Ok(());
        }
        Self::entry(key)?.set_password(value).map_err(|e| Error::Secret(e.to_string()))?;
        changed(key);
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<()> {
        match Self::entry(key)?.delete_credential() {
            Ok(()) => {
                changed(key);
                Ok(())
            }
            Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(Error::Secret(e.to_string())),
        }
    }
}

/// In-memory store for tests.
#[derive(Default)]
pub struct MemoryStore(Mutex<HashMap<String, String>>);

impl SecretStore for MemoryStore {
    fn get(&self, key: &str) -> Result<Option<String>> {
        Ok(self.0.lock().unwrap().get(key).cloned())
    }
    fn set(&self, key: &str, value: &str) -> Result<()> {
        self.0.lock().unwrap().insert(key.into(), value.into());
        Ok(())
    }
    fn delete(&self, key: &str) -> Result<()> {
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_a_profiles_changes() {
        changed(&profile_key("count-me", "password"));
        changed(&profile_key("count-me", "token"));
        changed(STEAM_KEY);
        assert_eq!(changes("count-me"), 2);
        assert_eq!(changes("somebody-else"), 0);
    }
}
