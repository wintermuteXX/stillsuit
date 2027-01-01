//! Profiles: one per server (local, other private servers, MMO shards). Stored as TOML without secrets;
//! passwords and tokens live in the OS keychain (see [`crate::secrets`]).

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{paths, Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A private server on this machine, run through Docker Compose.
    Local,
    /// Any other private server.
    Private,
    /// The official MMO.
    Mmo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "lowercase")]
pub enum Auth {
    #[default]
    None,
    /// Username + password (screepsmod-auth on private servers).
    Password,
    /// API token (the MMO).
    Token,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Profile {
    pub kind: Kind,
    pub url: String,
    /// MMO: the shard to start on (the room view, Memory, the console's target). Without it, the shard with the most
    /// rooms is used; all shards in use are found on their own (see [`crate::shards`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shard: Option<String>,
    /// A colour per shard (`#rrggbb`), as the user picked it; shards without one get one from the palette.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub shard_colors: BTreeMap<String, String>,
    /// Ask the game's console for the CPU bucket every few minutes (no server API has it), to record it. Off unless
    /// the user turns it on: it sends commands on their behalf.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub record_bucket: bool,
    #[serde(default = "default_branch")]
    pub branch: String,
    #[serde(default)]
    pub auth: Auth,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    /// Local only: an existing compose file. Without it, a server STILLSUIT runs is used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compose_file: Option<PathBuf>,
    /// Local only, without `compose_file`: which of STILLSUIT's servers (see [`crate::servers`]); none: "default".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    /// The bot suggested for deploy to this profile (one of [`crate::mybots`]); none: pick one each time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot: Option<String>,
    /// Before bots were their own thing: the code folder. Read from older files only, then moved into a bot by
    /// [`crate::mybots::adopt_from_profiles`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_dir: Option<PathBuf>,
    /// Before bots were their own thing: the build command (see `code_dir`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build_command: Option<String>,
}

fn default_branch() -> String {
    "default".into()
}

impl Profile {
    pub fn local_default() -> Self {
        Profile {
            kind: Kind::Local,
            url: "http://127.0.0.1:21025".into(),
            shard: None,
            shard_colors: BTreeMap::new(),
            record_bucket: false,
            branch: default_branch(),
            auth: Auth::None,
            username: None,
            compose_file: None,
            server: None,
            bot: None,
            code_dir: None,
            build_command: None,
        }
    }

    /// The compose file of a local profile: its own, or the managed one.
    pub fn compose_file(&self) -> Option<PathBuf> {
        match self.kind {
            Kind::Local => Some(
                self.compose_file.clone().unwrap_or_else(|| {
                    crate::servers::dir_of(self.server.as_deref().unwrap_or(crate::servers::DEFAULT)).join("docker-compose.yml")
                }),
            ),
            _ => None,
        }
    }

    /// True when stillsuit manages the server itself (and needs the Steam key for it).
    pub fn is_managed(&self) -> bool {
        self.kind == Kind::Local && self.compose_file.is_none()
    }

    /// Host and port of the server URL, for the port check.
    pub fn host_port(&self) -> Option<(String, u16)> {
        let rest = self.url.split_once("://").map(|(_, r)| r).unwrap_or(&self.url);
        let authority = rest.split('/').next()?;
        let default = if self.url.starts_with("https://") { 443 } else { 80 };
        match authority.rsplit_once(':') {
            Some((host, port)) => Some((host.to_string(), port.parse().ok()?)),
            None => Some((authority.to_string(), default)),
        }
    }

