//! Moving STILLSUIT to another computer: the settings as one file, and back.
//!
//! The file is JSON (`format: "stillsuit-settings"`) with the text of the setting files in the config folder and the
//! app's view choices (`ui`, kept by the UI). What goes in: `profiles.toml` (servers, logins by name only, code
//! folders, shard colours), `ui.toml` (tabs), `links.toml`, own console commands (`commands.toml`), the voice rules (`rules.toml`, `rules/*.toml`), the
//! room view settings (`fishbowl/*.toml`), own scenarios (`scenarios/*.toml`, `*.js`) and benchmarks
//! (`benchmarks/*.toml`). What never goes in: tokens, passwords and the Steam key (they live in the system keychain,
//! not in these files), fetched bots, recorded history and logs.
//!
//! Importing shows first what would change; files it replaces are kept in `<config>/backup-<time>/`.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{paths, profile::Profiles, Error, Result};

pub const FORMAT: &str = "stillsuit-settings";
pub const VERSION: u32 = 1;
/// A setting file larger than this is not taken (setting files are a few kB).
const MAX_FILE: usize = 512 * 1024;
const TOP: [&str; 5] = ["profiles.toml", "ui.toml", "links.toml", "rules.toml", "commands.toml"];
const DIRS: [(&str, &[&str]); 4] = [("rules", &["toml"]), ("fishbowl", &["toml"]), ("scenarios", &["toml", "js"]), ("benchmarks", &["toml"])];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Bundle {
    pub format: String,
    pub version: u32,
    /// The STILLSUIT version that wrote it.
    pub app_version: String,
    /// When it was written (UTC, RFC 3339).
    pub created: String,
    /// Path in the config folder (with `/`) → file text.
    pub files: BTreeMap<String, String>,
    /// The app's view choices (`stillsuit.*` keys of the UI's storage).
    #[serde(default)]
    pub ui: BTreeMap<String, String>,
}

/// What an import would do with one file.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Change {
    pub path: String,
    /// "new", "changed" or "same".
    pub state: &'static str,
}

/// Whether a path may be in a settings file: one of the known files, or a plain file name in a known folder.
pub fn allowed(path: &str) -> bool {
    if TOP.contains(&path) {
        return true;
    }
    let Some((dir, name)) = path.split_once('/') else { return false };
    let Some((_, exts)) = DIRS.iter().find(|(d, _)| *d == dir) else { return false };
    let Some((stem, ext)) = name.rsplit_once('.') else { return false };
    !stem.is_empty()
        && stem.len() <= 80
        && stem.chars().all(|c| c.is_ascii_alphanumeric() || "-_ .".contains(c))
        && !stem.starts_with('.')
        && exts.contains(&ext)
}

/// The setting files of a config folder.
pub fn collect(dir: &Path) -> Result<BTreeMap<String, String>> {
    let mut files = BTreeMap::new();
    let mut take = |rel: String, p: PathBuf| -> Result<()> {
        if !allowed(&rel) || !p.is_file() {
            return Ok(());
        }
        let text = std::fs::read_to_string(&p).map_err(|e| Error::io(&p, e))?;
        if text.len() <= MAX_FILE {
            files.insert(rel, text);
        }
        Ok(())
    };
    for f in TOP {
        take(f.to_string(), dir.join(f))?;
    }
    for (d, _) in DIRS {
        let Ok(entries) = std::fs::read_dir(dir.join(d)) else { continue };
        for e in entries.flatten() {
            if let Some(name) = e.file_name().to_str() {
                take(format!("{d}/{name}"), e.path())?;
            }
        }
    }
    Ok(files)
}

/// The settings of this computer as a bundle; `ui` comes from the app.
pub fn export(ui: BTreeMap<String, String>) -> Result<Bundle> {
    Ok(Bundle {
        format: FORMAT.into(),
        version: VERSION,
        app_version: env!("CARGO_PKG_VERSION").into(),
        created: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        files: collect(&paths::config_dir())?,
        ui: ui.into_iter().filter(|(k, _)| k.starts_with("stillsuit.")).collect(),
    })
}

