//! The scenario files: the examples, the ones shipped with STILLSUIT and your own; making and editing them.

use std::path::{Path, PathBuf};

use super::Scenario;
use crate::{paths, profile::valid_name, Error, Result};

/// Example scenarios shipped with STILLSUIT, as (file name, content).
pub const EXAMPLES: &[(&str, &str)] = &[
    ("smoke.toml", include_str!("../../../../scenarios/smoke.toml")),
    ("tower-target.toml", include_str!("../../../../scenarios/tower-target.toml")),
    ("towers.js", include_str!("../../../../scenarios/towers.js")),
    ("fresh-start.toml", include_str!("../../../../scenarios/fresh-start.toml")),
    ("raid-drain.toml", include_str!("../../../../scenarios/raid-drain.toml")),
    ("keeper-gap.toml", include_str!("../../../../scenarios/keeper-gap.toml")),
    ("speedrun.toml", include_str!("../../../../scenarios/speedrun.toml")),
    ("duel-near.toml", include_str!("../../../../scenarios/duel-near.toml")),
];

/// Copies the examples into `<config>/scenarios`, keeping files that exist. Returns the files written.
pub fn init_examples() -> Result<Vec<PathBuf>> {
    let dir = paths::config_dir().join("scenarios");
    std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    let mut written = Vec::new();
    for (name, text) in EXAMPLES {
        let p = dir.join(name);
        if !p.exists() {
            std::fs::write(&p, text).map_err(|e| Error::io(&p, e))?;
            written.push(p);
        }
    }
    Ok(written)
}

/// Where the shipped examples are written to be run and read (they live in the program; this is a copy that is
/// refreshed on every listing, never edited).
pub fn shipped_dir() -> PathBuf {
    paths::data_dir().join("scenarios-shipped")
}

/// Writes the shipped examples to [`shipped_dir`] (only files that differ).
pub fn write_shipped() -> Result<PathBuf> {
    let dir = shipped_dir();
    std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    for (name, text) in EXAMPLES {
        let p = dir.join(name);
        if std::fs::read_to_string(&p).ok().as_deref() != Some(*text) {
            std::fs::write(&p, text).map_err(|e| Error::io(&p, e))?;
        }
    }
    Ok(dir)
}

/// A scenario file in the list.
#[derive(Debug)]
pub struct Listed {
    pub path: PathBuf,
    pub scenario: Result<Scenario>,
    /// One of the examples shipped with STILLSUIT (read only).
    pub shipped: bool,
}

fn toml_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return vec![] };
    let mut files: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|e| e == "toml")).collect();
    files.sort();
    files
}

/// Benchmark and duel files of before (`<config>/benchmarks`, `<config>/duels`) become scenarios in [`own_dir`],
/// each once, also when it is deleted later (`<data>/adopted-tests.json` lists those done). The old files are left as
/// they are. Returns the files written.
pub fn adopt_legacy() -> Vec<PathBuf> {
    let specs: Vec<(String, String)> = crate::benchmark::legacy_specs()
        .into_iter()
        .map(|b| (b.name.clone(), b.to_scenario()))
        .chain(crate::duel::legacy_specs().into_iter().map(|d| (d.name.clone(), d.to_scenario())))
        .collect();
    if specs.is_empty() {
        return vec![];
    }
    let list = paths::data_dir().join("adopted-tests.json");
    let mut done: std::collections::BTreeSet<String> = crate::store::read_json(&list);
    let before = done.len();
    let mut written = Vec::new();
    for (name, text) in specs {
        let p = own_dir().join(format!("{name}.toml"));
        if done.contains(&name) {
            continue;
        }
        if !p.exists() {
            if crate::store::write(&p, &text).is_err() {
                continue;
            }
            written.push(p);
        }
        done.insert(name);
    }
    if done.len() != before {
        if let Err(e) = crate::store::write_json(&list, &done) {
            crate::diag::log("error", &format!("the old tests taken over: {e}"));
        }
    }
    written
}