    pub fn validate(&self) -> Result<()> {
        if !(self.url.starts_with("http://") || self.url.starts_with("https://")) {
            return Err(Error::Profile(format!("url must start with http:// or https://: {}", self.url)));
        }
        if let Some((shard, _)) = self.shard_colors.iter().find(|(_, c)| !crate::shards::valid_color(c)) {
            return Err(Error::Profile(format!("the colour of {shard} must look like #4cc38a")));
        }
        if self.auth == Auth::Password && self.username.is_none() {
            return Err(Error::Profile("password login needs a username".into()));
        }
        if self.compose_file.is_some() && self.kind != Kind::Local {
            return Err(Error::Profile("only local profiles have a compose file".into()));
        }
        if let Some(s) = &self.server {
            if self.kind != Kind::Local || self.compose_file.is_some() {
                return Err(Error::Profile("only a local profile without its own compose file uses one of STILLSUIT's servers".into()));
            }
            if !valid_name(s) {
                return Err(Error::Profile(format!("server name {s:?}: letters, digits, - and _")));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Profiles {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    #[serde(default)]
    pub profiles: BTreeMap<String, Profile>,
}

/// `W7N7`, `E0S12`: what may go into a URL or channel name as a room.
pub fn valid_room_name(room: &str) -> bool {
    let b = room.as_bytes();
    let mut i = 0;
    let mut part = |letters: &[u8]| -> bool {
        if i >= b.len() || !letters.contains(&b[i]) {
            return false;
        }
        i += 1;
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        i > start && i - start <= 3
    };
    part(b"WE") && part(b"NS") && i == b.len()
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 40
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

impl Profiles {
    pub fn path() -> PathBuf {
        paths::config_dir().join("profiles.toml")
    }

    /// Without a file there is one profile: `local` on 127.0.0.1:21025.
    pub fn builtin() -> Self {
        let mut profiles = BTreeMap::new();
        profiles.insert("local".to_string(), Profile::local_default());
        Profiles { default: Some("local".into()), profiles }
    }

    pub fn load() -> Result<Self> {
        Self::load_from(&Self::path())
    }

    pub fn load_from(path: &Path) -> Result<Self> {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::builtin()),
            Err(e) => return Err(Error::io(path, e)),
        };
        let profiles: Profiles = toml::from_str(&text)
            .map_err(|e| Error::Config { path: path.into(), message: e.to_string() })?;
        for (name, p) in &profiles.profiles {
            p.validate().map_err(|e| Error::Config { path: path.into(), message: format!("[profiles.{name}] {e}") })?;
        }
        Ok(profiles)
    }

    pub fn save(&self) -> Result<()> {
        self.save_to(&Self::path())
    }

    pub fn save_to(&self, path: &Path) -> Result<()> {
        let text = toml::to_string_pretty(self)
            .map_err(|e| Error::Config { path: path.into(), message: e.to_string() })?;
        crate::store::write(path, &text)
    }

    /// The named profile, else the default, else the only one.
    pub fn resolve(&self, name: Option<&str>) -> Result<(String, &Profile)> {
        let name = match name {
            Some(n) => n.to_string(),
            None => match (&self.default, self.profiles.len()) {
                (Some(d), _) => d.clone(),
                (None, 1) => self.profiles.keys().next().unwrap().clone(),
                _ => return Err(Error::Profile("no default profile; pass --profile".into())),
            },
        };
        let profile = self
            .profiles
            .get(&name)
            .ok_or_else(|| Error::Profile(format!("unknown profile {name:?}")))?;
        Ok((name, profile))
    }

    pub fn insert(&mut self, name: &str, profile: Profile) -> Result<()> {
        if !valid_name(name) {
            return Err(Error::Profile(format!("invalid name {name:?} (letters, digits, - and _)")));
        }
        profile.validate()?;
        self.profiles.insert(name.to_string(), profile);
        if self.default.is_none() {
            self.default = Some(name.to_string());
        }
        Ok(())
    }

    pub fn remove(&mut self, name: &str) -> Result<Profile> {
        let p = self
            .profiles
            .remove(name)
            .ok_or_else(|| Error::Profile(format!("unknown profile {name:?}")))?;
        if self.default.as_deref() == Some(name) {
            self.default = self.profiles.keys().next().cloned();
        }
        Ok(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_gives_builtin_local() {
        let dir = tempfile::tempdir().unwrap();
        let p = Profiles::load_from(&dir.path().join("none.toml")).unwrap();
        let (name, local) = p.resolve(None).unwrap();
        assert_eq!(name, "local");
        assert_eq!(local.kind, Kind::Local);
        assert!(local.is_managed());
    }

    #[test]
    fn round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.toml");
        let mut p = Profiles::builtin();
        p.insert(
            "mmo",
            Profile {
                kind: Kind::Mmo,
                url: "https://screeps.com".into(),
                shard: Some("shard3".into()),
                shard_colors: BTreeMap::from([("shard3".into(), "#5aa9e6".into())]),
                record_bucket: true,
                branch: "main".into(),
                auth: Auth::Token,
                code_dir: Some("/home/me/bot/dist".into()),
                build_command: Some("npm run build".into()),
                ..Profile::local_default()
            },
        )
        .unwrap();
        p.save_to(&path).unwrap();
        assert_eq!(Profiles::load_from(&path).unwrap(), p);
        assert!(!std::fs::read_to_string(&path).unwrap().contains("password"));
    }

    #[test]
    fn validation() {
        let mut p = Profile::local_default();
        p.url = "localhost:21025".into();
        assert!(p.validate().is_err());
        let mut mmo = Profile::local_default();
        mmo.kind = Kind::Mmo;
        assert!(mmo.validate().is_ok(), "the shard is found on its own");
        mmo.shard_colors.insert("shard3".into(), "blue".into());
        assert!(mmo.validate().is_err(), "colour not as #rrggbb");
        let mut pw = Profile::local_default();
        pw.auth = Auth::Password;
        assert!(pw.validate().is_err(), "password without username");
        let mut ps = Profiles::builtin();
        assert!(ps.insert("bad name", Profile::local_default()).is_err());
    }

    #[test]
    fn resolve_and_remove_default() {
        let mut p = Profiles::builtin();
        let mut other = Profile::local_default();
        other.kind = Kind::Private;
        other.url = "http://example.org:21025".into();
        p.insert("other", other).unwrap();
        assert_eq!(p.resolve(None).unwrap().0, "local");
        assert_eq!(p.resolve(Some("other")).unwrap().0, "other");
        assert!(p.resolve(Some("nope")).is_err());
        p.remove("local").unwrap();
        assert_eq!(p.default.as_deref(), Some("other"));
    }

    #[test]
    fn room_names() {
        for ok in ["W7N7", "E0S0", "W123N45"] {
            assert!(valid_room_name(ok), "{ok}");
        }
        for bad in ["", "W7", "N7W7", "W7N7&x=1", "W1234N1", "w7n7", "W N7", "W7N7/../x"] {
            assert!(!valid_room_name(bad), "{bad}");
        }
    }

    #[test]
    fn host_port() {
        let mut p = Profile::local_default();
        assert_eq!(p.host_port(), Some(("127.0.0.1".into(), 21025)));
        p.url = "https://screeps.com/season".into();
        assert_eq!(p.host_port(), Some(("screeps.com".into(), 443)));
    }
}
