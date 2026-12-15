//! Deploy: build (optional), collect the code folder's modules, upload them, and remember which commit
//! runs on which profile.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{paths, profile::Profile, session::Session, Error, Result};

/// The MMO rejects code above 5 MB.
pub const MAX_BYTES: usize = 5 * 1024 * 1024;

pub struct Bundle {
    pub modules: Map<String, Value>,
    pub bytes: usize,
}

/// Every `.js` file in `dir` becomes a module named after the file (`main.js` → `main`); `.wasm` files go
/// up as binary modules. Subfolders and source maps are ignored.
pub fn collect(dir: &Path) -> Result<Bundle> {
    let entries = std::fs::read_dir(dir).map_err(|e| Error::io(dir, e))?;
    let mut modules = Map::new();
    let mut bytes = 0;
    let mut files: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_file()).collect();
    files.sort();
    for path in files {
        let (Some(stem), Some(ext)) = (path.file_stem().and_then(|s| s.to_str()), path.extension().and_then(|s| s.to_str()))
        else {
            continue;
        };
        match ext {
            "js" => {
                let text = std::fs::read_to_string(&path).map_err(|e| Error::io(&path, e))?;
                bytes += text.len();
                modules.insert(stem.to_string(), Value::String(text));
            }
            "wasm" => {
                let data = std::fs::read(&path).map_err(|e| Error::io(&path, e))?;
                bytes += data.len();
                let b64 = base64::engine::general_purpose::STANDARD.encode(data);
                modules.insert(stem.to_string(), serde_json::json!({ "binary": b64 }));
            }
            _ => {}
        }
    }
    if !modules.contains_key("main") {
        return Err(Error::Command(format!("{} has no main.js", dir.display())));
    }
    if bytes > MAX_BYTES {
        return Err(Error::Command(format!("code is {bytes} bytes, the limit is {MAX_BYTES}")));
    }
    Ok(Bundle { modules, bytes })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GitInfo {
    pub commit: String,
    pub subject: String,
    /// Uncommitted changes in the repository at deploy time.
    pub dirty: bool,
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git").arg("-C").arg(dir).args(args).stdin(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn git_info(dir: &Path) -> Option<GitInfo> {
    Some(GitInfo {
        commit: git(dir, &["rev-parse", "--short", "HEAD"])?,
        subject: git(dir, &["log", "-1", "--format=%s"]).unwrap_or_default(),
        dirty: git(dir, &["status", "--porcelain"]).map(|s| !s.is_empty()).unwrap_or(false),
    })
}

/// The git repository root of a folder (or of its nearest existing ancestor), if it is in one.
pub fn repo_root(dir: &Path) -> Option<PathBuf> {
    let existing = dir.ancestors().find(|p| p.is_dir())?;
    git(existing, &["rev-parse", "--show-toplevel"]).map(PathBuf::from)
}

/// Runs the profile's build command in the repository root of the code folder (or the folder itself).
pub fn build(code_dir: &Path, command: &str) -> Result<()> {
    // Before the first build the code folder (e.g. `dist`) may not exist yet: start from the nearest folder that does.
    let existing = code_dir.ancestors().find(|p| p.is_dir()).unwrap_or(code_dir);
    let root = git(existing, &["rev-parse", "--show-toplevel"]).map(PathBuf::from).unwrap_or_else(|| existing.into());
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.arg("/C").arg(command);
        c
    } else {
        let mut c = Command::new("sh");
        c.arg("-c").arg(command);
        c
    };
    let out = cmd
        .current_dir(&root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Error::Command(format!("build: {e}")))?;
    if out.status.success() {
        return Ok(());
    }
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let tail: Vec<&str> = text.lines().rev().take(15).collect::<Vec<_>>().into_iter().rev().collect();
    Err(Error::Command(format!("build failed ({}):\n{}", out.status, tail.join("\n"))))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DeployRecord {
    pub branch: String,
    /// Unix seconds.
    pub at: u64,
    pub bytes: usize,
    pub modules: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<GitInfo>,
    /// Which bot went up (its name, or the catalogue entry's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot: Option<String>,
}

pub fn records_path() -> PathBuf {
    paths::data_dir().join("deploys.json")
}

/// Last deploy per profile name.
pub fn load_records() -> Result<BTreeMap<String, DeployRecord>> {
    let path = records_path();
    match std::fs::read_to_string(&path) {
        Ok(t) => serde_json::from_str(&t).map_err(|e| Error::Config { path, message: e.to_string() }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(Error::io(path, e)),
    }
}

fn save_record(profile: &str, record: &DeployRecord) -> Result<()> {
    let mut all = load_records()?;
    all.insert(profile.to_string(), record.clone());
    let path = records_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    }
    let text = serde_json::to_string_pretty(&all).expect("serialisable");
    std::fs::write(&path, text).map_err(|e| Error::io(path, e))
}

/// Uploads a bot's code (see [`crate::mybots::code`]) to the profile's branch and records it. `on_step` reports
/// progress for the UI.
pub async fn deploy(
    name: &str,
    profile: &Profile,
    session: &Session,
    code: &crate::mybots::Code,
    mut on_step: impl FnMut(&str),
) -> Result<DeployRecord> {
    if code.bytes > MAX_BYTES {
        return Err(Error::Command(format!("{} is {} bytes; servers take at most {MAX_BYTES}", code.label, code.bytes)));
    }
    on_step(&format!("uploading {} ({}): {} modules, {} bytes, branch {}", code.label, code.version, code.modules.len(), code.bytes, profile.branch));
    session
        .post("/api/user/code", &serde_json::json!({ "branch": profile.branch, "modules": code.modules }))
        .await?;
    let record = DeployRecord {
        branch: profile.branch.clone(),
        at: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
        bytes: code.bytes,
        modules: code.modules.keys().cloned().collect(),
        git: code.git.clone(),
        bot: Some(format!("{} {}", code.label, code.version)),
    };
    save_record(name, &record)?;
    Ok(record)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collect_modules() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("main.js"), "module.exports.loop = () => {}").unwrap();
        std::fs::write(dir.path().join("utils.js"), "x").unwrap();
        std::fs::write(dir.path().join("main.js.map"), "{}").unwrap();
        std::fs::write(dir.path().join("lib.wasm"), [0u8, 97, 115, 109]).unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        let b = collect(dir.path()).unwrap();
        let names: Vec<_> = b.modules.keys().cloned().collect();
        assert_eq!(names, vec!["lib", "main", "utils"]);
        assert_eq!(b.modules["lib"]["binary"], "AGFzbQ==");
        assert_eq!(b.bytes, 30 + 1 + 4);
    }

    #[test]
    fn collect_needs_main() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("other.js"), "x").unwrap();
        assert!(matches!(collect(dir.path()), Err(Error::Command(m)) if m.contains("main.js")));
    }

    #[test]
    fn build_creates_a_missing_code_folder() {
        let dir = tempfile::tempdir().unwrap();
        let dist = dir.path().join("dist");
        build(&dist, "mkdir -p dist && echo 'module.exports.loop=()=>{}' > dist/main.js").unwrap();
        assert!(collect(&dist).is_ok());
    }

    #[test]
    fn build_failure_shows_output() {
        let dir = tempfile::tempdir().unwrap();
        let err = build(dir.path(), "echo compiling; echo broken >&2; exit 3").unwrap_err().to_string();
        assert!(err.contains("broken") && err.contains("compiling"), "{err}");
        assert!(build(dir.path(), "true").is_ok());
    }
}
