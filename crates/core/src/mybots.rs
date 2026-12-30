//! Your own bots: a name, the folder with the built code (`main.js` and other modules) and an optional build
//! command. Apart from profiles (server and login): scenarios, benchmarks and deploy pick a bot, one of these or a
//! fetched catalogue bot ([`BotRef`]). Stored in `<config>/mybots.toml`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{
    bots,
    deploy::{self, GitInfo},
    paths,
    profile::{valid_name, Profiles},
    Error, Result,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MyBot {
    pub name: String,
    /// Folder with the built code that goes up.
    pub dir: PathBuf,
    /// Run before each upload, in the git repository root of `dir` (e.g. `npm run build`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
struct File {
    #[serde(default, rename = "bot")]
    bots: Vec<MyBot>,
}

pub fn path() -> PathBuf {
    paths::config_dir().join("mybots.toml")
}

/// Your bots, by name. Code folders that profiles had before are taken over first (see [`adopt_from_profiles`]).
/// None when the file has a mistake; [`load`] says which.
pub fn list() -> Vec<MyBot> {
    load().unwrap_or_else(|e| {
        crate::diag::log("error", &e.to_string());
        vec![]
    })
}

/// As [`list`], or what is wrong with the file. Whoever writes the bots back starts here: an unreadable file taken
/// for an empty one would lose them all.
pub fn load() -> Result<Vec<MyBot>> {
    adopt_from_profiles();
    read()
}

fn read() -> Result<Vec<MyBot>> {
    let path = path();
    let mut v = match std::fs::read_to_string(&path) {
        Ok(t) => toml::from_str::<File>(&t).map_err(|e| Error::Config { path, message: e.to_string() })?.bots,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
        Err(e) => return Err(Error::io(path, e)),
    };
    v.sort_by_key(|b| b.name.to_lowercase());
    Ok(v)
}

fn write(bots: &[MyBot]) -> Result<()> {
    let text = toml::to_string(&File { bots: bots.to_vec() }).map_err(|e| Error::Command(e.to_string()))?;
    crate::store::write(&path(), &text)
}

pub fn get(name: &str) -> Option<MyBot> {
    list().into_iter().find(|b| b.name == name)
}

/// Adds or changes a bot; with `original` set to another name, renames it (profiles pointing at it follow).
pub fn save(original: Option<&str>, bot: MyBot) -> Result<()> {
    if !valid_name(&bot.name) {
        return Err(Error::Profile(format!("bot name {:?}: letters, digits, - and _", bot.name)));
    }
    if bot.dir.as_os_str().is_empty() {
        return Err(Error::Profile("a bot needs its code folder".into()));
    }
    let mut all = load()?;
    let old = original.unwrap_or(&bot.name).to_string();
    if old != bot.name && all.iter().any(|b| b.name == bot.name) {
        return Err(Error::Profile(format!("a bot {} exists already", bot.name)));
    }
    all.retain(|b| b.name != old && b.name != bot.name);
    all.push(bot.clone());
    write(&all)?;
    if old != bot.name {
        let mut profiles = Profiles::load()?;
        let mut changed = false;
        for p in profiles.profiles.values_mut().filter(|p| p.bot.as_deref() == Some(&old)) {
            p.bot = Some(bot.name.clone());
            changed = true;
        }
        if changed {
            profiles.save()?;
        }
    }
    Ok(())
}

/// Removes a bot (its folder is not touched); profiles that suggested it for deploy suggest none.
pub fn remove(name: &str) -> Result<()> {
    let mut all = load()?;
    let before = all.len();
    all.retain(|b| b.name != name);
    if all.len() == before {
        return Err(Error::Profile(format!("no bot {name}")));
    }
    write(&all)?;
    let mut profiles = Profiles::load()?;
    let mut changed = false;
    for p in profiles.profiles.values_mut().filter(|p| p.bot.as_deref() == Some(name)) {
        p.bot = None;
        changed = true;
    }
    if changed {
        profiles.save()?;
    }
    Ok(())
}

/// A name for a bot from its folder: the git repository's folder name (`~/projects/mybot/dist` → `mybot`).
fn name_for(dir: &Path) -> String {
    // Outside git: a build folder's parent (`…/mybot/dist` → `mybot`), else the folder.
    let built = dir.file_name().is_some_and(|f| ["dist", "build", "out", "lib", "bundle"].contains(&f.to_string_lossy().as_ref()));
    let fallback = if built { dir.parent().unwrap_or(dir) } else { dir };
    let root = deploy::repo_root(dir).unwrap_or_else(|| fallback.to_path_buf());
    let raw = root.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let clean: String = raw.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    if valid_name(&clean) {
        clean
    } else {
        "my-bot".into()
    }
}

/// Before bots were their own thing, a profile had a code folder and build command. Each such profile gets a bot
/// for it (the same folder and command make one bot, named after the repository), suggested for its deploy; the
/// profile's own fields are cleared. Runs on every listing; does nothing once done.
pub fn adopt_from_profiles() {
    let Ok(mut profiles) = Profiles::load() else { return };
    if !profiles.profiles.values().any(|p| p.code_dir.is_some()) {
        return;
    }
    // With a mistake in the file, the profiles keep their folders until it is put right.
    let Ok(mut bots) = read() else { return };
    for p in profiles.profiles.values_mut() {
        let Some(dir) = p.code_dir.take() else { continue };
        let build = p.build_command.take();
        // The profile's own bot with this folder (the wizard saving again, maybe with another build command).
        if let Some(b) = bots.iter_mut().find(|b| p.bot.as_deref() == Some(b.name.as_str()) && b.dir == dir) {
            b.build = build;
            continue;
        }
        let name = match bots.iter().find(|b| b.dir == dir && b.build == build) {
            Some(b) => b.name.clone(),
            None => {
                let base = name_for(&dir);
                let name = (1..100).map(|i| if i == 1 { base.clone() } else { format!("{base}-{i}") }).find(|n| !bots.iter().any(|b| &b.name == n)).unwrap_or(base);
                bots.push(MyBot { name: name.clone(), dir, build });
                name
            }
        };
        p.bot.get_or_insert(name);
    }
    // Bots first: if saving them fails, the profiles keep their folders and this runs again next time.
    if write(&bots).is_ok() {
        if let Err(e) = profiles.save() {
            crate::diag::log("error", &format!("taking over code folders from profiles: {e}"));
        }
    }
}

/// What plays: one of your bots, or a fetched bot from the catalogue.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BotRef {
    Mine(String),
    Catalogue(String),
}

