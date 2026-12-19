//! The war correspondent: follows fights in the player's rooms from poll to poll and tells them as a reporter
//! would, as events for the voice (`{report}` holds the sentence): `battle` while it goes on, `battle-end` when the
//! room is clear, `scout` for an unarmed visitor (each kind its own voice rule, so the end is never held back by the
//! cooldown of the reports before it).
//!
//! A fight starts when hostile creeps with something to fight with (attack, ranged attack, heal, work to dismantle,
//! claim) stand in a room; the first poll is the plain `attack` event, so the reports start with the second: the
//! forces, then who fell (from the tombstones that appeared since the poll before), and when the room is clear, the
//! result. A lone scout gets one wry line instead. Sentences vary by a counter, so a long fight does not repeat
//! itself word for word.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    events::{Event, Source},
    watch::RoomSnapshot,
};

/// Parts that make a creep a fighter.
const FIGHT: [&str; 5] = ["attack", "ranged_attack", "heal", "work", "claim"];

#[derive(Debug, Clone, Default, PartialEq)]
struct Fight {
    /// Polls the fight has been seen in.
    polls: u32,
    owners: BTreeSet<String>,
    /// The most hostile creeps seen at once.
    peak: usize,
    ours: u32,
    theirs: u32,
}

/// Fights going on, by room.
#[derive(Debug, Default)]
pub struct Battles {
    fights: BTreeMap<String, Fight>,
    /// Rooms where a scout was already mentioned, by owner.
    scouts: BTreeSet<(String, String)>,
    said: u64,
}

fn fighters(s: &RoomSnapshot) -> usize {
    s.hostiles.keys().filter(|id| s.bodies.get(*id).is_some_and(|b| FIGHT.iter().any(|p| b.get(*p).copied().unwrap_or(0) > 0))).count()
}

/// "8 attack, 4 heal and 2 ranged attack parts" from the hostiles' bodies; the biggest numbers first.
pub fn forces(s: &RoomSnapshot) -> String {
    let mut sum: BTreeMap<&str, u32> = BTreeMap::new();
    for b in s.bodies.values() {
        for (p, n) in b {
            if FIGHT.contains(&p.as_str()) || p == "tough" {
                *sum.entry(p.as_str()).or_default() += n;
            }
        }
    }
    let mut parts: Vec<(&str, u32)> = sum.into_iter().collect();
    parts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let words: Vec<String> = parts.iter().take(3).map(|(p, n)| format!("{n} {}", p.replace('_', " "))).collect();
    match words.len() {
        0 => "no weapons to speak of".into(),
        1 => format!("{} parts", words[0]),
        _ => format!("{} and {} parts", words[..words.len() - 1].join(", "), words[words.len() - 1]),
    }
}

fn owners_text(owners: &BTreeSet<String>) -> String {
    let v: Vec<&String> = owners.iter().collect();
    match v.len() {
        0 => "someone".into(),
        1 if v[0] == "Invader" => "the Invaders".into(),
        1 => v[0].clone(),
        _ => format!("{} and {}", v[..v.len() - 1].iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "), v[v.len() - 1]),
    }
}

fn plural(n: u32, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

fn pick<'a>(n: u64, options: &[&'a str]) -> &'a str {
    options[(n as usize) % options.len()]
}

/// Fills `{room}`, `{who}` … in a sentence.
fn fill(t: &str, vars: &[(&str, String)]) -> String {
    let mut s = t.to_string();
    for (k, v) in vars {
        s = s.replace(&format!("{{{k}}}"), v);
    }
    s
}

