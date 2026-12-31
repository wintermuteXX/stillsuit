//! Console commands: the ones shipped with STILLSUIT (`commands/default.toml`, they only read) and the user's own
//! (`<config>/commands.toml`, part of the settings export). Own commands move between computers or players as a
//! JSON file (`format: "stillsuit-commands"`).
//!
//! Placeholders such as `<room>` are filled in by the app when a command runs, not here.

use serde::{Deserialize, Serialize};

use crate::{paths, Error, Result};

pub const SHIPPED: &str = include_str!("../../../commands/default.toml");
pub const FORMAT: &str = "stillsuit-commands";
const MAX_NAME: usize = 80;
const MAX_CODE: usize = 20_000;
const MAX_COMMANDS: usize = 500;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct Command {
    pub name: String,
    pub code: String,
    /// What it is for, or what to select first.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct CommandFile {
    #[serde(default, rename = "command")]
    pub commands: Vec<Command>,
}

/// The JSON file for import and export.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Exported {
    pub format: String,
    pub version: u32,
    pub commands: Vec<Command>,
}

fn check(cmds: &[Command]) -> Result<()> {
    let bad = |m: String| Error::Profile(format!("console commands: {m}"));
    if cmds.len() > MAX_COMMANDS {
        return Err(bad(format!("more than {MAX_COMMANDS}")));
    }
    for c in cmds {
        if c.name.trim().is_empty() || c.name.len() > MAX_NAME {
            return Err(bad(format!("a name needs 1 to {MAX_NAME} characters ({:?})", c.name)));
        }
        if c.code.trim().is_empty() || c.code.len() > MAX_CODE {
            return Err(bad(format!("{:?} needs code (up to {MAX_CODE} characters)", c.name)));
        }
    }
    Ok(())
}

pub fn parse(text: &str, origin: &str) -> Result<CommandFile> {
    let f: CommandFile = toml::from_str(text).map_err(|e| Error::Config { path: origin.into(), message: e.to_string() })?;
    check(&f.commands)?;
    Ok(f)
}

pub fn shipped() -> Vec<Command> {
    parse(SHIPPED, "commands/default.toml").expect("the shipped commands are checked by a test").commands
}

pub fn path() -> std::path::PathBuf {
    paths::config_dir().join("commands.toml")
}

/// The user's own commands (none when there is no file yet).
pub fn own() -> Result<Vec<Command>> {
    let p = path();
    match std::fs::read_to_string(&p) {
        Ok(t) => Ok(parse(&t, &p.display().to_string())?.commands),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(Error::io(&p, e)),
    }
}

pub fn save_in(dir: &std::path::Path, cmds: &[Command]) -> Result<()> {
    check(cmds)?;
    let text = toml::to_string(&CommandFile { commands: cmds.to_vec() }).map_err(|e| Error::Profile(e.to_string()))?;
    std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    let p = dir.join("commands.toml");
    std::fs::write(&p, format!("# Your own console commands (STILLSUIT, Room View tab → console → Commands).\n\n{text}")).map_err(|e| Error::io(&p, e))
}

pub fn save(cmds: &[Command]) -> Result<()> {
    save_in(&paths::config_dir(), cmds)
}

pub fn export(cmds: &[Command]) -> Result<String> {
    serde_json::to_string_pretty(&Exported { format: FORMAT.into(), version: 1, commands: cmds.to_vec() }).map_err(|e| Error::Profile(e.to_string()))
}

/// Reads an exported file and checks it.
pub fn import(text: &str) -> Result<Vec<Command>> {
    let e: Exported = serde_json::from_str(text).map_err(|e| Error::Profile(format!("not a STILLSUIT commands file: {e}")))?;
    if e.format != FORMAT {
        return Err(Error::Profile(format!("not a STILLSUIT commands file (format {:?})", e.format)));
    }
    check(&e.commands)?;
    Ok(e.commands)
}

/// Adds imported commands to the own ones: one with a name already there replaces it, the others are added.
/// Returns how many were added and how many replaced.
pub fn merge(own: &mut Vec<Command>, imported: Vec<Command>) -> (usize, usize) {
    let (mut added, mut replaced) = (0, 0);
    for c in imported {
        if let Some(o) = own.iter_mut().find(|o| o.name == c.name) {
            if *o != c {
                *o = c;
                replaced += 1;
            }
        } else {
            own.push(c);
            added += 1;
        }
    }
    (added, replaced)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(name: &str, code: &str) -> Command {
        Command { name: name.into(), code: code.into(), about: String::new() }
    }

    #[test]
    fn shipped_commands_read() {
        let s = shipped();
        assert!(s.len() >= 10);
        for c in &s {
            // Nothing shipped changes the game.
            for w in ["suicide", "destroy", "unclaim", ".transfer(", "deal(", "createOrder", "cancelOrder", "Memory.creeps = ", "delete "] {
                assert!(!c.code.contains(w), "{} uses {w}", c.name);
            }
        }
    }

    #[test]
    fn save_export_import_merge() {
        let d = tempfile::tempdir().unwrap();
        let mine = vec![cmd("a", "Game.time"), cmd("b", "Game.cpu.bucket")];
        save_in(d.path(), &mine).unwrap();
        let back = parse(&std::fs::read_to_string(d.path().join("commands.toml")).unwrap(), "x").unwrap().commands;
        assert_eq!(back, mine);

        let text = export(&mine).unwrap();
        let got = import(&text).unwrap();
        assert_eq!(got, mine);
        let mut own = vec![cmd("a", "old"), cmd("c", "x")];
        assert_eq!(merge(&mut own, got), (1, 1));
        assert_eq!(own.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["a", "c", "b"]);
        assert_eq!(own[0].code, "Game.time");

        assert!(import(r#"{"format":"other","version":1,"commands":[]}"#).is_err());
        assert!(import(r#"{"format":"stillsuit-commands","version":1,"commands":[{"name":"","code":"x"}]}"#).is_err());
        assert!(save_in(d.path(), &[cmd("x", "  ")]).is_err());
    }
}
