//! Open-source bots: a catalogue (`bots/*.toml`, shipped, plus the user's own in `<config>/bots/`), fetched on
//! request from their original source and kept as a module bundle per bot. Nothing but Docker is needed on the
//! user's machine:
//! - npm packages come straight from the registry; the download is checked against the registry's SHA-512;
//! - GitHub repositories come as the archive of a fixed commit; other Git hosts fall back to `git`;
//! - archives (`.tar.gz`) are pinned by SHA-256; local folders are read as they are.
//!
//! No package scripts run on the host; a build (when a bot needs one) runs only inside a throwaway Docker
//! container. Bot code itself only ever runs inside a Screeps server's sandbox.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256, Sha512};

use crate::{deploy::MAX_BYTES, paths, Error, Result};

/// The largest download accepted (an archive with a bot's sources and assets).
const MAX_DOWNLOAD: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
#[serde(rename = "BotSource")] // its name in the UI bindings (another type has the same)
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
        /// Folder with the modules after the build (or in the repository, without a build).
        modules: String,
        /// Docker image the build runs in (e.g. `node:20-bookworm`); without `build` nothing is built.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        image: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prepare: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        build: Option<String>,
    },
    /// A `.tar.gz` from the web, pinned by its SHA-256.
    Archive { url: String, sha256: String, modules: String },
    /// A folder on this computer with the bot's (built) modules.
    Local { path: String, modules: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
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
            Source::Archive { sha256, .. } => format!("sha256:{}", &sha256[..sha256.len().min(12)]),
            Source::Local { path, .. } => crate::deploy::git_info(Path::new(path))
                .map(|g| format!("{}{}", g.commit, if g.dirty { "+" } else { "" }))
                .unwrap_or_else(|| "local".into()),
        }
    }

    /// Licences that require sharing the source of changed versions.
    pub fn copyleft(&self) -> bool {
        self.license.to_uppercase().contains("GPL")
    }

    /// Whether fetching needs Docker (a container build).
    pub fn needs_docker(&self) -> bool {
        matches!(&self.source, Source::Git { build: Some(_), .. })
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

fn bad_folder(m: &str) -> bool {
    m.contains("..") || m.starts_with('/') || m.contains('\\')
}

pub fn validate(e: &BotEntry) -> std::result::Result<(), String> {
    if !valid_id(&e.id) {
        return Err(format!("id {:?}: lowercase letters, digits and -", e.id));
    }
    if e.name.trim().is_empty() {
        return Err("a name is needed".into());
    }
    match &e.source {
        Source::Npm { modules, .. } | Source::Git { modules, .. } | Source::Archive { modules, .. } | Source::Local { modules, .. }
            if bad_folder(modules) =>
        {
            Err("modules must be a folder inside the bot".into())
        }
        Source::Git { repo, commit, build, image, .. } => {
            if !repo.starts_with("https://") {
                Err("git repositories must be https URLs".into())
            } else if commit.len() != 40 || !commit.chars().all(|c| c.is_ascii_hexdigit()) {
                Err("commit: the full 40-character hash".into())
            } else if build.is_some() && image.is_none() {
                Err("a build needs a Docker image".into())
            } else {
                Ok(())
            }
        }
        Source::Archive { url, sha256, .. } if !url.starts_with("https://") || sha256.len() != 64 => {
            Err("archives need an https URL and their SHA-256".into())
        }
        Source::Local { path, .. } if !Path::new(path).is_absolute() => Err("local folders need an absolute path".into()),
        _ => Ok(()),
    }
}

pub fn parse(text: &str, origin: &str) -> Result<BotEntry> {
    let e: BotEntry = toml::from_str(text).map_err(|e| Error::Config { path: origin.into(), message: e.to_string() })?;
    validate(&e).map_err(|m| Error::Config { path: origin.into(), message: m })?;
    Ok(e)
}

pub fn user_dir() -> PathBuf {
    paths::config_dir().join("bots")
}

fn user_entries() -> Vec<BotEntry> {
    let Ok(dir) = std::fs::read_dir(user_dir()) else { return vec![] };
    dir.filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .filter_map(|p| std::fs::read_to_string(&p).ok().and_then(|t| parse(&t, &p.display().to_string()).ok()))
        .collect()
}

/// Ids of the user's own entries (they can be removed from the list again).
pub fn user_ids() -> Vec<String> {
    user_entries().into_iter().map(|e| e.id).collect()
}

/// Shipped bots plus the user's own (a user entry with the same id replaces the shipped one).
pub fn catalogue() -> Vec<BotEntry> {
    let mut all: BTreeMap<String, BotEntry> = BTreeMap::new();
    for t in SHIPPED {
        if let Ok(e) = parse(t, "shipped") {
            all.insert(e.id.clone(), e);
        }
    }
    for e in user_entries() {
        all.insert(e.id.clone(), e);
    }
    all.into_values().collect()
}

pub fn find(id: &str) -> Result<BotEntry> {
    catalogue().into_iter().find(|b| b.id == id).ok_or_else(|| Error::Command(format!("no bot {id:?} in the catalogue")))
}

/// Writes a user entry (`<config>/bots/<id>.toml`).
pub fn save_user(e: &BotEntry) -> Result<PathBuf> {
    validate(e).map_err(Error::Command)?;
    let dir = user_dir();
    std::fs::create_dir_all(&dir).map_err(|err| Error::io(&dir, err))?;
    let p = dir.join(format!("{}.toml", e.id));
    let text = format!("# Added with STILLSUIT. Same format as the shipped entries.\n{}", toml::to_string_pretty(e).expect("toml"));
    std::fs::write(&p, text).map_err(|err| Error::io(&p, err))?;
    Ok(p)
}

/// Removes a user entry and its fetched bundle.
pub fn remove_user(id: &str) -> Result<()> {
    if !valid_id(id) {
        return Err(Error::Command(format!("invalid id {id:?}")));
    }
    let p = user_dir().join(format!("{id}.toml"));
    if p.exists() {
        std::fs::remove_file(&p).map_err(|e| Error::io(&p, e))?;
    }
    remove(id)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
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
    let t = std::fs::read_to_string(&p).map_err(|_| Error::Command(format!("bot {id} is not fetched yet; get it first")))?;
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

// ---- downloads ----

fn http() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(concat!("stillsuit/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(120))
        .build()
        .expect("http client")
}

async fn get_json(url: &str) -> Result<Value> {
    let r = http().get(url).header("Accept", "application/json").send().await.map_err(|e| Error::Http { url: url.into(), message: e.to_string() })?;
    if !r.status().is_success() {
        return Err(Error::Http { url: url.into(), message: r.status().to_string() });
    }
    r.json().await.map_err(|e| Error::Http { url: url.into(), message: e.to_string() })
}

async fn download(url: &str) -> Result<Vec<u8>> {
    if !url.starts_with("https://") {
        return Err(Error::Command("downloads only over https".into()));
    }
    let r = http().get(url).send().await.map_err(|e| Error::Http { url: url.into(), message: e.to_string() })?;
    if !r.status().is_success() {
        return Err(Error::Http { url: url.into(), message: r.status().to_string() });
    }
    if r.content_length().is_some_and(|l| l as usize > MAX_DOWNLOAD) {
        return Err(Error::Command(format!("{url} is larger than {} MB", MAX_DOWNLOAD / 1024 / 1024)));
    }
    let b = r.bytes().await.map_err(|e| Error::Http { url: url.into(), message: e.to_string() })?;
    if b.len() > MAX_DOWNLOAD {
        return Err(Error::Command(format!("{url} is larger than {} MB", MAX_DOWNLOAD / 1024 / 1024)));
    }
    Ok(b.to_vec())
}

/// npm's `integrity`: `sha512-<base64>`.
pub fn check_integrity(bytes: &[u8], integrity: &str) -> Result<()> {
    let expected = integrity
        .split_whitespace()
        .find_map(|i| i.strip_prefix("sha512-"))
        .ok_or_else(|| Error::Command(format!("unsupported integrity {integrity:?}")))?;
    let got = base64::engine::general_purpose::STANDARD.encode(Sha512::digest(bytes));
    if got != expected {
        return Err(Error::Command("the download does not match the registry's SHA-512; nothing was installed".into()));
    }
    Ok(())
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Unpacks a `.tar.gz` into `dest`, refusing links and paths that leave it. Returns the folder to read from: the
/// single top-level folder if there is one (`package/` of npm, `<repo>-<commit>/` of GitHub), else `dest`.
pub fn unpack_tgz(bytes: &[u8], dest: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(dest).map_err(|e| Error::io(dest, e))?;
    let mut ar = tar::Archive::new(flate2::read::GzDecoder::new(bytes));
    for entry in ar.entries().map_err(|e| Error::io(dest, e))? {
        let mut entry = entry.map_err(|e| Error::io(dest, e))?;
        let t = entry.header().entry_type();
        if !t.is_file() && !t.is_dir() {
            continue; // no links or devices
        }
        entry.unpack_in(dest).map_err(|e| Error::io(dest, e))?; // refuses `..` and absolute paths
    }
    let top: Vec<PathBuf> = std::fs::read_dir(dest).map_err(|e| Error::io(dest, e))?.filter_map(|e| e.ok().map(|e| e.path())).collect();
    Ok(match top.as_slice() {
        [only] if only.is_dir() => only.clone(),
        _ => dest.to_path_buf(),
    })
}

/// `https://github.com/<owner>/<repo>[.git]` -> (owner, repo).
pub fn github_repo(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("https://github.com/")?;
    let mut parts = rest.trim_end_matches('/').split('/');
    let owner = parts.next()?.to_string();
    let repo = parts.next()?.trim_end_matches(".git").to_string();
    (!owner.is_empty() && !repo.is_empty()).then_some((owner, repo))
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

#[cfg(unix)]
fn user_flag() -> Option<String> {
    let id = |a: &str| crate::proc::command("id").arg(a).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    Some(format!("{}:{}", id("-u")?, id("-g")?))
}

#[cfg(not(unix))]
fn user_flag() -> Option<String> {
    None
}

/// Fetches (and if needed builds) a bot, replacing an earlier fetch. `log` gets progress lines.
pub async fn fetch(entry: &BotEntry, mut log: impl FnMut(&str) + Send) -> Result<Installed> {
    let dir = bot_dir(&entry.id);
    let work = dir.join("work");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| Error::io(&work, e))?;
    let modules_dir = match &entry.source {
        Source::Npm { package, version, modules } => {
            log(&format!("looking up {package}@{version} in the npm registry"));
            let meta = get_json(&format!("https://registry.npmjs.org/{package}/{version}")).await?;
            let tarball = meta["dist"]["tarball"].as_str().ok_or_else(|| Error::Command("the registry gave no download".into()))?;
            let integrity = meta["dist"]["integrity"].as_str().ok_or_else(|| Error::Command("the registry gave no checksum".into()))?;
            log("downloading");
            let bytes = download(tarball).await?;
            check_integrity(&bytes, integrity)?;
            log("checksum matches the registry (SHA-512); unpacking without running any scripts");
            unpack_tgz(&bytes, &work.join("pkg"))?.join(modules)
        }
        Source::Archive { url, sha256, modules } => {
            log(&format!("downloading {url}"));
            let bytes = download(url).await?;
            if sha256_hex(&bytes) != sha256.to_lowercase() {
                return Err(Error::Command("the archive's SHA-256 changed since the bot was added; nothing was installed".into()));
            }
            log("checksum matches (SHA-256); unpacking");
            unpack_tgz(&bytes, &work.join("pkg"))?.join(modules)
        }
        Source::Local { path, modules } => {
            log(&format!("reading {path}"));
            PathBuf::from(path).join(modules)
        }
        Source::Git { repo, commit, image, prepare, build, modules } => {
            let src = match github_repo(repo) {
                Some((owner, name)) => {
                    log(&format!("downloading {owner}/{name} at {}", &commit[..12]));
                    let bytes = download(&format!("https://codeload.github.com/{owner}/{name}/tar.gz/{commit}")).await?;
                    unpack_tgz(&bytes, &work.join("src"))?
                }
                None => {
                    log(&format!("fetching {repo} at {} with git", &commit[..12]));
                    let src = work.join("src");
                    std::fs::create_dir_all(&src).map_err(|e| Error::io(&src, e))?;
                    run(crate::proc::command("git").arg("-C").arg(&src).arg("init").arg("-q"), "git init (git is needed for repositories outside GitHub)")?;
                    run(crate::proc::command("git").arg("-C").arg(&src).args(["fetch", "-q", "--depth", "1", repo, commit]), "git fetch")?;
                    run(crate::proc::command("git").arg("-C").arg(&src).args(["checkout", "-q", "FETCH_HEAD"]), "git checkout")?;
                    src
                }
            };
            if let Some(build) = build {
                let image = image.clone().expect("validated");
                let script = match prepare {
                    Some(p) => format!("{p} && {build}"),
                    None => build.clone(),
                };
                log(&format!("building in a throwaway {image} container: {script}"));
                let src2 = src.clone();
                tokio::task::spawn_blocking(move || {
                    let mut cmd = crate::proc::command("docker");
                    cmd.args(["run", "--rm", "-e", "HOME=/tmp", "-w", "/src", "-v"]).arg(format!("{}:/src", src2.display()));
                    if let Some(u) = user_flag() {
                        cmd.args(["--user", &u]);
                    }
                    cmd.args([image.as_str(), "sh", "-c", &script]);
                    run(&mut cmd, "container build (Docker is needed to build this bot)")
                })
                .await
                .map_err(|e| Error::Command(e.to_string()))??;
            }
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
    // Only a bot's own folder, whatever name comes in.
    if !valid_id(id) {
        return Err(Error::Command(format!("no bot {id:?}")));
    }
    let d = bot_dir(id);
    if d.exists() {
        std::fs::remove_dir_all(&d).map_err(|e| Error::io(&d, e))?;
    }
    Ok(())
}

// ---- adding bots ----

/// An id from a name: lowercase, `-` for anything else, common prefixes removed, unique in the catalogue.
pub fn suggest_id(name: &str) -> String {
    let lower = name.to_lowercase();
    let base = lower.trim_start_matches("screeps-bot-").trim_start_matches("screepsbot-").trim_start_matches("screeps-");
    let mut id: String = base.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    id = id.trim_matches('-').split('-').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("-");
    id.truncate(32);
    if id.is_empty() {
        id = "bot".into();
    }
    let taken: Vec<String> = catalogue().into_iter().map(|b| b.id).collect();
    let mut candidate = id.clone();
    let mut n = 2;
    while taken.contains(&candidate) {
        candidate = format!("{id}-{n}");
        n += 1;
    }
    candidate
}

/// The folder with `main.js`: the given one, `dist` or `src`.
fn find_modules(root: &Path) -> Option<String> {
    ["", "dist", "src"].iter().find(|m| root.join(m).join("main.js").is_file()).map(|m| if m.is_empty() { ".".into() } else { m.to_string() })
}

fn package_json(dir: &Path) -> Value {
    std::fs::read_to_string(dir.join("package.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)
}

fn author_of(v: &Value) -> String {
    v["author"]["name"].as_str().or(v["author"].as_str()).unwrap_or("").to_string()
}

/// Works out a catalogue entry from a path or web address: a local folder, an npm package page (or `npm:<name>`),
/// a GitHub repository (optionally `/tree/<ref>`), or a `.tar.gz` URL. The result can be edited before saving.
pub async fn detect(input: &str) -> Result<BotEntry> {
    let input = input.trim();
    let npm_name = input
        .strip_prefix("npm:")
        .or_else(|| input.strip_prefix("https://www.npmjs.com/package/"))
        .map(|s| s.trim_end_matches('/').to_string());
    if let Some(name) = npm_name {
        let v = get_json(&format!("https://registry.npmjs.org/{name}")).await?;
        let latest = v["dist-tags"]["latest"].as_str().ok_or_else(|| Error::Command(format!("{name}: no published version")))?.to_string();
        let m = &v["versions"][&latest];
        let main = m["main"].as_str().unwrap_or("main.js").trim_start_matches("./").to_string();
        let modules = Path::new(&main).parent().map(|p| p.display().to_string()).filter(|p| !p.is_empty()).unwrap_or_else(|| ".".into());
        return Ok(BotEntry {
            id: suggest_id(&name),
            name: name.clone(),
            author: author_of(m),
            license: m["license"].as_str().unwrap_or("unknown").to_string(),
            homepage: m["homepage"].as_str().unwrap_or("").to_string(),
            about: m["description"].as_str().unwrap_or("").to_string(),
            source: Source::Npm { package: name, version: latest, modules },
        });
    }
    if let Some((owner, repo)) = github_repo(input) {
        let info = get_json(&format!("https://api.github.com/repos/{owner}/{repo}")).await?;
        let reference = input.split("/tree/").nth(1).map(|r| r.trim_end_matches('/').to_string()).unwrap_or_else(|| info["default_branch"].as_str().unwrap_or("main").to_string());
        let commit = get_json(&format!("https://api.github.com/repos/{owner}/{repo}/commits/{reference}")).await?["sha"]
            .as_str()
            .ok_or_else(|| Error::Command(format!("no commit for {reference}")))?
            .to_string();
        // What is in the repository decides whether a build is needed.
        let exists = |p: String| {
            let url = format!("https://api.github.com/repos/{owner}/{repo}/contents/{p}?ref={commit}");
            async move { get_json(&url).await.is_ok() }
        };
        let (modules, image, build) = if exists("dist/main.js".into()).await {
            ("dist".to_string(), None, None)
        } else if exists("src/main.js".into()).await {
            ("src".to_string(), None, None)
        } else if exists("main.js".into()).await {
            (".".to_string(), None, None)
        } else if exists("package.json".into()).await {
            ("dist".to_string(), Some("node:20-bookworm".to_string()), Some("npm install --no-audit --no-fund && npm run build".to_string()))
        } else {
            return Err(Error::Command(format!("{owner}/{repo} has no main.js (top folder, dist, src) and no package.json to build from")));
        };
        let license = info["license"]["spdx_id"].as_str().filter(|l| *l != "NOASSERTION").unwrap_or("unknown").to_string();
        return Ok(BotEntry {
            id: suggest_id(&repo),
            name: repo.clone(),
            author: owner.clone(),
            license,
            homepage: format!("https://github.com/{owner}/{repo}"),
            about: info["description"].as_str().unwrap_or("").to_string(),
            source: Source::Git { repo: format!("https://github.com/{owner}/{repo}.git"), commit, modules, image, prepare: None, build },
        });
    }
    if input.starts_with("https://") {
        if !(input.ends_with(".tgz") || input.ends_with(".tar.gz")) {
            return Err(Error::Command("web addresses: an npm package page, a GitHub repository, or a .tar.gz archive".into()));
        }
        let bytes = download(input).await?;
        let sha = sha256_hex(&bytes);
        let tmp = std::env::temp_dir().join(format!("stillsuit-detect-{}", &sha[..12]));
        let _ = std::fs::remove_dir_all(&tmp);
        let root = unpack_tgz(&bytes, &tmp)?;
        let modules = find_modules(&root).ok_or_else(|| Error::Command("no main.js in the archive (looked in the top folder, dist and src)".into()));
        let pkg = package_json(&root);
        let _ = std::fs::remove_dir_all(&tmp);
        let file = input.rsplit('/').next().unwrap_or("bot").trim_end_matches(".tgz").trim_end_matches(".tar.gz").to_string();
        let name = pkg["name"].as_str().map(String::from).unwrap_or(file);
        return Ok(BotEntry {
            id: suggest_id(&name),
            name,
            author: author_of(&pkg),
            license: pkg["license"].as_str().unwrap_or("unknown").to_string(),
            homepage: pkg["homepage"].as_str().unwrap_or("").to_string(),
            about: pkg["description"].as_str().unwrap_or("").to_string(),
            source: Source::Archive { url: input.to_string(), sha256: sha, modules: modules? },
        });
    }
    // A folder on this computer.
    let path = if let Some(rest) = input.strip_prefix("~/") { dirs::home_dir().unwrap_or_default().join(rest) } else { PathBuf::from(input) };
    if !path.is_absolute() || !path.is_dir() {
        return Err(Error::Command(format!("not a folder: {input}")));
    }
    let modules = find_modules(&path).ok_or_else(|| Error::Command("no main.js in the folder (looked in it, dist and src)".into()))?;
    let pkg = package_json(&path);
    let folder = path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_else(|| "bot".into());
    let name = pkg["name"].as_str().map(String::from).unwrap_or(folder);
    Ok(BotEntry {
        id: suggest_id(&name),
        name,
        author: author_of(&pkg),
        license: pkg["license"].as_str().unwrap_or("unknown").to_string(),
        homepage: String::new(),
        about: pkg["description"].as_str().unwrap_or("").to_string(),
        source: Source::Local { path: path.display().to_string(), modules },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tgz(files: &[(&str, &[u8])]) -> Vec<u8> {
        let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        let mut b = tar::Builder::new(gz);
        for (path, data) in files {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            b.append_data(&mut h, path, *data).unwrap();
        }
        b.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn shipped_catalogue_parses() {
        let all: Vec<BotEntry> = SHIPPED.iter().map(|t| parse(t, "shipped").unwrap()).collect();
        assert!(all.iter().any(|b| b.id == "zeswarm" && matches!(b.source, Source::Npm { .. })));
        assert!(all.iter().find(|b| b.id == "tooangel").unwrap().copyleft());
        let overmind = all.iter().find(|b| b.id == "overmind").unwrap();
        assert_eq!(overmind.version(), "5eca49a0d988");
        assert!(overmind.needs_docker());
        assert!(matches!(&overmind.source, Source::Git { commit, .. } if commit.len() == 40), "git needs the full hash");
    }

    #[test]
    fn bad_entries() {
        assert!(parse("id='Bad Id'\nname='x'\nlicense='MIT'\n[source]\nkind='npm'\npackage='p'\nversion='1'\nmodules='src'", "t").is_err());
        assert!(parse("id='x'\nname='x'\nlicense='MIT'\n[source]\nkind='npm'\npackage='p'\nversion='1'\nmodules='../etc'", "t").is_err());
        assert!(parse("id='x'\nname='x'\nlicense='MIT'\n[source]\nkind='git'\nrepo='https://github.com/a/b'\ncommit='abc'\nmodules='dist'", "t").is_err());
        assert!(parse("id='x'\nname='x'\nlicense='MIT'\n[source]\nkind='archive'\nurl='http://x/y.tgz'\nsha256='00'\nmodules='.'", "t").is_err());
        assert!(parse("id='x'\nname='x'\nlicense='MIT'\n[source]\nkind='local'\npath='relative/path'\nmodules='.'", "t").is_err());
    }

    #[test]
    fn user_entry_round_trip() {
        let e = BotEntry {
            id: "mine".into(),
            name: "Mine".into(),
            author: String::new(),
            license: "MIT".into(),
            homepage: String::new(),
            about: String::new(),
            source: Source::Git { repo: "https://github.com/a/b.git".into(), commit: "0".repeat(40), modules: "src".into(), image: None, prepare: None, build: None },
        };
        let text = toml::to_string_pretty(&e).unwrap();
        assert_eq!(parse(&text, "t").unwrap(), e);
        assert!(!e.needs_docker());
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
    fn archives_unpack_to_their_top_folder() {
        let d = tempfile::tempdir().unwrap();
        let root = unpack_tgz(&tgz(&[("package/src/main.js", b"x")]), &d.path().join("a")).unwrap();
        assert!(root.ends_with("package"));
        assert_eq!(find_modules(&root).as_deref(), Some("src"));
        let flat = unpack_tgz(&tgz(&[("main.js", b"x"), ("lib.js", b"y")]), &d.path().join("b")).unwrap();
        assert_eq!(find_modules(&flat).as_deref(), Some("."));
    }

    #[test]
    fn checksums() {
        let data = b"hello";
        let good = format!("sha512-{}", base64::engine::general_purpose::STANDARD.encode(Sha512::digest(data)));
        check_integrity(data, &good).unwrap();
        assert!(check_integrity(b"hellp", &good).is_err());
        assert!(check_integrity(data, "sha1-abc").is_err());
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    }

    #[test]
    fn github_urls_and_ids() {
        assert_eq!(github_repo("https://github.com/TooAngel/screeps"), Some(("TooAngel".into(), "screeps".into())));
        assert_eq!(github_repo("https://github.com/a/b.git"), Some(("a".into(), "b".into())));
        assert_eq!(github_repo("https://github.com/a/b/tree/dev"), Some(("a".into(), "b".into())));
        assert_eq!(github_repo("https://gitlab.com/a/b"), None);
        assert!(suggest_id("screeps-bot-My Bot!").starts_with("my-bot"));
    }

    #[tokio::test]
    async fn local_folder_is_detected() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("dist")).unwrap();
        std::fs::write(d.path().join("dist/main.js"), "x").unwrap();
        std::fs::write(d.path().join("package.json"), r#"{"name":"my-test-bot","license":"MIT","description":"d"}"#).unwrap();
        let e = detect(&d.path().display().to_string()).await.unwrap();
        assert_eq!(e.name, "my-test-bot");
        assert_eq!(e.license, "MIT");
        assert!(matches!(&e.source, Source::Local { modules, .. } if modules == "dist"));
        assert!(detect("/definitely/not/here").await.is_err());
        assert!(detect("https://example.org/page").await.is_err());
    }

    #[test]
    fn an_id_is_no_path() {
        for id in ["", ".", "..", "../servers", "/", "A b"] {
            assert!(!valid_id(id), "{id:?}");
        }
    }
}
