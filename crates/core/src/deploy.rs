//! Deploy: build (optional), collect the code folder's modules, upload them, and remember which commit
//! runs on which profile.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Stdio,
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
    let out = crate::proc::command("git").arg("-C").arg(dir).args(args).stdin(Stdio::null()).output().ok()?;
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
        let mut c = crate::proc::command("cmd");
        c.arg("/C").arg(command);
        c
    } else {
        let mut c = crate::proc::command("sh");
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
    /// This upload went back to an earlier one: when that was made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back_to: Option<u64>,
}

/// An upload in the history of a profile.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PastDeploy {
    pub record: DeployRecord,
    /// Its code is still kept, so it can go up again ([`back`]).
    pub kept: bool,
}

/// Uploads listed per profile, and those of them whose code is kept.
const LISTED: usize = 30;
const KEPT: usize = 10;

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

fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    }
    std::fs::write(path, serde_json::to_string_pretty(value).expect("serialisable")).map_err(|e| Error::io(path, e))
}

fn save_record(profile: &str, record: &DeployRecord) -> Result<()> {
    let mut all = load_records()?;
    all.insert(profile.to_string(), record.clone());
    write_json(&records_path(), &all)
}

// ---- history: what went up before, with the code of the newest ones ----

/// `<data>/deploys/<profile>/`: `history.json` and the code of an upload as `<at>.json.gz`.
fn history_dir(profile: &str) -> PathBuf {
    paths::data_dir().join("deploys").join(profile)
}

fn code_path(profile: &str, at: u64) -> PathBuf {
    history_dir(profile).join(format!("{at}.json.gz"))
}

fn load_history(profile: &str) -> Vec<DeployRecord> {
    let text = std::fs::read_to_string(history_dir(profile).join("history.json"));
    match text.ok().and_then(|t| serde_json::from_str(&t).ok()) {
        Some(h) => h,
        // From before the history: only the last upload is known.
        None => load_records().ok().and_then(|mut r| r.remove(profile)).into_iter().collect(),
    }
}

/// The uploads to a profile, newest first.
pub fn history(profile: &str) -> Vec<PastDeploy> {
    load_history(profile).into_iter().map(|record| PastDeploy { kept: code_path(profile, record.at).is_file(), record }).collect()
}

/// Adds an upload (newest first) with its code, and drops what is too old.
fn remember(profile: &str, record: &DeployRecord, modules: &Map<String, Value>) -> Result<()> {
    let mut all = load_history(profile);
    all.retain(|r| r.at != record.at);
    all.insert(0, record.clone());
    all.truncate(LISTED);
    write_json(&history_dir(profile).join("history.json"), &all)?;
    let path = code_path(profile, record.at);
    let file = std::fs::File::create(&path).map_err(|e| Error::io(&path, e))?;
    let mut gz = flate2::write::GzEncoder::new(file, flate2::Compression::default());
    serde_json::to_writer(&mut gz, modules).map_err(|e| Error::Command(e.to_string()))?;
    gz.finish().map_err(|e| Error::io(&path, e))?;
    let keep: Vec<PathBuf> = all.iter().take(KEPT).map(|r| code_path(profile, r.at)).collect();
    for old in std::fs::read_dir(history_dir(profile)).into_iter().flatten().flatten().map(|e| e.path()) {
        if old.extension().is_some_and(|e| e == "gz") && !keep.contains(&old) {
            let _ = std::fs::remove_file(old);
        }
    }
    Ok(())
}

fn kept_code(profile: &str, at: u64) -> Result<Map<String, Value>> {
    let path = code_path(profile, at);
    let file = std::fs::File::open(&path).map_err(|_| Error::Command("the code of that deploy is no longer kept".into()))?;
    serde_json::from_reader(flate2::read::GzDecoder::new(file)).map_err(|e| Error::Config { path, message: e.to_string() })
}

/// Uploads the code of an earlier deploy (`at`, from [`history`]) to the profile's branch again, exactly as it went up.
pub async fn back(name: &str, profile: &Profile, session: &Session, at: u64, mut on_step: impl FnMut(&str)) -> Result<DeployRecord> {
    let old = load_history(name).into_iter().find(|r| r.at == at).ok_or_else(|| Error::Command(format!("no such deploy to {name}")))?;
    let modules = kept_code(name, at)?;
    on_step(&format!("uploading {} again: {} modules, {} bytes, branch {}", old.bot.as_deref().unwrap_or("the earlier code"), modules.len(), old.bytes, profile.branch));
    // Going back to one that itself went back: name the first.
    let record = DeployRecord { branch: profile.branch.clone(), back_to: old.back_to.or(Some(at)), ..old };
    upload(name, profile, session, &modules, record).await
}

/// The time of a new upload, which also names it: later than the one before, should both fall into one second.
fn next_at(profile: &str, now: u64) -> u64 {
    load_history(profile).first().map_or(now, |r| now.max(r.at + 1))
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

async fn upload(name: &str, profile: &Profile, session: &Session, modules: &Map<String, Value>, mut record: DeployRecord) -> Result<DeployRecord> {
    session
        .post("/api/user/code", &serde_json::json!({ "branch": profile.branch, "modules": modules }))
        .await?;
    record.at = next_at(name, now());
    // The history first: until it exists it starts with the last upload, which `save_record` replaces. The code is up
    // already, so a full disk is no reason to call the deploy failed.
    if let Err(e) = remember(name, &record, modules) {
        crate::diag::log("error", &format!("deploy history of {name}: {e}"));
    }
    save_record(name, &record)?;
    Ok(record)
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
    let record = DeployRecord {
        branch: profile.branch.clone(),
        at: 0, // set when it is up
        bytes: code.bytes,
        modules: code.modules.keys().cloned().collect(),
        git: code.git.clone(),
        bot: Some(format!("{} {}", code.label, code.version)),
        back_to: None,
    };
    upload(name, profile, session, &code.modules, record).await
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
    fn history_keeps_the_newest_code() {
        let data = tempfile::tempdir().unwrap();
        let _env = crate::paths::TEST_ENV.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("STILLSUIT_DATA_DIR", data.path());
        let rec = |at| DeployRecord { branch: "default".into(), at, bytes: 1, modules: vec!["main".into()], git: None, bot: Some(format!("b {at}")), back_to: None };
        let code = |at: u64| Map::from_iter([("main".to_string(), Value::String(format!("// {at}")))]);
        // The one deploy known from before is in the list, without its code.
        save_record("p", &rec(1)).unwrap();
        assert_eq!(history("p"), [PastDeploy { record: rec(1), kept: false }]);
        for at in 2..=40 {
            remember("p", &rec(at), &code(at)).unwrap();
        }
        let h = history("p");
        assert_eq!((h.len(), h[0].record.at, h.iter().filter(|d| d.kept).count()), (LISTED, 40, KEPT));
        assert!(h[..KEPT].iter().all(|d| d.kept));
        assert_eq!(kept_code("p", 31).unwrap(), code(31));
        assert!(kept_code("p", 30).unwrap_err().to_string().contains("no longer kept"));
        assert!(history("other").is_empty());
        // Two uploads in one second are two entries.
        assert_eq!((next_at("p", 40), next_at("p", 99), next_at("other", 7)), (41, 99, 7));
        std::env::remove_var("STILLSUIT_DATA_DIR");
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
