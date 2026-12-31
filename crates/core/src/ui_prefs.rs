//! What the user chose to see, in `<config>/ui.toml`: which tabs are hidden (any but Settings), their own tabs (a web
//! page by name and https address) and the widgets on top of the Room View tab.

use serde::{Deserialize, Serialize};

use crate::{paths, Error, Result};

/// Tabs that may be hidden: all but Settings (the way back to showing them).
/// (The last ones are tabs of before.)
pub const HIDEABLE: &[&str] = &[
    "control", "empire", "power", "world", "history", "memory", "market", "rankings", "speedrun", "scenario", "duel", "bots", "links", "api", "scenarios", "highscores",
    "tests",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct CustomTab {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "lowercase")]
pub enum WidgetKind {
    Server,
    Requests,
    Gcl,
    Gpl,
    Credits,
    /// Pixels, CPU unlocks and access keys.
    Items,
    Cpu,
    Memory,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "lowercase")]
pub enum WidgetView {
    #[default]
    Now,
    Average,
    Graph,
}

/// A widget on top of the Room View tab.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct Widget {
    pub kind: WidgetKind,
    /// CPU and memory only: the last value, the average or a graph of the last `ticks`.
    #[serde(default)]
    pub view: WidgetView,
    #[serde(default = "default_ticks")]
    pub ticks: u32,
}

fn default_ticks() -> u32 {
    100
}

/// How far back an average or a graph may go (the app keeps that many ticks).
const TICKS: std::ops::RangeInclusive<u32> = 2..=1000;
const MAX_WIDGETS: usize = 16;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct UiPrefs {
    #[serde(default)]
    pub hidden: Vec<String>,
    #[serde(default)]
    pub tabs: Vec<CustomTab>,
    /// The widgets in their order; none: the usual ones (an empty list shows none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub widgets: Option<Vec<Widget>>,
}

pub fn path() -> std::path::PathBuf {
    paths::config_dir().join("ui.toml")
}

impl UiPrefs {
    pub fn validate(&self) -> std::result::Result<(), String> {
        if let Some(h) = self.hidden.iter().find(|h| !HIDEABLE.contains(&h.as_str())) {
            return Err(format!("{h:?} cannot be hidden (only {})", HIDEABLE.join(", ")));
        }
        if self.tabs.len() > 12 {
            return Err("at most 12 own tabs".into());
        }
        for t in &self.tabs {
            let name = t.name.trim();
            if name.is_empty() || name.chars().count() > 24 {
                return Err("a tab name needs 1 to 24 characters".into());
            }
            if !t.url.starts_with("https://") || t.url.contains(char::is_whitespace) {
                return Err(format!("{name}: only https addresses"));
            }
        }
        let widgets = self.widgets.as_deref().unwrap_or_default();
        if widgets.len() > MAX_WIDGETS {
            return Err(format!("at most {MAX_WIDGETS} widgets"));
        }
        if let Some(w) = widgets.iter().find(|w| !TICKS.contains(&w.ticks)) {
            return Err(format!("a widget looks back {} to {} ticks, not {}", TICKS.start(), TICKS.end(), w.ticks));
        }
        Ok(())
    }

    /// The saved settings; missing file or a broken one give the defaults (and the problem for the latter).
    pub fn load() -> (UiPrefs, Option<String>) {
        let Ok(text) = std::fs::read_to_string(path()) else { return (UiPrefs::default(), None) };
        match toml::from_str::<UiPrefs>(&text).map_err(|e| e.to_string()).and_then(|p| p.validate().map(|_| p)) {
            Ok(p) => (p, None),
            Err(e) => (UiPrefs::default(), Some(format!("{}: {e}", path().display()))),
        }
    }

    pub fn save(&self) -> Result<()> {
        let mut clean = self.clone();
        for t in &mut clean.tabs {
            t.name = t.name.trim().to_string();
            t.url = t.url.trim().to_string();
        }
        clean.hidden.sort();
        clean.hidden.dedup();
        clean.validate().map_err(Error::Profile)?;
        let p = path();
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        let text = format!("# STILLSUIT's tabs (Settings → Tabs) and the widgets of the Room View tab.\n{}", toml::to_string_pretty(&clean).expect("toml"));
        std::fs::write(&p, text).map_err(|e| Error::io(&p, e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks() {
        let ok = UiPrefs { hidden: vec!["api".into()], tabs: vec![CustomTab { name: "Wiki".into(), url: "https://wiki.screepspl.us/".into() }], widgets: None };
        ok.validate().unwrap();
        let text = toml::to_string_pretty(&ok).unwrap();
        assert_eq!(toml::from_str::<UiPrefs>(&text).unwrap(), ok);
        // Widgets: chosen, none at all, and as written by hand.
        let graph = Widget { kind: WidgetKind::Cpu, view: WidgetView::Graph, ticks: 500 };
        for widgets in [vec![graph.clone(), Widget { kind: WidgetKind::Items, view: WidgetView::Now, ticks: 100 }], vec![]] {
            let p = UiPrefs { widgets: Some(widgets), ..ok.clone() };
            p.validate().unwrap();
            assert_eq!(toml::from_str::<UiPrefs>(&toml::to_string_pretty(&p).unwrap()).unwrap(), p);
        }
        let by_hand: UiPrefs = toml::from_str("[[widgets]]\nkind = \"cpu\"").unwrap();
        assert_eq!(by_hand.widgets, Some(vec![Widget { kind: WidgetKind::Cpu, view: WidgetView::Now, ticks: 100 }]));
        for ticks in [1, 1001] {
            assert!(UiPrefs { widgets: Some(vec![Widget { ticks, ..graph.clone() }]), ..Default::default() }.validate().is_err());
        }
        assert!(UiPrefs { widgets: Some(vec![graph; 17]), ..Default::default() }.validate().is_err());
        UiPrefs { hidden: vec!["control".into(), "bots".into()], ..Default::default() }.validate().unwrap();
        assert!(UiPrefs { hidden: vec!["settings".into()], ..Default::default() }.validate().is_err(), "Settings stays");
        let http = UiPrefs { tabs: vec![CustomTab { name: "x".into(), url: "http://example.org".into() }], ..Default::default() };
        assert!(http.validate().unwrap_err().contains("https"));
        let js = UiPrefs { tabs: vec![CustomTab { name: "x".into(), url: "javascript:alert(1)".into() }], ..Default::default() };
        assert!(js.validate().is_err());
        let unnamed = UiPrefs { tabs: vec![CustomTab { name: " ".into(), url: "https://a.b".into() }], ..Default::default() };
        assert!(unnamed.validate().is_err());
    }
}
