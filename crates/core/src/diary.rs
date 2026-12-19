//! The empire's diary: what happened worth telling, kept per profile, from which the Empire tab writes a short
//! chronicle per day (together with the History tab's values: GCL, rooms, storage, CPU). The monitor (it runs while
//! voice watches a profile) notes its game events here: rooms gained and lost, new levels, nukes, attacks, how the
//! fights the war correspondent followed ended, the server going away. 60 days are kept, one JSON file per profile
//! in `<data>/diary/`.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{events::Event, paths, Result};

/// Days kept.
pub const KEEP_DAYS: i64 = 60;
/// The kinds of event the diary notes.
pub const KINDS: [&str; 8] = ["room-gained", "room-lost", "rcl", "nuke", "attack", "battle-end", "server-down", "server-up"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DiaryEntry {
    /// Unix seconds.
    pub at: i64,
    pub kind: String,
    pub room: Option<String>,
    pub text: String,
    /// For `attack`: who; for `battle-end`: who, and the losses on each side (`theirs`, `ours`); for `rcl`: `level`.
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default)]
    pub level: Option<u32>,
    #[serde(default)]
    pub theirs: Option<u32>,
    #[serde(default)]
    pub ours: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Diary {
    pub entries: Vec<DiaryEntry>,
}

fn file(profile: &str) -> PathBuf {
    let safe: String = profile.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    paths::data_dir().join("diary").join(format!("{safe}.json"))
}

impl Diary {
    pub fn load(profile: &str) -> Diary {
        std::fs::read(file(profile)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self, profile: &str) -> Result<()> {
        let p = file(profile);
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir).map_err(|e| crate::Error::io(dir, e))?;
        }
        let tmp = p.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string(self).expect("json")).map_err(|e| crate::Error::io(&tmp, e))?;
        std::fs::rename(&tmp, &p).map_err(|e| crate::Error::io(&p, e))
    }

    /// Notes the events worth it; true when any was.
    pub fn note(&mut self, events: &[Event], now: i64) -> bool {
        let mut changed = false;
        for e in events.iter().filter(|e| KINDS.contains(&e.kind.as_str())) {
            let num = |k: &str| e.fields.get(k).and_then(|v| v.parse::<u32>().ok());
            self.entries.push(DiaryEntry {
                at: now,
                kind: e.kind.clone(),
                room: e.room.clone(),
                text: e.text.clone(),
                owner: e.fields.get("owner").cloned(),
                level: num("level"),
                theirs: num("theirs"),
                ours: num("ours"),
            });
            changed = true;
        }
        let cut = now - KEEP_DAYS * 86_400;
        let before = self.entries.len();
        self.entries.retain(|e| e.at >= cut);
        changed || self.entries.len() != before
    }

    /// Entries since `since` (unix seconds), oldest first.
    pub fn since(&self, since: i64) -> Vec<DiaryEntry> {
        self.entries.iter().filter(|e| e.at >= since).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::Source;

    #[test]
    fn notes_what_matters_and_forgets_old() {
        let mut d = Diary::default();
        let evs = [
            Event::new(Source::Game, "rcl", Some("W1N1"), "W1N1 RCL 3 -> 4").with("level", 4),
            Event::new(Source::Console, "log", None, "spawned"),
            Event::new(Source::Game, "battle-end", Some("W1N1"), "won").with("owner", "Vex").with("theirs", 3).with("ours", 1),
        ];
        assert!(d.note(&evs, 1000));
        assert_eq!(d.entries.len(), 2, "console lines are not noted");
        assert_eq!(d.entries[0].level, Some(4));
        assert_eq!(d.entries[1].owner.as_deref(), Some("Vex"));
        assert_eq!((d.entries[1].theirs, d.entries[1].ours), (Some(3), Some(1)));
        assert!(!d.note(&[], 2000));
        // 61 days on, the old ones go.
        assert!(d.note(&[], 1000 + 61 * 86_400));
        assert!(d.entries.is_empty());
    }
}
