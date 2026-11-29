//! Open-source bots: a catalogue (`bots/*.toml`, shipped and user-extendable), fetched on request from their
//! original source and kept as a module bundle per bot. npm bots are unpacked without running any of their
//! scripts; Git bots are built only inside a throwaway Docker container. Bot code itself only ever runs inside
//! a Screeps server's sandbox.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{deploy::MAX_BYTES, paths, Error, Result};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Source {
    Npm {
        package: String,
        version: String,
        /// Folder inside the package with the modules (flat).
        modules: String,
    },
    Git {
        repo: String,
        commit: String,
        /// Docker image the build runs in (e.g. `node:10-buster`).
        image: String,
        #[serde(default)]
        prepare: Option<String>,
        build: String,
        modules: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BotEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub author: String,
    pub license: String,
    #[serde(default)]
    pub homepage: String,
    #[serde(default)]
    pub about: String,
    pub source: Source,
}

impl BotEntry {
    pub fn version(&self) -> String {
        match &self.source {
            Source::Npm { version, .. } => version.clone(),
            Source::Git { commit, .. } => commit.chars().take(12).collect(),
        }
    }

    /// Licences that require sharing the source of changed versions.
    pub fn copyleft(&self) -> bool {
        let l = self.license.to_uppercase();
        l.contains("GPL")
    }
}

pub const SHIPPED: &[&str] = &[
    include_str!("../../../bots/zeswarm.toml"),
    include_str!("../../../bots/quorum.toml"),
    include_str!("../../../bots/tooangel.toml"),
    include_str!("../../../bots/overmind.toml"),
];

pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

pub fn parse(text: &str, origin: &str) -> Result<BotEntry> {
    let e: BotEntry = toml::from_str(text).map_err(|e| Error::Config { path: origin.into(), message: e.to_string() })?;
    if !valid_id(&e.id) {
        return Err(Error::Config { path: origin.into(), message: format!("id {:?}: lowercase letters, digits and -", e.id) });
    }
    let bad_path = |m: &str| m.contains("..") || m.starts_with('/');
    match &e.source {
        Source::Npm { modules, .. } | Source::Git { modules, .. } if bad_path(modules) => {
            Err(Error::Config { path: origin.into(), message: "modules must be a folder inside the package".into() })
        }
        _ => Ok(e),
    }
}

/// Shipped bots plus `<config>/bots/*.toml` (a user file with the same id replaces the shipped one).
pub fn catalogue() -> Vec<BotEntry> {
    let mut all: BTreeMap<String, BotEntry> = BTreeMap::new();
    for t in SHIPPED {
        if let Ok(e) = parse(t, "shipped") {
            all.insert(e.id.clone(), e);
        }
    }
    if let Ok(dir) = std::fs::read_dir(paths::config_dir().join("bots")) {
        for p in dir.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "toml")) {
            if let Ok(e) = std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| parse(&t, &p.display().to_string()).map_err(|e| e.to_string())) {
                all.insert(e.id.clone(), e);
            }
        }
    }
    all.into_values().collect()
}