impl Battles {
    /// The reports between two polls of the owned rooms.
    pub fn step(&mut self, before: &BTreeMap<String, RoomSnapshot>, now: &BTreeMap<String, RoomSnapshot>) -> Vec<Event> {
        let mut out = Vec::new();
        for (room, s) in now {
            let old = before.get(room);
            // Who fell since the poll before: tombstones that were not there.
            let (mut ours, mut theirs) = (0u32, 0u32);
            for (id, whose) in &s.tombstones {
                if old.is_some_and(|o| o.tombstones.contains_key(id)) {
                    continue;
                }
                if whose.is_empty() {
                    ours += 1;
                } else {
                    theirs += 1;
                }
            }
            let n = fighters(s);
            if n == 0 {
                if let Some(f) = self.fights.remove(room) {
                    let (ours, theirs) = (f.ours + ours, f.theirs + theirs);
                    out.push(self.end(room, &f, ours, theirs));
                } else if !s.hostiles.is_empty() {
                    // Scouts and haulers: one line per owner and room, ever (for the session).
                    for owner in s.hostiles.values().collect::<BTreeSet<_>>() {
                        if owner != "Invader" && self.scouts.insert((room.clone(), owner.clone())) {
                            out.push(self.scout(room, owner));
                        }
                    }
                }
                continue;
            }
            let owners: BTreeSet<String> = s.hostiles.values().cloned().collect();
            let f = self.fights.entry(room.clone()).or_default();
            f.polls += 1;
            f.owners.extend(owners);
            f.peak = f.peak.max(n);
            f.ours += ours;
            f.theirs += theirs;
            // The first poll is the attack event; the correspondent comes in with the second.
            if f.polls < 2 {
                continue;
            }
            let f = f.clone();
            out.push(self.update(room, s, &f, n, ours, theirs));
        }
        // Rooms no longer owned: their fights are over without a report.
        self.fights.retain(|r, _| now.contains_key(r));
        out
    }

    fn event(&mut self, room: &str, phase: &str, f: &Fight, report: String) -> Event {
        self.said += 1;
        let kind = match phase {
            "end" => "battle-end",
            "scout" => "scout",
            _ => "battle",
        };
        Event::new(Source::Game, kind, Some(room), report.clone())
            .with("report", report)
            .with("phase", phase)
            .with("owner", owners_text(&f.owners))
            .with("owners", f.owners.iter().cloned().collect::<Vec<_>>().join("\n"))
            .with("ours", f.ours)
            .with("theirs", f.theirs)
    }

    fn update(&mut self, room: &str, s: &RoomSnapshot, f: &Fight, n: usize, ours: u32, theirs: u32) -> Event {
        let vars = [
            ("room", room.to_string()),
            ("who", owners_text(&f.owners)),
            ("n", n.to_string()),
            ("forces", forces(s)),
            ("ours", plural(ours, "creep", "creeps")),
            ("theirs", plural(theirs, "enemy", "enemies")),
            ("tours", plural(f.ours, "creep", "creeps")),
            ("ttheirs", plural(f.theirs, "enemy", "enemies")),
        ];
        let t = if f.polls == 2 {
            pick(self.said, &[
                "We go live to {room}, where {who} came with {n} fighters: {forces}.",
                "Breaking news from {room}: {who} attacks with {n} creeps, {forces}.",
                "Reports from {room}: {n} creeps of {who} on the field, {forces}.",
            ])
        } else if theirs > 0 && ours > 0 {
            pick(self.said, &[
                "Heavy fighting in {room}: {theirs} down, but we lost {ours}.",
                "Blow for blow in {room}: {theirs} fell, and {ours} of ours.",
            ])
        } else if theirs > 0 {
            pick(self.said, &[
                "{room}: {theirs} down! {n} still standing.",
                "A hit in {room}: {theirs} fewer for {who}.",
                "Good news from {room}: {theirs} down, no losses on our side.",
            ])
        } else if ours > 0 {
            pick(self.said, &[
                "Bad news from {room}: we lost {ours}.",
                "{room} under pressure: {ours} lost to {who}.",
            ])
        } else {
            pick(self.said, &[
                "Still fighting in {room}: {n} hostiles remain.",
                "The battle for {room} goes on, {n} creeps of {who} hold on.",
                "No change in {room}: {n} hostiles, {tours} lost so far.",
            ])
        };
        let report = fill(t, &vars);
        self.event(room, "update", f, report)
    }

    fn end(&mut self, room: &str, f: &Fight, ours: u32, theirs: u32) -> Event {
        let mut f = f.clone();
        f.ours = ours;
        f.theirs = theirs;
        let vars = [
            ("room", room.to_string()),
            ("who", owners_text(&f.owners)),
            ("ours", plural(ours, "creep", "creeps")),
            ("theirs", plural(theirs, "enemy", "enemies")),
        ];
        let t = if f.polls < 2 && ours == 0 && theirs == 0 {
            pick(self.said, &["{who} left {room} again before it came to a fight.", "False alarm in {room}: {who} turned back."])
        } else if theirs > ours {
            pick(self.said, &[
                "The guns fall silent in {room}. A clear win: {theirs} down, we lost {ours}.",
                "{room} is ours again! {who} lost {theirs}, we lost {ours}.",
            ])
        } else if ours > theirs {
            pick(self.said, &[
                "It is over in {room}, and it hurt: {ours} lost, {theirs} taken down.",
                "{who} has left {room}, at a price for us: {ours} lost.",
            ])
        } else {
            pick(self.said, &[
                "Quiet again in {room}. {who} lost {theirs}, we lost {ours}.",
                "{room} is clear. A draw: {theirs} on their side, {ours} on ours.",
            ])
        };
        let report = fill(t, &vars);
        let mut ev = self.event(room, "end", &f, report);
        ev.fields.insert("fights".into(), "1".into());
        ev
    }