/// A name for a settings file: `stillsuit-settings-<date>.json`.
pub fn file_name() -> String {
    format!("stillsuit-settings-{}.json", chrono::Local::now().format("%Y-%m-%d"))
}

/// Reads a settings file and checks it: the format, every path, and that each TOML file reads (profiles fully).
pub fn parse(text: &str) -> Result<Bundle> {
    let bad = |m: String| Error::Profile(format!("not a STILLSUIT settings file: {m}"));
    let b: Bundle = serde_json::from_str(text).map_err(|e| bad(e.to_string()))?;
    if b.format != FORMAT {
        return Err(bad(format!("format {:?}", b.format)));
    }
    if b.version > VERSION {
        return Err(Error::Profile(format!("the settings file is from a newer STILLSUIT ({}); update this one first", b.app_version)));
    }
    for (path, text) in &b.files {
        if !allowed(path) {
            return Err(bad(format!("unexpected file {path:?}")));
        }
        if text.len() > MAX_FILE {
            return Err(bad(format!("{path} is too large")));
        }
        if path.ends_with(".toml") {
            toml::from_str::<toml::Table>(text).map_err(|e| Error::Profile(format!("{path}: {e}")))?;
        }
    }
    if let Some(t) = b.files.get("profiles.toml") {
        let p: Profiles = toml::from_str(t).map_err(|e| Error::Profile(format!("profiles.toml: {e}")))?;
        for (name, pr) in &p.profiles {
            pr.validate().map_err(|e| Error::Profile(format!("profiles.toml, [profiles.{name}]: {e}")))?;
        }
    }
    if let Some(k) = b.ui.keys().find(|k| !k.starts_with("stillsuit.")) {
        return Err(bad(format!("unexpected view setting {k:?}")));
    }
    Ok(b)
}

/// What importing would do in a config folder.
pub fn preview_in(dir: &Path, b: &Bundle) -> Vec<Change> {
    b.files
        .iter()
        .map(|(path, text)| {
            let state = match std::fs::read_to_string(dir.join(path)) {
                Ok(old) if old == *text => "same",
                Ok(_) => "changed",
                Err(_) => "new",
            };
            Change { path: path.clone(), state }
        })
        .collect()
}

pub fn preview(b: &Bundle) -> Vec<Change> {
    preview_in(&paths::config_dir(), b)
}

/// Writes the chosen files into a config folder; files it replaces are copied to `backup-<time>/` first. Files of
/// the folder that the bundle does not have stay. Returns the backup folder, if anything was replaced.
pub fn apply_in(dir: &Path, b: &Bundle, only: &[String]) -> Result<Option<PathBuf>> {
    let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string();
    let backup = dir.join(format!("backup-{stamp}"));
    let mut backed_up = false;
    for (path, text) in b.files.iter().filter(|(p, _)| only.contains(p)) {
        if !allowed(path) {
            return Err(Error::Profile(format!("unexpected file {path:?}")));
        }
        let target = dir.join(path);
        if let Ok(old) = std::fs::read_to_string(&target) {
            if old == *text {
                continue;
            }
            let keep = backup.join(path);
            std::fs::create_dir_all(keep.parent().expect("in a folder")).map_err(|e| Error::io(&backup, e))?;
            std::fs::write(&keep, old).map_err(|e| Error::io(&keep, e))?;
            backed_up = true;
        }
        std::fs::create_dir_all(target.parent().expect("in a folder")).map_err(|e| Error::io(dir, e))?;
        std::fs::write(&target, text).map_err(|e| Error::io(&target, e))?;
    }
    Ok(backed_up.then_some(backup))
}