impl BotRef {
    /// `mine:<name>` or `bot:<id>`; the older `@profile:<name>` and a bare catalogue id are read too.
    pub fn parse(s: &str) -> Result<Self> {
        if let Some(n) = s.strip_prefix("mine:").or_else(|| s.strip_prefix("@mine:")) {
            return if valid_name(n) { Ok(BotRef::Mine(n.into())) } else { Err(Error::Profile(format!("bot name {n:?}"))) };
        }
        let id = s.strip_prefix("bot:").or_else(|| s.strip_prefix("@bot:")).unwrap_or(s);
        if bots::valid_id(id) {
            Ok(BotRef::Catalogue(id.into()))
        } else {
            Err(Error::Profile(format!("not a bot: {s:?} (mine:<name> or bot:<id>)")))
        }
    }

    pub fn key(&self) -> String {
        match self {
            BotRef::Mine(n) => format!("mine:{n}"),
            BotRef::Catalogue(id) => format!("bot:{id}"),
        }
    }
}

/// A bot's code, ready to upload.
pub struct Code {
    pub modules: Map<String, Value>,
    pub bytes: usize,
    /// How it is shown: the bot's name, or the catalogue entry's name.
    pub label: String,
    /// What version: of your bot the one in its `package.json` and the git commit (see [`own_version`]), or the
    /// catalogue bot's version.
    pub version: String,
    pub git: Option<GitInfo>,
    /// Your bot (its own code), not one from the catalogue.
    pub mine: bool,
}