/// The scenarios: yours (`scenarios/` in the config folder), those in the given extra folders, then the shipped
/// examples, except those one of yours replaces (same name or file name).
pub fn list(extra: &[PathBuf]) -> Vec<Listed> {
    adopt_legacy();
    let mut out: Vec<Listed> = std::iter::once(own_dir())
        .chain(extra.iter().cloned())
        .flat_map(|d| toml_files(&d))
        .map(|p| Listed { scenario: Scenario::load(&p), path: p, shipped: false })
        .collect();
    let taken: std::collections::HashSet<String> = out
        .iter()
        .flat_map(|l| [l.scenario.as_ref().ok().map(|s| s.name.clone()), l.path.file_stem().map(|f| f.to_string_lossy().into_owned())])
        .flatten()
        .collect();
    if let Ok(dir) = write_shipped() {
        // Only what ships now: the folder still has the files of earlier versions.
        for p in toml_files(&dir).into_iter().filter(|p| EXAMPLES.iter().any(|(f, _)| p.file_name().is_some_and(|n| n == *f))) {
            let sc = Scenario::load(&p);
            let stem = p.file_stem().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            if taken.contains(&stem) || sc.as_ref().is_ok_and(|s| taken.contains(&s.name)) {
                continue;
            }
            out.push(Listed { path: p, scenario: sc, shipped: true });
        }
    }
    out
}

/// The format in short, shown beside the editor (docs/SCENARIOS.md has it all).
pub const REFERENCE: &str = r#"name = "tower-target"       # letters, digits, - and _
about = "One line on what it tests"
ticks = 300                  # how long to watch
sample_every = 10            # seconds between checks
tick_duration = 200          # ms per tick during the run
deploy = true                # upload the bot picked for the run first
restore = false              # true: put the world back after the run
# On the benchmark server instead (a benchmark or duel; no deploy/restore there):
# place = "bench"            # rooms are "@room1", "@room2", … picked once, reset each run
# rooms = { count = 2, distance = 2 }
# runs = 3                   # the value: median of the passed runs
# score = "RCL"              # a check's value instead of the ticks
# better = "lower"           # or "higher"
# duel = true                # code "@profile" (A) against code "@opponent" (B)
# mods = ["@admon-dev/screepsmod-speedrun"]  # the server mods it plays with
# speedrun = true            # exact ticks from the respawn, a time for every room level

[[player]]                 # another player, any number
name = "Target"
room = "W1N3"
code = "towers.js"           # what plays it: a file next to this one, "@profile"
                             #   (the bot picked for the run) or "@bot:<id>" (a fetched bot)
# bot = "simplebot"          # or, instead of code, a bot AI installed on the server
rcl = 5                      # optional
towers = 2                   # optional: towers with energy
spawn = [25, 25]             # optional: where its first spawn goes
#   Rooms can also be what they are for you, found when it runs: "$my_room" (your best one),
#   "$free_room_near_me", "$my_keeper_room" (a source keeper room your creeps work)
keep = false                 # keep the player afterwards

[[ask]]                      # a value asked at Run and remembered; $raid stands for it in
name = "raid"                #   rooms, steps and expect
question = "How is your bot told to raid?"
default = ""
optional = true              # may stay empty; a step with nothing left is skipped

[[step]]                     # at a tick: one of console or cli
at = 0
console = 'Memory.target = "$free_room_near_me"'
# cli = 'storage.db...'      # server CLI JavaScript; $me is your player's id

[[check]]                    # sampled; all must hold at the end
name = "target towers"
room = "W1N3"
count = { type = "tower", user = "Target" }  # user: me, any, a name
# count = { type = "tower", user = "Target", sum = "store.energy" }  # add up a field instead
expect = "== 0"              # == != < <= > >= with a number or text
stop = true                  # end the run once this holds
# always = true              # must hold at every sample, not only at the end
# instead of count, one of:
#   rcl = true (needs room)   errors = true
#   event = "attack"          console = 'regex'
#   memory = "a.b.c"
"#;

/// Your own scenarios: `<config>/scenarios`. Only files here are changed by the app.
pub fn own_dir() -> PathBuf {
    paths::config_dir().join("scenarios")
}

/// A file name in [`own_dir`]: letters, digits, - and _, ending in .toml or .js.
pub fn valid_file(file: &str) -> bool {
    file.rsplit_once('.').is_some_and(|(stem, ext)| valid_name(stem) && (ext == "toml" || ext == "js"))
}

/// A new scenario's starting point when there is no example to start from.
pub const EMPTY: &str = r#"# What this scenario tests, and how.
name = "NAME"
about = "Deploy, run 100 ticks, no code errors"
ticks = 100              # how long to watch
sample_every = 5         # seconds between checks
deploy = true            # upload the bot picked for the run first