    fn scout(&mut self, room: &str, owner: &str) -> Event {
        let t = pick(self.said, &[
            "A lone scout of {who} peeks into {room}. Smile!",
            "{who} is sightseeing in {room}.",
            "Visitor in {room}: {who}, unarmed.",
        ]);
        let f = Fight { owners: [owner.to_string()].into(), ..Default::default() };
        let report = fill(t, &[("room", room.to_string()), ("who", owner.to_string())]);
        self.event(room, "scout", &f, report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Hostile<'a> = (&'a str, &'a str, &'a [(&'a str, u32)]);

    fn room(hostiles: &[Hostile], tombs: &[(&str, &str)]) -> RoomSnapshot {
        RoomSnapshot {
            hostiles: hostiles.iter().map(|(id, o, _)| (id.to_string(), o.to_string())).collect(),
            bodies: hostiles.iter().map(|(id, _, b)| (id.to_string(), b.iter().map(|(p, n)| (p.to_string(), *n)).collect())).collect(),
            tombstones: tombs.iter().map(|(id, w)| (id.to_string(), w.to_string())).collect(),
            ..Default::default()
        }
    }
    fn at(s: RoomSnapshot) -> BTreeMap<String, RoomSnapshot> {
        [("W7N7".to_string(), s)].into()
    }

    #[test]
    fn a_fight_from_start_to_end() {
        let mut b = Battles::default();
        let calm = at(room(&[], &[]));
        let war = at(room(&[("a", "Vex", &[("attack", 6), ("heal", 2)]), ("b", "Vex", &[("ranged_attack", 3)])], &[]));
        // First poll with fighters: no report (the attack event says it).
        assert!(b.step(&calm, &war).is_empty());
        // Second: the forces.
        let r = b.step(&war, &war);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].kind, "battle");
        assert_eq!(r[0].fields["phase"], "update");
        assert!(r[0].fields["report"].contains("6 attack, 3 ranged attack and 2 heal parts"), "{}", r[0].fields["report"]);
        assert!(r[0].fields["report"].contains("Vex"));
        // One of theirs falls.
        let hit = at(room(&[("a", "Vex", &[("attack", 6)])], &[("t1", "Vex")]));
        let r = b.step(&war, &hit);
        assert!(r[0].fields["report"].contains("1 enemy"), "{}", r[0].fields["report"]);
        // They are gone, one of ours fell on the way out.
        let over = at(room(&[], &[("t1", "Vex"), ("t2", "")]));
        let r = b.step(&hit, &over);
        assert_eq!(r[0].fields["phase"], "end");
        assert_eq!(r[0].fields["theirs"], "1");
        assert_eq!(r[0].fields["ours"], "1");
        // And it stays quiet afterwards.
        assert!(b.step(&over, &over).is_empty());
    }

    #[test]
    fn scouts_get_one_line() {
        let mut b = Battles::default();
        let calm = at(room(&[], &[]));
        let scout = at(room(&[("s", "Vex", &[("move", 1)])], &[]));
        let r = b.step(&calm, &scout);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].fields["phase"], "scout");
        assert!(b.step(&scout, &scout).is_empty(), "once per room and owner");
    }

    #[test]
    fn invaders_and_wording() {
        let s = room(&[("i", "Invader", &[("attack", 2)])], &[]);
        assert_eq!(forces(&s), "2 attack parts");
        assert_eq!(owners_text(&["Invader".to_string()].into()), "the Invaders");
        assert_eq!(owners_text(&["A".to_string(), "B".to_string(), "C".to_string()].into()), "A, B and C");
        assert_eq!(forces(&room(&[("s", "X", &[("move", 3)])], &[])), "no weapons to speak of");
    }
}