/// The version of your bot as results show it: `0.2.0 (abc1234)`, `+` after the commit when files are changed; without
/// a version in `package.json` only the commit, without git only the version.
fn own_version(package: Option<&str>, git: Option<&GitInfo>) -> String {
    let commit = git.map(|g| format!("{}{}", g.commit, if g.dirty { "+" } else { "" }));
    match (package, commit) {
        (Some(v), Some(c)) => format!("{v} ({c})"),
        (Some(v), None) => v.to_string(),
        (None, Some(c)) => c,
        (None, None) => "no git".into(),
    }
}

/// `version` of the nearest `package.json` at or above the code folder, not above its git repository (without one,
/// only the folder and its parent: a `package.json` further up belongs to something else).
fn package_version(dir: &Path) -> Option<String> {
    let root = deploy::repo_root(dir);
    for (i, d) in dir.ancestors().enumerate() {
        if let Ok(text) = std::fs::read_to_string(d.join("package.json")) {
            // One without a version (`{"type": "commonjs"}` beside the built code) does not count
            let v: Value = serde_json::from_str(&text).unwrap_or_default();
            if let Some(v) = v["version"].as_str().map(str::trim).filter(|v| !v.is_empty()) {
                return Some(v.to_string());
            }
        }
        if root.as_deref().map_or(i >= 1, |r| r == d) {
            break;
        }
    }
    None
}