# Players with a bot next to you (optional):
# [[player]]
# name = "Target"
# room = "$free_room_near_me"
# code = "@bot:tooangel"
# rcl = 3

# Console or server CLI commands at a tick (optional):
# [[step]]
# at = 10
# console = 'Memory.test = true'

[[check]]
name = "code errors"
errors = true
expect = "== 0"
"#;

/// The text of a template: "empty", or a shipped example by name ("smoke", "tower-target", …).
pub fn template(name: &str) -> Option<&'static str> {
    if name == "empty" {
        return Some(EMPTY);
    }
    EXAMPLES.iter().find(|(f, _)| f.strip_suffix(".toml") == Some(name)).map(|(_, t)| *t)
}

/// The template names, "empty" first.
pub fn templates() -> Vec<String> {
    std::iter::once("empty".to_string()).chain(EXAMPLES.iter().filter_map(|(f, _)| f.strip_suffix(".toml").map(String::from))).collect()
}

/// The text with its top-level `name = …` set to `name` (added at the top when there is none).
pub fn with_name(text: &str, name: &str) -> String {
    let mut done = false;
    let mut in_table = false;
    let mut out: Vec<String> = text
        .lines()
        .map(|l| {
            let t = l.trim_start();
            if t.starts_with('[') {
                in_table = true;
            }
            if !done && !in_table && t.starts_with("name") && t[4..].trim_start().starts_with('=') {
                done = true;
                format!("name = {}", serde_json::to_string(name).expect("a string"))
            } else {
                l.to_string()
            }
        })
        .collect();
    if !done {
        out.insert(0, format!("name = {}", serde_json::to_string(name).expect("a string")));
    }
    out.join("\n") + "\n"
}

/// Test code files a scenario names (`code = "x.js"`, not "@profile").
pub fn code_files(text: &str) -> Vec<String> {
    let Ok(sc) = toml::from_str::<Scenario>(text) else { return vec![] };
    sc.players.into_iter().filter_map(|p| p.code).filter(|c| c != "@profile").collect()
}

/// Makes a new scenario `<name>.toml` in [`own_dir`] from `text` (its name set to `name`). Test code it names is
/// copied along when missing: from `source_dir` (a copy of a scenario elsewhere) or from the shipped examples.
pub fn create(name: &str, text: &str, source_dir: Option<&Path>) -> Result<PathBuf> {
    if !valid_name(name) {
        return Err(Error::Profile(format!("name {name:?}: letters, digits, - and _")));
    }
    let dir = own_dir();
    std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    let path = dir.join(format!("{name}.toml"));
    if path.exists() {
        return Err(Error::Profile(format!("a scenario file {name}.toml exists already")));
    }
    let text = with_name(text, name);
    for code in code_files(&text) {
        let target = dir.join(&code);
        if target.exists() || !valid_file(&code) {
            continue;
        }
        let from_source = source_dir.and_then(|d| std::fs::read_to_string(d.join(&code)).ok());
        let shipped = EXAMPLES.iter().find(|(f, _)| *f == code).map(|(_, t)| t.to_string());
        if let Some(t) = from_source.or(shipped) {
            std::fs::write(&target, t).map_err(|e| Error::io(&target, e))?;
        }
    }
    std::fs::write(&path, text).map_err(|e| Error::io(&path, e))?;
    Ok(path)
}

/// Checks a scenario's text as the runner would; `Err` holds the message (with line and column for TOML errors).
pub fn check_text(text: &str) -> std::result::Result<(), String> {
    let sc: Scenario = toml::from_str(text).map_err(|e| e.to_string())?;
    sc.validate().map_err(|e| match e {
        Error::Profile(m) => m,
        other => other.to_string(),
    })
}

fn own_file(file: &str) -> Result<PathBuf> {
    if !valid_file(file) {
        return Err(Error::Profile(format!("{file:?}: a file name like tower-target.toml or towers.js")));
    }
    Ok(own_dir().join(file))
}

/// Saves one of your scenario files (TOML or test code).
pub fn save_file(file: &str, text: &str) -> Result<PathBuf> {
    let path = own_file(file)?;
    std::fs::create_dir_all(own_dir()).map_err(|e| Error::io(own_dir(), e))?;
    std::fs::write(&path, text).map_err(|e| Error::io(&path, e))?;
    Ok(path)
}

