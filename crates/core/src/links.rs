//! The Links tab: a shipped list (`links/default.toml`) plus the user's own (`<config>/links.toml`). Only https
//! links; a user group with the same name as a shipped one gets its links added.

use serde::{Deserialize, Serialize};

use crate::{paths, Error, Result};

pub const SHIPPED: &str = include_str!("../../../links/default.toml");

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub about: String,
    /// `tip`, `active`, `archive` or a language such as `TS`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub name: String,
    #[serde(default, alias = "link")] // [[link]] in the file, `links` in the UI
    pub links: Vec<Link>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct LinkFile {
    #[serde(default, rename(deserialize = "group"))]
    pub groups: Vec<Group>,
}

pub fn parse(text: &str, origin: &str) -> Result<LinkFile> {
    let f: LinkFile = toml::from_str(text).map_err(|e| Error::Config { path: origin.into(), message: e.to_string() })?;
    for g in &f.groups {
        for l in &g.links {
            if !l.url.starts_with("https://") {
                return Err(Error::Config { path: origin.into(), message: format!("{}: only https links ({})", l.title, l.url) });
            }
        }
    }
    Ok(f)
}

pub fn user_path() -> std::path::PathBuf {
    paths::config_dir().join("links.toml")
}

/// Shipped and user links merged. A broken user file is reported, the shipped list still shows.
pub fn load() -> (Vec<Group>, Option<String>) {
    let mut groups = parse(SHIPPED, "links/default.toml").map(|f| f.groups).unwrap_or_default();
    let mut problem = None;
    if let Ok(text) = std::fs::read_to_string(user_path()) {
        match parse(&text, &user_path().display().to_string()) {
            Ok(user) => {
                for g in user.groups {
                    match groups.iter_mut().find(|x| x.name == g.name) {
                        Some(existing) => existing.links.extend(g.links),
                        None => groups.push(g),
                    }
                }
            }
            Err(e) => problem = Some(e.to_string()),
        }
    }
    (groups, problem)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_list_is_valid() {
        let f = parse(SHIPPED, "shipped").unwrap();
        assert!(f.groups.len() >= 3);
        assert!(f.groups.len() >= 8);
        assert!(f.groups.iter().flat_map(|g| &g.links).count() >= 100);
        let mut urls: Vec<&str> = f.groups.iter().flat_map(|g| &g.links).map(|l| l.url.as_str()).collect();
        let all = urls.len();
        urls.sort();
        urls.dedup();
        assert_eq!(urls.len(), all, "no link twice");
    }

    #[test]
    fn serialises_as_links_for_the_ui() {
        let f = parse(SHIPPED, "shipped").unwrap();
        let v = serde_json::to_value(&f.groups[0]).unwrap();
        assert!(v["links"].is_array(), "the UI reads `links`, TOML files write `link`");
    }

    #[test]
    fn only_https() {
        let bad = "[[group]]\nname='x'\n[[group.link]]\ntitle='t'\nurl='http://example.org'";
        assert!(parse(bad, "t").unwrap_err().to_string().contains("only https"));
        let js = "[[group]]\nname='x'\n[[group.link]]\ntitle='t'\nurl='javascript:alert(1)'";
        assert!(parse(js, "t").is_err());
    }
}