/// Builds (your bot, when it has a build command) and collects a bot's code. `log` gets the build step.
pub async fn code(bot: &BotRef, log: &mut (dyn FnMut(&str) + Send)) -> Result<Code> {
    match bot {
        BotRef::Mine(name) => {
            let b = get(name).ok_or_else(|| Error::Profile(format!("no bot {name} (Bots → My bots)")))?;
            if let Some(cmd) = &b.build {
                log(&format!("building {name}: {cmd}"));
                let (d, c) = (b.dir.clone(), cmd.clone());
                tokio::task::spawn_blocking(move || deploy::build(&d, &c)).await.map_err(|e| Error::Command(e.to_string()))??;
            }
            let bundle = deploy::collect(&b.dir)?;
            let git = deploy::git_info(&b.dir);
            let version = own_version(package_version(&b.dir).as_deref(), git.as_ref());
            Ok(Code { modules: bundle.modules, bytes: bundle.bytes, label: name.clone(), version, git, mine: true })
        }
        BotRef::Catalogue(id) => {
            let entry = bots::find(id)?;
            let inst = bots::installed(id).ok_or_else(|| Error::Profile(format!("bot {id} is not fetched yet; get it in the Bots tab")))?;
            let modules = bots::load_modules(id)?;
            Ok(Code { bytes: inst.bytes, modules, label: entry.name, version: inst.version, git: None, mine: false })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{Kind, Profile};

    #[test]
    fn refs() {
        assert_eq!(BotRef::parse("mine:screeps-ts").unwrap(), BotRef::Mine("screeps-ts".into()));
        assert_eq!(BotRef::parse("bot:overmind").unwrap(), BotRef::Catalogue("overmind".into()));
        assert_eq!(BotRef::parse("overmind").unwrap(), BotRef::Catalogue("overmind".into()));
        assert!(BotRef::parse("mine:bad name").is_err());
        assert_eq!(BotRef::Mine("x".into()).key(), "mine:x");
    }

    #[test]
    fn own_versions() {
        let git = |dirty| GitInfo { commit: "abc1234".into(), subject: String::new(), dirty };
        assert_eq!(own_version(Some("0.2.0"), Some(&git(false))), "0.2.0 (abc1234)");
        assert_eq!(own_version(Some("0.2.0"), Some(&git(true))), "0.2.0 (abc1234+)");
        assert_eq!(own_version(None, Some(&git(true))), "abc1234+");
        assert_eq!(own_version(Some("0.2.0"), None), "0.2.0");
        assert_eq!(own_version(None, None), "no git");
    }

    #[test]
    fn package_versions() {
        let tmp = tempfile::tempdir().unwrap();
        let dist = tmp.path().join("bot").join("dist");
        std::fs::create_dir_all(&dist).unwrap();
        assert_eq!(package_version(&dist), None);
        // Two folders up without git: not this bot's
        std::fs::write(tmp.path().join("package.json"), r#"{"version":"9.9.9"}"#).unwrap();
        assert_eq!(package_version(&dist), None);
        std::fs::write(tmp.path().join("bot").join("package.json"), r#"{"name":"b","version":"0.2.0"}"#).unwrap();
        assert_eq!(package_version(&dist).as_deref(), Some("0.2.0"));
        std::fs::write(dist.join("package.json"), r#"{"type":"commonjs"}"#).unwrap();
        assert_eq!(package_version(&dist).as_deref(), Some("0.2.0"));
    }

    #[test]
    fn adopt_save_rename_remove() {
        let cfg = tempfile::tempdir().unwrap();
        let code = tempfile::tempdir().unwrap();
        let dist = code.path().join("my bot").join("dist");
        std::fs::create_dir_all(&dist).unwrap();
        let _env = crate::paths::TEST_ENV.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("STILLSUIT_CONFIG_DIR", cfg.path());
        let mut profiles = Profiles::default();
        let with_code = Profile { code_dir: Some(dist.clone()), build_command: Some("npm run build".into()), ..Profile::local_default() };
        profiles.insert("local", with_code.clone()).unwrap();
        profiles.insert("other", with_code).unwrap();
        profiles.insert("mmo", Profile { kind: Kind::Mmo, url: "https://screeps.com".into(), ..Profile::local_default() }).unwrap();
        profiles.save().unwrap();

        // Both profiles had the same folder and command: one bot, named after the folder above dist (no git here).
        let all = list();
        assert_eq!(all.len(), 1, "{all:?}");
        if deploy::repo_root(&dist).is_none() {
            assert_eq!(all[0].name, "my-bot");
        }
        let name = all[0].name.clone();
        assert_eq!(all[0].build.as_deref(), Some("npm run build"));
        let p = Profiles::load().unwrap();
        assert!(p.profiles.values().all(|p| p.code_dir.is_none() && p.build_command.is_none()));
        assert_eq!(p.profiles["local"].bot.as_deref(), Some(name.as_str()));
        assert_eq!(p.profiles["mmo"].bot, None);

        // Saved again with another build command (the wizard does that): the same bot changes.
        let mut profiles = Profiles::load().unwrap();
        profiles.profiles.get_mut("local").unwrap().code_dir = Some(dist.clone());
        profiles.profiles.get_mut("local").unwrap().build_command = Some("make".into());
        profiles.save().unwrap();
        let all = list();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].build.as_deref(), Some("make"));

        save(Some(&name), MyBot { name: "renamed".into(), dir: dist.clone(), build: None }).unwrap();
        assert_eq!(Profiles::load().unwrap().profiles["other"].bot.as_deref(), Some("renamed"));
        assert!(save(None, MyBot { name: "bad name".into(), dir: dist.clone(), build: None }).is_err());
        remove("renamed").unwrap();
        assert!(list().is_empty());
        assert_eq!(Profiles::load().unwrap().profiles["local"].bot, None);
        std::env::remove_var("STILLSUIT_CONFIG_DIR");
    }

    #[test]
    fn a_mistake_in_the_file_costs_no_bot() {
        let cfg = tempfile::tempdir().unwrap();
        let _env = crate::paths::TEST_ENV.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("STILLSUIT_CONFIG_DIR", cfg.path());
        let text = "[[bot]]\nname = \"a\"\ndir = \"/a\"\n\n[[bot]]\nname = \"b\"\ndir = /b\n";
        std::fs::write(path(), text).unwrap();
        let e = save(None, MyBot { name: "c".into(), dir: "/c".into(), build: None }).unwrap_err().to_string();
        assert!(e.contains("mybots.toml") && e.contains("line 7"), "{e}");
        assert!(remove("a").is_err());
        assert_eq!(std::fs::read_to_string(path()).unwrap(), text, "the file is as it was");
        std::fs::write(path(), text.replace("/b\n", "\"/b\"\n")).unwrap();
        save(None, MyBot { name: "c".into(), dir: "/c".into(), build: None }).unwrap();
        assert_eq!(list().iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
        std::env::remove_var("STILLSUIT_CONFIG_DIR");
    }
}