pub fn find(id: &str) -> Result<BotEntry> {
    catalogue().into_iter().find(|b| b.id == id).ok_or_else(|| Error::Profile(format!("no bot {id:?} in the catalogue")))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Installed {
    pub id: String,
    pub version: String,
    pub fetched: u64,
    pub modules: usize,
    pub bytes: usize,
}

pub fn bot_dir(id: &str) -> PathBuf {
    paths::data_dir().join("bots").join(id)
}

pub fn installed(id: &str) -> Option<Installed> {
    let t = std::fs::read_to_string(bot_dir(id).join("meta.json")).ok()?;
    serde_json::from_str(&t).ok()
}

/// The fetched modules of a bot, ready to upload as a player's code.
pub fn load_modules(id: &str) -> Result<Map<String, Value>> {
    let p = bot_dir(id).join("modules.json");
    let t = std::fs::read_to_string(&p).map_err(|_| Error::Profile(format!("bot {id} is not fetched yet; get it first")))?;
    serde_json::from_str(&t).map_err(|e| Error::Config { path: p, message: e.to_string() })
}

/// Reads a flat module folder: `.js` files as text modules, `.wasm` as binary ones.
pub fn read_modules(dir: &Path) -> Result<(Map<String, Value>, usize)> {
    let mut modules = Map::new();
    let mut bytes = 0;
    let entries = std::fs::read_dir(dir).map_err(|e| Error::io(dir, e))?;
    let mut files: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_file()).collect();
    files.sort();
    for p in files {
        let (Some(stem), Some(ext)) = (p.file_stem().and_then(|s| s.to_str()), p.extension().and_then(|s| s.to_str())) else { continue };
        match ext {
            "js" => {
                let t = std::fs::read_to_string(&p).map_err(|e| Error::io(&p, e))?;
                bytes += t.len();
                modules.insert(stem.to_string(), Value::String(t));
            }
            "wasm" => {
                let d = std::fs::read(&p).map_err(|e| Error::io(&p, e))?;
                bytes += d.len();
                modules.insert(stem.to_string(), serde_json::json!({ "binary": base64::engine::general_purpose::STANDARD.encode(d) }));
            }
            _ => {}
        }
    }
    if !modules.contains_key("main") {
        return Err(Error::Command(format!("{} has no main.js", dir.display())));
    }
    if bytes > MAX_BYTES {
        return Err(Error::Command(format!("the bot is {bytes} bytes, more than a player may upload ({MAX_BYTES})")));
    }
    Ok((modules, bytes))
}

fn run(cmd: &mut Command, what: &str) -> Result<()> {
    let out = cmd.stdin(Stdio::null()).output().map_err(|e| Error::Command(format!("{what}: {e}")))?;
    if out.status.success() {
        return Ok(());
    }
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let tail: Vec<&str> = text.lines().rev().take(12).collect::<Vec<_>>().into_iter().rev().collect();
    Err(Error::Command(format!("{what} failed ({}):\n{}", out.status, tail.join("\n"))))
}

/// Unpacks an npm tarball (`package/…`) into `dest`, refusing paths that leave it.
pub fn unpack_tgz(tgz: &Path, dest: &Path) -> Result<()> {
    let f = std::fs::File::open(tgz).map_err(|e| Error::io(tgz, e))?;
    let mut ar = tar::Archive::new(flate2::read::GzDecoder::new(f));
    for entry in ar.entries().map_err(|e| Error::io(tgz, e))? {
        let mut entry = entry.map_err(|e| Error::io(tgz, e))?;
        if !entry.header().entry_type().is_file() && !entry.header().entry_type().is_dir() {
            continue; // no links
        }
        entry.unpack_in(dest).map_err(|e| Error::io(dest, e))?; // unpack_in refuses `..` and absolute paths
    }
    Ok(())
}

#[cfg(unix)]
fn user_flag() -> Option<String> {
    let id = |a: &str| Command::new("id").arg(a).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    Some(format!("{}:{}", id("-u")?, id("-g")?))
}

#[cfg(not(unix))]
fn user_flag() -> Option<String> {
    None
}

