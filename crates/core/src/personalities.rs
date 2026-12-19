//! Creep personalities a bot brings along: a file `stillsuit.personalities.json` next to the bot's code, in the code
//! folder of one of the user's bots ([`crate::mybots`]) or above it, up to the root of its git repository (so it can
//! sit in the repository and not in the built `dist` folder). The room view tells its creeps' characters with these
//! texts instead of (or besides) its own; without the file it keeps its own. The format is in docs/PERSONALITIES.md.
//!
//! Which bot plays on a profile: the one the profile names for deploys, else the one STILLSUIT last deployed to it
//! (a catalogue bot such as TooAngel: none of the user's, so the defaults), else the only bot there is.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::{deploy, mybots, profile::Profile, Error, Result};

pub const FILE: &str = "stillsuit.personalities.json";
/// The largest file read: texts, not a library.
const MAX_BYTES: u64 = 256 * 1024;

/// The bot playing on a profile, as far as STILLSUIT knows.
pub fn bot_for(name: &str, profile: &Profile) -> Option<mybots::MyBot> {
    let bots = mybots::list();
    let by_name = |n: &str| bots.iter().find(|b| b.name == n).cloned();
    if let Some(b) = profile.bot.as_deref().and_then(by_name) {
        return Some(b);
    }
    // The last upload from STILLSUIT: one of the user's bots, or a catalogue bot (then none of theirs plays).
    if let Some(last) = deploy::load_records().ok().and_then(|r| r.get(name).and_then(|d| d.bot.clone())) {
        return by_name(&last);
    }
    if bots.len() == 1 {
        return bots.into_iter().next();
    }
    None
}

/// The file in `dir` or a folder above it, up to `root` (the repository root) or three levels when there is none.
pub fn find(dir: &Path, root: Option<&Path>) -> Option<PathBuf> {
    for (i, d) in dir.ancestors().enumerate() {
        let f = d.join(FILE);
        if f.is_file() {
            return Some(f);
        }
        if root.is_some_and(|r| d == r) || (root.is_none() && i >= 3) {
            break;
        }
    }
    None
}

/// Reads and checks the file: a JSON object, its text lists lists of strings.
pub fn load(path: &Path) -> Result<Value> {
    let meta = std::fs::metadata(path).map_err(|e| Error::io(path, e))?;
    if meta.len() > MAX_BYTES {
        return Err(Error::Config { path: path.into(), message: format!("larger than {} KB", MAX_BYTES / 1024) });
    }
    let text = std::fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| Error::Config { path: path.into(), message: e.to_string() })?;
    check(&v).map_err(|message| Error::Config { path: path.into(), message })?;
    Ok(v)
}

fn check(v: &Value) -> std::result::Result<(), String> {
    let obj = v.as_object().ok_or("the file must hold a JSON object")?;
    let strings = |key: &str, v: &Value| -> std::result::Result<(), String> {
        match v.as_array() {
            Some(a) if a.iter().all(|s| s.is_string()) => Ok(()),
            _ => Err(format!("{key} must be a list of texts")),
        }
    };
    for key in ["temper", "passion", "says"] {
        if let Some(t) = obj.get(key) {
            let t = t.as_object().ok_or(format!("{key} must map roles (any, miner, …) to lists of texts"))?;
            for (role, list) in t {
                strings(&format!("{key}.{role}"), list)?;
            }
        }
    }
    if let Some(e) = obj.get("eulogy") {
        strings("eulogy", e)?;
    }
    if let Some(j) = obj.get("jobs") {
        if !j.as_object().is_some_and(|m| m.values().all(|s| s.is_string())) {
            return Err("jobs must map roles to words".into());
        }
    }
    for key in ["bio", "epitaph", "carried"] {
        if obj.get(key).is_some_and(|s| !s.is_string()) {
            return Err(format!("{key} must be a text"));
        }
    }
    if obj.get("replace").is_some_and(|b| !b.is_boolean()) {
        return Err("replace must be true or false".into());
    }
    Ok(())
}

/// The bot's texts for a profile: the bot's name, the file and its content; `None` when the bot has no file (or no
/// bot is known).
pub fn for_profile(name: &str, profile: &Profile) -> Result<Option<(String, PathBuf, Value)>> {
    let Some(bot) = bot_for(name, profile) else { return Ok(None) };
    let root = deploy::repo_root(&bot.dir);
    let Some(path) = find(&bot.dir, root.as_deref()) else { return Ok(None) };
    let v = load(&path)?;
    Ok(Some((bot.name, path, v)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_file_above_the_code_folder() {
        let d = tempfile::tempdir().unwrap();
        let dist = d.path().join("repo/dist");
        std::fs::create_dir_all(&dist).unwrap();
        assert_eq!(find(&dist, Some(&d.path().join("repo"))), None);
        std::fs::write(d.path().join("repo").join(FILE), "{}").unwrap();
        assert_eq!(find(&dist, Some(&d.path().join("repo"))), Some(d.path().join("repo").join(FILE)));
        // Not above the repository root.
        std::fs::remove_file(d.path().join("repo").join(FILE)).unwrap();
        std::fs::write(d.path().join(FILE), "{}").unwrap();
        assert_eq!(find(&dist, Some(&d.path().join("repo"))), None);
    }

    #[test]
    fn checks_the_content() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join(FILE);
        let ok = r#"{"replace":true,"temper":{"any":["calm"],"miner":["dusty"]},"jobs":{"miner":"spice harvester"},"eulogy":["Gone."],"bio":"{A} {temper} {job}."}"#;
        std::fs::write(&f, ok).unwrap();
        assert_eq!(load(&f).unwrap()["jobs"]["miner"], "spice harvester");
        for bad in [r#"[]"#, r#"{"temper":["x"]}"#, r#"{"says":{"any":[1]}}"#, r#"{"replace":"yes"}"#, r#"{"bio":3}"#, "{"] {
            std::fs::write(&f, bad).unwrap();
            assert!(load(&f).is_err(), "{bad}");
        }
    }
}
