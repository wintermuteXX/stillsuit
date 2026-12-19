//! The rival radar: who keeps turning up in the player's rooms. Fed by the monitor's room polls (every 30 s while
//! voice watches a profile): per player, in how many polls their creeps stood in one of the rooms, where, the most
//! at once, and from the fights the war correspondent told ([`crate::battle`]) how many fights and losses on each
//! side. One JSON file per profile in `<data>/rivals/`; the one who turned up most is the nemesis.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

use serde::{Deserialize, Serialize};

use crate::{events::Event, paths, watch::RoomSnapshot, Result};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Rival {
    pub name: String,
    /// Polls (about 30 s apart) in which their creeps stood in one of the player's rooms.
    pub sightings: u32,
    pub rooms: BTreeSet<String>,
    /// The most of their creeps seen in one room at once.
    pub most: u32,
    /// Fights the correspondent told, with their losses and ours.
    pub fights: u32,
    pub theirs_lost: u32,
    pub ours_lost: u32,
    /// Unix seconds.
    pub first_seen: i64,
    pub last_seen: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Rivals {
    pub rivals: BTreeMap<String, Rival>,
}

fn file(profile: &str) -> PathBuf {
    let safe: String = profile.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    paths::data_dir().join("rivals").join(format!("{safe}.json"))
}

impl Rivals {
    pub fn load(profile: &str) -> Rivals {
        std::fs::read(file(profile)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self, profile: &str) -> Result<()> {
        let p = file(profile);
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir).map_err(|e| crate::Error::io(dir, e))?;
        }
        // Written next to it and renamed, so a crash never leaves half a file.
        let tmp = p.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string(self).expect("json")).map_err(|e| crate::Error::io(&tmp, e))?;
        std::fs::rename(&tmp, &p).map_err(|e| crate::Error::io(&p, e))
    }

    fn entry(&mut self, name: &str, now: i64) -> &mut Rival {
        self.rivals.entry(name.to_string()).or_insert_with(|| Rival { name: name.to_string(), first_seen: now, ..Default::default() })
    }

    /// One poll of the owned rooms and the events it gave; true when anything changed.
    pub fn observe(&mut self, rooms: &BTreeMap<String, RoomSnapshot>, events: &[Event], now: i64) -> bool {
        let mut changed = false;
        let mut seen: BTreeMap<&str, (BTreeSet<&str>, u32)> = BTreeMap::new();
        for (room, s) in rooms {
            let mut count: BTreeMap<&str, u32> = BTreeMap::new();
            for owner in s.hostiles.values() {
                *count.entry(owner.as_str()).or_default() += 1;
            }
            for (owner, n) in count {
                let e = seen.entry(owner).or_default();
                e.0.insert(room.as_str());
                e.1 = e.1.max(n);
            }
        }
        for (owner, (rooms, most)) in seen {
            let r = self.entry(owner, now);
            r.sightings += 1;
            r.rooms.extend(rooms.into_iter().map(String::from));
            r.most = r.most.max(most);
            r.last_seen = now;
            changed = true;
        }
        for e in events.iter().filter(|e| e.kind == "battle-end") {
            // A fight against several players counts for each of them.
            let owners = e.fields.get("owners").cloned().unwrap_or_default();
            let num = |k: &str| e.fields.get(k).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
            for owner in owners.split('\n').filter(|o| !o.is_empty()) {
                let r = self.entry(owner, now);
                r.fights += 1;
                r.theirs_lost += num("theirs");
                r.ours_lost += num("ours");
                changed = true;
            }
        }
        changed
    }

    /// The rivals, the one seen most first.
    pub fn ranked(&self) -> Vec<Rival> {
        let mut v: Vec<Rival> = self.rivals.values().cloned().collect();
        v.sort_by(|a, b| b.sightings.cmp(&a.sightings).then(b.fights.cmp(&a.fights)).then(a.name.cmp(&b.name)));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::Source;

    fn snap(hostiles: &[(&str, &str)]) -> RoomSnapshot {
        RoomSnapshot { hostiles: hostiles.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(), ..Default::default() }
    }

    #[test]
    fn counts_sightings_rooms_and_fights() {
        let mut r = Rivals::default();
        let rooms: BTreeMap<_, _> = [("W1N1".to_string(), snap(&[("a", "Vex"), ("b", "Vex")])), ("W2N2".to_string(), snap(&[("c", "Vex"), ("d", "Lun")]))].into();
        assert!(r.observe(&rooms, &[], 100));
        assert!(r.observe(&rooms, &[], 130));
        let vex = &r.rivals["Vex"];
        assert_eq!(vex.sightings, 2, "once per poll, not per room or creep");
        assert_eq!(vex.rooms.len(), 2);
        assert_eq!(vex.most, 2);
        assert_eq!((vex.first_seen, vex.last_seen), (100, 130));
        let end = Event::new(Source::Game, "battle-end", Some("W1N1"), "").with("owners", "Vex\nLun").with("theirs", 3).with("ours", 1);
        assert!(r.observe(&BTreeMap::new(), &[end], 160));
        assert_eq!(r.rivals["Vex"].fights, 1);
        assert_eq!(r.rivals["Lun"].theirs_lost, 3);
        r.observe(&[("W1N1".to_string(), snap(&[("a", "Vex")]))].into(), &[], 170);
        assert_eq!(r.ranked()[0].name, "Vex", "seen most");
        assert!(!r.observe(&BTreeMap::new(), &[], 190), "nothing seen, nothing changed");
    }

    #[test]
    fn saves_and_loads() {
        let dir = tempfile::tempdir().unwrap();
        let _env = crate::paths::TEST_ENV.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("STILLSUIT_DATA_DIR", dir.path());
        let mut r = Rivals::default();
        r.observe(&[("W1N1".to_string(), snap(&[("a", "Vex")]))].into(), &[], 5);
        r.save("p").unwrap();
        assert_eq!(Rivals::load("p"), r);
        assert_eq!(Rivals::load("other"), Rivals::default());
    }
}
