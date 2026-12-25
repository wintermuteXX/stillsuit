//! Server mods of the local servers STILLSUIT runs: which ones a server's launcher config (`config.yml`) names, and
//! the ones to choose from. The choice comes from the shipped links ("Server mods"), so there is one list to keep.

use serde::Serialize;

use crate::{links, Error, Result};

/// Always there: password login (code upload) and the server console STILLSUIT works with.
pub const BASE: [&str; 2] = ["screepsmod-auth", "screepsmod-admin-utils"];
/// The usual setup of the community's speedruns: no invaders, no strongholds, no NPC bots. Others do the same
/// ([`is_speedrun`]); a benchmark can be run with one of them instead.
pub const SPEEDRUN: &str = "@admon-dev/screepsmod-speedrun";

/// A mod to choose for a new server.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ModChoice {
    /// Its npm package.
    pub name: String,
    pub about: String,
    pub url: String,
    /// Still maintained or in use; the others are older.
    pub active: bool,
    /// Always installed.
    pub base: bool,
    /// What to know before choosing it.
    pub needs: Option<String>,
}

/// Mods that do nothing useful until something else is set up.
fn needs(name: &str) -> Option<&'static str> {
    Some(match name {
        "screepsmod-history" => "needs plenty of disk space",
        "screepsmod-telegram" => "needs a Telegram bot token in the server's settings",
        "screepsmod-prometheus" => "needs a Prometheus that reads it",
        "@open-screeps/screepsmod-speedrun" => "a code upload restarts the world once you have a room; not tried with STILLSUIT yet",
        _ => return None,
    })
}

/// The npm package a link points to.
fn package(url: &str) -> Option<&str> {
    url.strip_prefix("https://www.npmjs.com/package/").filter(|n| valid(n))
}

/// The mods to choose from: the base ones, then the active ones, then the older ones. Archived ones are left out
/// (most of them are part of screepsmod-admin-utils now).
pub fn choices() -> Vec<ModChoice> {
    let groups = links::parse(links::SHIPPED, "links/default.toml").map(|f| f.groups).unwrap_or_default();
    let mut out: Vec<ModChoice> = groups
        .iter()
        .flat_map(|g| &g.links)
        .filter_map(|l| Some((package(&l.url)?, l)))
        .filter(|(n, l)| (n.contains("screepsmod-") || n.contains("/mod-")) && !l.tags.iter().any(|t| t == "archive"))
        // A second admin-utils beside the base one would collide.
        .filter(|(n, _)| *n != "@admon-dev/screepsmod-admin-utils")
        .map(|(n, l)| ModChoice {
            name: n.into(),
            about: l.about.clone(),
            url: l.url.clone(),
            active: l.tags.iter().any(|t| t == "active"),
            base: BASE.contains(&n),
            needs: needs(n).map(String::from),
        })
        .collect();
    for (i, b) in BASE.iter().enumerate() {
        if !out.iter().any(|m| m.name == *b) {
            let about = if i == 0 { "Password login, needed for code upload." } else { "Tick rate, world management, server console." };
            out.push(ModChoice { name: b.to_string(), about: about.into(), url: format!("https://www.npmjs.com/package/{b}"), active: true, base: true, needs: None });
        }
    }
    out.sort_by_key(|m| (!m.base, !m.active));
    out
}

/// An npm package name (`name` or `@scope/name`): what the launcher installs, so nothing else gets into the config.
pub fn valid(name: &str) -> bool {
    let part = |p: &str| {
        p.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
            && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.'))
    };
    name.len() <= 214
        && match name.strip_prefix('@') {
            Some(rest) => rest.split_once('/').is_some_and(|(s, n)| part(s) && part(n)),
            None => part(name),
        }
}

/// The base mods and the given ones, each once.
pub fn with_base(mods: &[String]) -> Result<Vec<String>> {
    if let Some(bad) = mods.iter().find(|m| !valid(m)) {
        return Err(Error::Profile(format!("mod {bad:?}: the name of an npm package, e.g. screepsmod-history")));
    }
    let mut out: Vec<String> = BASE.iter().map(|b| b.to_string()).collect();
    for m in mods {
        if !out.contains(m) {
            out.push(m.clone());
        }
    }
    Ok(out)
}

fn item(text: &str) -> Option<String> {
    let t = text.trim();
    let t = match t.chars().next()? {
        q @ ('"' | '\'') => t[1..].split(q).next()?,
        _ => t.split(" #").next()?.trim(),
    };
    (!t.is_empty()).then(|| t.to_string())
}

/// The lines of the `mods:` block in a launcher config: (first line, line after the last one).
fn block(lines: &[&str]) -> Option<(usize, usize)> {
    let start = lines.iter().position(|l| l.starts_with("mods:"))?;
    let len = lines[start + 1..].iter().take_while(|l| l.starts_with([' ', '-', '\t'])).count();
    Some((start, start + 1 + len))
}