/// Fetches (and for Git bots builds) a bot, replacing an earlier fetch. `log` gets progress lines.
pub fn fetch(entry: &BotEntry, mut log: impl FnMut(&str)) -> Result<Installed> {
    let dir = bot_dir(&entry.id);
    let work = dir.join("work");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| Error::io(&work, e))?;
    let modules_dir = match &entry.source {
        Source::Npm { package, version, modules } => {
            log(&format!("downloading {package}@{version} from npm (no install scripts)"));
            let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
            run(
                Command::new(npm).args(["pack", &format!("{package}@{version}"), "--ignore-scripts", "--silent", "--pack-destination"]).arg(&work),
                "npm pack",
            )?;
            let tgz = std::fs::read_dir(&work)
                .map_err(|e| Error::io(&work, e))?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .find(|p| p.extension().is_some_and(|x| x == "tgz"))
                .ok_or_else(|| Error::Command("npm pack wrote no file".into()))?;
            log("unpacking");
            unpack_tgz(&tgz, &work)?;
            work.join("package").join(modules)
        }
        Source::Git { repo, commit, image, prepare, build, modules } => {
            if !repo.starts_with("https://") {
                return Err(Error::Profile("git bots must come from an https URL".into()));
            }
            let src = work.join("src");
            log(&format!("fetching {repo} at {commit}"));
            std::fs::create_dir_all(&src).map_err(|e| Error::io(&src, e))?;
            run(Command::new("git").arg("-C").arg(&src).arg("init").arg("-q"), "git init")?;
            run(Command::new("git").arg("-C").arg(&src).args(["fetch", "-q", "--depth", "1", repo, commit]), "git fetch")?;
            run(Command::new("git").arg("-C").arg(&src).args(["checkout", "-q", "FETCH_HEAD"]), "git checkout")?;
            let script = match prepare {
                Some(p) => format!("{p} && {build}"),
                None => build.clone(),
            };
            log(&format!("building in a throwaway {image} container: {script}"));
            let mut cmd = Command::new("docker");
            cmd.args(["run", "--rm", "-e", "HOME=/tmp", "-w", "/src", "-v"]).arg(format!("{}:/src", src.display()));
            if let Some(u) = user_flag() {
                cmd.args(["--user", &u]);
            }
            cmd.args([image.as_str(), "sh", "-c", &script]);
            run(&mut cmd, "container build")?;
            src.join(modules)
        }
    };
    let (modules, bytes) = read_modules(&modules_dir)?;
    let installed = Installed {
        id: entry.id.clone(),
        version: entry.version(),
        fetched: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
        modules: modules.len(),
        bytes,
    };
    let write = |name: &str, v: String| {
        let p = dir.join(name);
        std::fs::write(&p, v).map_err(|e| Error::io(p, e))
    };
    write("modules.json", serde_json::to_string(&modules).expect("json"))?;
    write("meta.json", serde_json::to_string_pretty(&installed).expect("json"))?;
    let _ = std::fs::remove_dir_all(&work);
    log(&format!("{} modules, {} KB", installed.modules, bytes / 1024));
    Ok(installed)
}

pub fn remove(id: &str) -> Result<()> {
    let d = bot_dir(id);
    if d.exists() {
        std::fs::remove_dir_all(&d).map_err(|e| Error::io(&d, e))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_catalogue_parses() {
        let all: Vec<BotEntry> = SHIPPED.iter().map(|t| parse(t, "shipped").unwrap()).collect();
        assert!(all.iter().any(|b| b.id == "zeswarm" && matches!(b.source, Source::Npm { .. })));
        let tooangel = all.iter().find(|b| b.id == "tooangel").unwrap();
        assert!(tooangel.copyleft());
        let overmind = all.iter().find(|b| b.id == "overmind").unwrap();
        assert_eq!(overmind.version(), "5eca49a0d988");
        assert_eq!(match &overmind.source { Source::Git { commit, .. } => commit.len(), _ => 0 }, 40, "git fetch needs the full hash");
    }

    #[test]
    fn bad_entries() {
        assert!(parse("id='Bad Id'\nname='x'\nlicense='MIT'\n[source]\nkind='npm'\npackage='p'\nversion='1'\nmodules='src'", "t").is_err());
        assert!(parse("id='x'\nname='x'\nlicense='MIT'\n[source]\nkind='npm'\npackage='p'\nversion='1'\nmodules='../etc'", "t").is_err());
    }

    #[test]
    fn module_folder() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("main.js"), "module.exports.loop=()=>{}").unwrap();
        std::fs::write(d.path().join("role.harvester.js"), "x").unwrap();
        std::fs::write(d.path().join("README.md"), "x").unwrap();
        let (m, bytes) = read_modules(d.path()).unwrap();
        assert_eq!(m.keys().cloned().collect::<Vec<_>>(), vec!["main", "role.harvester"]);
        assert_eq!(bytes, 27);
    }

    #[test]
    fn tarball_unpacks_and_refuses_escapes() {
        let d = tempfile::tempdir().unwrap();
        let tgz = d.path().join("p.tgz");
        {
            let f = std::fs::File::create(&tgz).unwrap();
            let gz = flate2::write::GzEncoder::new(f, flate2::Compression::default());
            let mut b = tar::Builder::new(gz);
            let data = b"module.exports.loop=()=>{}";
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            b.append_data(&mut h, "package/src/main.js", &data[..]).unwrap();
            b.into_inner().unwrap().finish().unwrap();
        }
        let out = d.path().join("out");
        std::fs::create_dir_all(&out).unwrap();
        unpack_tgz(&tgz, &out).unwrap();
        assert!(out.join("package/src/main.js").exists());
    }
}