/// Deletes one of your scenario files (its reports stay).
pub fn delete_file(file: &str) -> Result<()> {
    let path = own_file(file)?;
    std::fs::remove_file(&path).map_err(|e| Error::io(&path, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::Place;

    #[test]
    fn names_and_templates() {
        assert!(valid_file("tower-target.toml") && valid_file("towers.js"));
        assert!(!valid_file("../x.toml") && !valid_file("x.txt") && !valid_file(".toml"));
        let t = with_name("# c\nname = \"old\"\nticks = 5\n[[player]]\nname = \"P\"\n", "new");
        assert!(t.contains("name = \"new\"") && t.contains("name = \"P\""));
        assert!(with_name("ticks = 5\n", "x").starts_with("name = \"x\"\n"));
        for name in templates() {
            let text = with_name(template(&name).unwrap(), "t");
            assert_eq!(check_text(&text), Ok(()), "template {name}");
        }
        assert!(check_text("name = \"x\"\nticks = 0\n").unwrap_err().contains("above 0"));
        assert!(check_text("name = ").unwrap_err().contains("line 1"));
        assert_eq!(code_files(template("tower-target").unwrap()), ["towers.js"]);
    }

    #[test]
    fn create_copies_test_code() {
        let tmp = tempfile::tempdir().unwrap();
        let _env = crate::paths::TEST_ENV.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("STILLSUIT_CONFIG_DIR", tmp.path());
        let p = create("raid", template("tower-target").unwrap(), None).unwrap();
        assert!(Scenario::load(&p).unwrap().name == "raid");
        assert!(own_dir().join("towers.js").exists());
        assert!(create("raid", EMPTY, None).is_err());
        assert!(create("bad name", EMPTY, None).is_err());
        save_file("raid.toml", "x").unwrap();
        assert!(save_file("../raid.toml", "x").is_err());
        delete_file("raid.toml").unwrap();
        assert!(!p.exists());
        std::env::remove_var("STILLSUIT_CONFIG_DIR");
    }

    #[test]
    fn shipped_unless_replaced() {
        let cfg = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let _env = crate::paths::TEST_ENV.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("STILLSUIT_CONFIG_DIR", cfg.path());
        std::env::set_var("STILLSUIT_DATA_DIR", data.path());
        let names = |l: &[Listed]| l.iter().map(|x| (x.scenario.as_ref().unwrap().name.clone(), x.shipped)).collect::<Vec<_>>();
        std::fs::write(write_shipped().unwrap().join("rcl2.toml"), "name = \"rcl2\"\nticks = 1\n").unwrap(); // of an earlier version
        let all = list(&[]);
        let shipped = ["duel-near", "fresh-start", "keeper-gap", "raid-drain", "smoke", "speedrun", "tower-target"];
        assert_eq!(names(&all), shipped.map(|n| (n.to_string(), true)));
        create("smoke", template("smoke").unwrap(), None).unwrap();
        create("mine", EMPTY, None).unwrap();
        let all = list(&[]);
        assert_eq!(
            names(&all),
            [
                ("mine".into(), false),
                ("smoke".into(), false),
                ("duel-near".into(), true),
                ("fresh-start".into(), true),
                ("keeper-gap".into(), true),
                ("raid-drain".into(), true),
                ("speedrun".into(), true),
                ("tower-target".into(), true)
            ]
        );
        // A benchmark file of before becomes one of your scenarios, once; the old file stays.
        let old = cfg.path().join("benchmarks");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("rcl6.toml"), "name='rcl6'\nroom='auto'\ntarget_rcl=6\nmax_ticks=90000\nruns=1").unwrap();
        let all = list(&[]);
        let rcl6 = all.iter().find(|l| l.scenario.as_ref().is_ok_and(|s| s.name == "rcl6")).expect("adopted");
        assert!(!rcl6.shipped && rcl6.scenario.as_ref().unwrap().place == Place::Bench);
        assert!(old.join("rcl6.toml").exists());
        assert!(adopt_legacy().is_empty(), "only once");
        delete_file("rcl6.toml").unwrap();
        assert!(!list(&[]).iter().any(|l| l.path.ends_with("rcl6.toml")), "deleted is deleted");
        std::env::remove_var("STILLSUIT_CONFIG_DIR");
        std::env::remove_var("STILLSUIT_DATA_DIR");
    }
}