/// The mods a launcher config names, in order (`mods:` as a list, or as `[a, b]`).
pub fn of_config(config: &str) -> Vec<String> {
    let lines: Vec<&str> = config.lines().collect();
    let Some((start, end)) = block(&lines) else { return vec![] };
    if let Some(inline) = lines[start]["mods:".len()..].trim().strip_prefix('[') {
        return inline.split(']').next().unwrap_or("").split(',').filter_map(item).collect();
    }
    lines[start + 1..end].iter().filter_map(|l| l.trim_start().strip_prefix("- ")).filter_map(item).collect()
}

/// The config with exactly these mods; everything else in it stays.
pub fn set_in_config(config: &str, mods: &[String]) -> String {
    let lines: Vec<&str> = config.lines().collect();
    let mut new: Vec<String> = vec!["mods:".into()];
    new.extend(mods.iter().map(|m| if m.starts_with('@') { format!("  - \"{m}\"") } else { format!("  - {m}") }));
    let mut out: Vec<String> = Vec::new();
    match block(&lines) {
        Some((start, end)) => {
            out.extend(lines[..start].iter().map(|l| l.to_string()));
            out.append(&mut new);
            out.extend(lines[end..].iter().map(|l| l.to_string()));
        }
        None => {
            out.extend(lines.iter().map(|l| l.to_string()));
            out.append(&mut new);
        }
    }
    out.join("\n") + "\n"
}

/// One of the speedrun setups: `screepsmod-speedrun` of whoever, or a fork of it.
pub fn is_speedrun(name: &str) -> bool {
    valid(name) && name.contains("screepsmod-") && name.ends_with("-speedrun")
}

/// The mods with `choice` as the speedrun setup, in the place of the one that is there. A test without one keeps its
/// mods: it does not want that setup.
pub fn swap_speedrun(mods: &[String], choice: &str) -> Result<Vec<String>> {
    if !is_speedrun(choice) {
        return Err(Error::Profile(format!("{choice:?} is no speedrun mod (…/screepsmod-speedrun)")));
    }
    Ok(mods.iter().map(|m| if is_speedrun(m) { choice.to_string() } else { m.clone() }).collect())
}

/// The same mods, in any order.
pub fn same(a: &[String], b: &[String]) -> bool {
    let sorted = |x: &[String]| {
        let mut v = x.to_vec();
        v.sort();
        v
    };
    sorted(a) == sorted(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn reads_and_sets_the_mods_of_a_config() {
        let t = crate::server::CONFIG_TEMPLATE;
        assert_eq!(of_config(t), s(&BASE), "comments behind a name are not part of it");
        let want = with_base(&s(&[SPEEDRUN, "screepsmod-auth"])).unwrap();
        let new = set_in_config(t, &want);
        assert_eq!(of_config(&new), s(&["screepsmod-auth", "screepsmod-admin-utils", SPEEDRUN]));
        assert!(new.contains(&format!("- \"{SPEEDRUN}\"")), "a scoped name needs quotes in YAML");
        assert!(new.contains("serverConfig:\n  tickRate: 1000"), "the rest stays: {new}");
        assert_eq!(set_in_config(&new, &want), new);
        assert_eq!(of_config("steamKey: x\nmods: ['a', b]\nbots: {}\n"), s(&["a", "b"]));
        assert_eq!(of_config("mods: []\n"), Vec::<String>::new());
        assert_eq!(of_config("mods:\n- a\n- '@x/b' # why\nbots:\n  c: d\n"), s(&["a", "@x/b"]));
        assert_eq!(of_config(&set_in_config("serverConfig:\n  tickRate: 5\n", &want)), want);
    }

    #[test]
    fn only_package_names() {
        assert!(valid("screepsmod-auth") && valid("@admon-dev/screepsmod-speedrun"));
        for bad in ["", "a b", "a\nb", "../x", "@x", "@x/", "x/y", "a: b", "A", "https://x.y/z"] {
            assert!(!valid(bad), "{bad:?}");
        }
        assert!(with_base(&s(&["x\nbots:"])).is_err());
    }

    #[test]
    fn choices_put_the_base_first() {
        let c = choices();
        assert!(c[0].base && c[1].base && !c[2].base);
        assert!(c.iter().filter(|m| m.active).count() >= 10);
        assert!(c.iter().any(|m| m.name == SPEEDRUN && m.active));
        assert!(!c.iter().any(|m| m.name == "screepsmod-tickrate"), "archived");
    }

    #[test]
    fn another_speedrun_setup() {
        let other = "screepsmod-server-speedrun";
        assert_eq!(swap_speedrun(&s(&["screepsmod-market", SPEEDRUN]), other).unwrap(), s(&["screepsmod-market", other]));
        assert_eq!(swap_speedrun(&s(&["screepsmod-market"]), other).unwrap(), s(&["screepsmod-market"]));
        assert!(swap_speedrun(&[], "screepsmod-market").is_err());
        assert_eq!(choices().iter().filter(|m| is_speedrun(&m.name)).count(), 3, "admon's, its fork, open-screeps'");
    }
}