pub fn apply(b: &Bundle, only: &[String]) -> Result<Option<PathBuf>> {
    apply_in(&paths::config_dir(), b, only)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROFILES: &str = "default = \"local\"\n\n[profiles.local]\nkind = \"local\"\nurl = \"http://127.0.0.1:21025\"\n";

    #[test]
    fn paths() {
        for ok in ["profiles.toml", "rules/local.toml", "fishbowl/Official_MMO.toml", "scenarios/towers.js", "benchmarks/rcl4.toml"] {
            assert!(allowed(ok), "{ok}");
        }
        for bad in ["../x.toml", "rules/../profiles.toml", "rules/.hidden.toml", "bots/x/meta.json", "fishbowl/a.js", "secrets.toml", "rules/a/b.toml", "/etc/passwd", "rules/"] {
            assert!(!allowed(bad), "{bad}");
        }
    }

    #[test]
    fn round_trip_with_backup() {
        let from = tempfile::tempdir().unwrap();
        std::fs::write(from.path().join("profiles.toml"), PROFILES).unwrap();
        std::fs::create_dir_all(from.path().join("rules")).unwrap();
        std::fs::write(from.path().join("rules/local.toml"), "[[rule]]\nname = \"x\"\n").unwrap();
        std::fs::create_dir_all(from.path().join("bots/b")).unwrap();
        std::fs::write(from.path().join("bots/b/meta.json"), "{}").unwrap();
        let files = collect(from.path()).unwrap();
        assert_eq!(files.keys().collect::<Vec<_>>(), ["profiles.toml", "rules/local.toml"], "no bots");

        let b = Bundle { format: FORMAT.into(), version: 1, app_version: "0".into(), created: "t".into(), files, ui: BTreeMap::new() };
        let text = serde_json::to_string(&b).unwrap();
        let b = parse(&text).unwrap();

        let to = tempfile::tempdir().unwrap();
        std::fs::write(to.path().join("profiles.toml"), "default = \"old\"\n").unwrap();
        std::fs::write(to.path().join("ui.toml"), "kept = 1\n").unwrap();
        let states: Vec<_> = preview_in(to.path(), &b).into_iter().map(|c| (c.path, c.state)).collect();
        assert_eq!(states, [("profiles.toml".to_string(), "changed"), ("rules/local.toml".to_string(), "new")]);

        let backup = apply_in(to.path(), &b, &["profiles.toml".into(), "rules/local.toml".into()]).unwrap().unwrap();
        assert_eq!(std::fs::read_to_string(to.path().join("profiles.toml")).unwrap(), PROFILES);
        assert!(to.path().join("rules/local.toml").exists());
        assert_eq!(std::fs::read_to_string(backup.join("profiles.toml")).unwrap(), "default = \"old\"\n");
        assert_eq!(std::fs::read_to_string(to.path().join("ui.toml")).unwrap(), "kept = 1\n", "files not in the bundle stay");
        assert!(preview_in(to.path(), &b).iter().all(|c| c.state == "same"));
    }

    #[test]
    fn refuses_bad_files() {
        let mk = |files: &[(&str, &str)]| {
            serde_json::json!({"format": FORMAT, "version": 1, "app_version": "0", "created": "t",
                "files": files.iter().map(|(k, v)| (k.to_string(), serde_json::json!(v))).collect::<serde_json::Map<_, _>>()})
            .to_string()
        };
        assert!(parse(&mk(&[("../evil.toml", "")])).is_err());
        assert!(parse(&mk(&[("ui.toml", "not = = toml")])).is_err());
        assert!(parse(&mk(&[("profiles.toml", "[profiles.x]\nkind = \"local\"\nurl = \"ftp://x\"\n")])).is_err(), "invalid profile");
        assert!(parse(&mk(&[("profiles.toml", PROFILES)])).is_ok());
        assert!(parse(r#"{"format": "other", "version": 1, "app_version": "0", "created": "t", "files": {}}"#).is_err());
        assert!(parse(r#"{"format": "stillsuit-settings", "version": 9, "app_version": "9", "created": "t", "files": {}}"#).is_err());
        assert!(parse("[1,2]").is_err());
    }
}
