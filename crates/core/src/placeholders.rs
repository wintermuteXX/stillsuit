//! What a scenario leaves open and a run fills in: rooms by what they are for you (`$my_room`, `$free_room_near_me`,
//! `$my_keeper_room`) and values asked at Run (`[[ask]]`, then `$<name>`). So the shipped examples run on any world
//! without editing. For scenarios in the world; on the bench the start rooms are `@room1`….

use std::collections::{BTreeMap, HashSet};

use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{empire, paths, rooms::{neighbour, Dir}, scenario::Scenario, session::Session, Error, Result};

/// The rooms a run finds, with what they are.
pub const ROOMS: [(&str, &str); 3] = [
    ("my_room", "your room with the highest level"),
    ("free_room_near_me", "the nearest free room with a controller"),
    ("my_keeper_room", "the source keeper room near yours where most of your creeps are"),
];

/// How many rooms away from yours they are looked for.
const FREE_WITHIN: usize = 6;
const KEEPER_WITHIN: usize = 3;

/// A value asked at Run: `$<name>` in steps, rooms and `expect` stands for it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct Ask {
    pub name: String,
    /// What to put in, as a question to the player.
    pub question: String,
    #[serde(default)]
    pub default: String,
    /// May stay empty; a step with nothing left in it is left out then.
    #[serde(default)]
    pub optional: bool,
}

/// What a room placeholder stands for, in words.
pub fn about(name: &str) -> &str {
    ROOMS.iter().find(|(n, _)| *n == name).map_or(name, |(_, about)| about)
}

fn pattern() -> Regex {
    Regex::new(r"\$([a-z][a-z0-9_]*)").expect("valid")
}

fn is_room(name: &str) -> bool {
    ROOMS.iter().any(|(n, _)| *n == name)
}

/// The placeholder a text consists of (`$my_room`), if it is one a run knows.
pub fn known(text: &str, asks: &[Ask]) -> bool {
    text.strip_prefix('$').is_some_and(|n| is_room(n) || asks.iter().any(|a| a.name == n))
}

pub fn validate(asks: &[Ask]) -> std::result::Result<(), String> {
    let mut seen = HashSet::new();
    for a in asks {
        if !pattern().find(&format!("${}", a.name)).is_some_and(|m| m.len() == a.name.len() + 1) {
            return Err(format!("ask {:?}: small letters, digits and _, a letter first", a.name));
        }
        if a.name == "me" || is_room(&a.name) || !seen.insert(&a.name) {
            return Err(format!("ask {:?}: the name is taken", a.name));
        }
        if a.question.trim().is_empty() {
            return Err(format!("ask {:?}: needs a question", a.name));
        }
    }
    Ok(())
}

/// `$name` replaced where `values` has it; anything else (`$me`, JavaScript names with a `$`) stays.
fn fill(text: &str, values: &BTreeMap<String, String>) -> String {
    pattern().replace_all(text, |c: &Captures| values.get(&c[1]).cloned().unwrap_or_else(|| c[0].to_string())).into_owned()
}

/// The scenario with these values put in; steps with nothing left are dropped.
fn filled(sc: &Scenario, values: &BTreeMap<String, String>) -> Scenario {
    let mut sc = sc.clone();
    for p in &mut sc.players {
        p.room = fill(&p.room, values);
    }
    for c in &mut sc.checks {
        c.room = c.room.as_deref().map(|r| fill(r, values));
        c.expect = fill(&c.expect, values);
    }
    for s in &mut sc.steps {
        s.console = s.console.as_deref().map(|t| fill(t, values));
        s.cli = s.cli.as_deref().map(|t| fill(t, values));
    }
    sc.steps.retain(|s| s.console.as_deref().or(s.cli.as_deref()).is_some_and(|t| !t.trim().is_empty()));
    sc
}

/// The rooms still to be found.
fn wanted(sc: &Scenario) -> Vec<&'static str> {
    let rooms = sc.players.iter().map(|p| p.room.as_str()).chain(sc.checks.iter().filter_map(|c| c.room.as_deref()));
    let steps = sc.steps.iter().filter_map(|s| s.console.as_deref().or(s.cli.as_deref()));
    let texts: Vec<&str> = rooms.chain(steps).collect();
    let re = pattern();
    ROOMS.iter().map(|(n, _)| *n).filter(|n| texts.iter().any(|t| re.captures_iter(t).any(|c| &c[1] == *n))).collect()
}

// ---- values given before ----

fn values_path() -> std::path::PathBuf {
    paths::data_dir().join("scenario-values.json")
}

fn all_values() -> BTreeMap<String, BTreeMap<String, String>> {
    std::fs::read_to_string(values_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// What each question of a scenario starts with: the answer of the last run, else its default.
pub fn answers(sc: &Scenario) -> BTreeMap<String, String> {
    let mut before = all_values().remove(&sc.name).unwrap_or_default();
    sc.asks.iter().map(|a| (a.name.clone(), before.remove(&a.name).unwrap_or_else(|| a.default.clone()))).collect()
}

/// Puts the answers in: `given` ones, else as [`answers`]. They are kept for the next run. Returns the scenario and the
/// values.
pub fn ask(sc: &Scenario, given: &BTreeMap<String, String>) -> Result<(Scenario, BTreeMap<String, String>)> {
    if let Some(n) = given.keys().find(|n| !sc.asks.iter().any(|a| &a.name == *n)) {
        return Err(Error::Profile(format!("{} asks for no {n:?}", sc.name)));
    }
    if sc.asks.is_empty() {
        return Ok((sc.clone(), BTreeMap::new()));
    }
    let mut values = answers(sc);
    values.extend(given.iter().map(|(k, v)| (k.clone(), v.trim().to_string())));
    if let Some(a) = sc.asks.iter().find(|a| !a.optional && values[&a.name].is_empty()) {
        return Err(Error::Profile(format!("{} needs {}: {}", sc.name, a.name, a.question)));
    }
    let mut all = all_values();
    all.insert(sc.name.clone(), values.clone());
    let path = values_path();
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| Error::io(d, e))?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(&all).expect("json")).map_err(|e| Error::io(&path, e))?;
    Ok((filled(sc, &values), values))
}

// ---- finding the rooms ----

/// The rooms one can walk to from a room: over each side of its terrain that is not all wall.
fn exits(room: &str, terrain: &str) -> Vec<String> {
    let t = terrain.as_bytes();
    let open = |i: usize| t.get(i).is_some_and(|c| (c - b'0') & 1 == 0);
    let cells = |dir| (0..50).map(move |i| match dir {
        Dir::North => i,
        Dir::South => 49 * 50 + i,
        Dir::West => i * 50,
        Dir::East => i * 50 + 49,
    });
    [Dir::North, Dir::East, Dir::South, Dir::West].into_iter().filter(|d| cells(*d).any(open)).filter_map(|d| neighbour(room, d)).collect()
}

async fn objects(session: &Session, room: &str) -> Vec<Value> {
    session.api.room_objects(room).await.ok().and_then(|v| v["objects"].as_array().cloned()).unwrap_or_default()
}

/// A player could start here: a controller nobody has, no keepers, nothing of anyone's.
fn is_free(objects: &[Value]) -> bool {
    objects.iter().any(|o| o["type"] == "controller" && o["user"].is_null() && o["reservation"].is_null())
        && !objects.iter().any(|o| o["type"] == "keeperLair" || o["user"].is_string())
}

async fn find(session: &Session, me: &str, wanted: &[&str]) -> Result<BTreeMap<String, String>> {
    let mut found = BTreeMap::new();
    let mut mine = empire::own_rooms(&session.get(&format!("/api/user/rooms?id={me}")).await?, None);
    mine.sort();
    if mine.is_empty() && wanted == ["free_room_near_me"] {
        // Nowhere to be near to: any free room will do.
        let r = crate::benchmark::free_rooms(&session.api).await?.into_iter().next().ok_or_else(|| Error::Command("no free room on this server".into()))?;
        return Ok(BTreeMap::from([("free_room_near_me".into(), r)]));
    }
    if mine.is_empty() {
        return Err(Error::Command("this scenario looks for rooms near yours, and you have no room on this server".into()));
    }
    if wanted.contains(&"my_room") {
        let mut best = (0, mine[0].clone());
        for r in &mine {
            let level = objects(session, r).await.iter().find(|o| o["type"] == "controller").and_then(|o| o["level"].as_u64()).unwrap_or(0);
            if level > best.0 {
                best = (level, r.clone());
            }
        }
        found.insert("my_room".into(), best.1);
    }
    let (mut free, mut keeper) = (None, None::<(usize, String)>);
    let (want_free, want_keeper) = (wanted.contains(&"free_room_near_me"), wanted.contains(&"my_keeper_room"));
    // Ring by ring from your rooms, through open sides only: near is what creeps can walk to.
    let mut seen: HashSet<String> = mine.iter().cloned().collect();
    let mut ring = mine;
    for distance in 1..=FREE_WITHIN {
        if !(want_free && free.is_none() || want_keeper && distance <= KEEPER_WITHIN) {
            break;
        }
        let mut next = Vec::new();
        for r in &ring {
            let Ok(terrain) = session.api.room_terrain(r, None).await else { continue };
            next.extend(exits(r, &terrain).into_iter().filter(|n| seen.insert(n.clone())));
        }
        next.sort();
        for r in &next {
            let o = objects(session, r).await;
            if want_free && free.is_none() && is_free(&o) {
                free = Some(r.clone());
            }
            if want_keeper && distance <= KEEPER_WITHIN && o.iter().any(|x| x["type"] == "keeperLair") {
                let creeps = o.iter().filter(|x| x["type"] == "creep" && x["user"] == me).count();
                if creeps > keeper.as_ref().map_or(0, |k| k.0) {
                    keeper = Some((creeps, r.clone()));
                }
            }
        }
        ring = next;
    }
    if want_free {
        let r = free.ok_or_else(|| Error::Command(format!("no free room with a controller within {FREE_WITHIN} rooms of yours")))?;
        found.insert("free_room_near_me".into(), r);
    }
    if want_keeper {
        let (_, r) = keeper.ok_or_else(|| Error::Command(format!("no source keeper room within {KEEPER_WITHIN} rooms of yours has creeps of yours")))?;
        found.insert("my_keeper_room".into(), r);
    }
    Ok(found)
}

/// Finds the rooms the scenario names by what they are, as seen by the player `me`, and puts them in. Returns the
/// scenario, ready to run, and what was found.
pub async fn rooms(sc: &Scenario, session: &Session, me: &str) -> Result<(Scenario, BTreeMap<String, String>)> {
    let wanted = wanted(sc);
    let found = if wanted.is_empty() { BTreeMap::new() } else { find(session, me, &wanted).await? };
    let sc = filled(sc, &found);
    // An answer may have been no room, or no number.
    sc.validate()?;
    if let Some(r) = crate::scenario::rooms_of(&sc).into_iter().find(|r| !crate::profile::valid_room_name(r)) {
        return Err(Error::Profile(format!("{r:?} is no room")));
    }
    Ok((sc, found))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const TEXT: &str = r#"
name = "raid"
ticks = 10
[[ask]]
name = "raid"
question = "How is your bot told to raid?"
optional = true
[[ask]]
name = "left"
question = "How many towers may be left?"
default = "0"
[[player]]
name = "T"
room = "$free_room_near_me"
code = "towers.js"
[[step]]
at = 1
console = "$raid"
[[step]]
at = 2
cli = 'f("$my_room", $me, $x)'
[[check]]
name = "towers"
room = "$free_room_near_me"
count = { type = "tower" }
expect = "<= $left"
"#;

    #[test]
    fn answers_are_put_in_and_kept() {
        let data = tempfile::tempdir().unwrap();
        let _env = crate::paths::TEST_ENV.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("STILLSUIT_DATA_DIR", data.path());
        let sc = Scenario::parse(TEXT, Path::new("t")).unwrap();
        // Without a command the step is left out.
        let (none, _) = ask(&sc, &BTreeMap::new()).unwrap();
        assert_eq!(none.steps.len(), 1);
        assert_eq!(none.checks[0].expect, "<= 0");
        let given = BTreeMap::from([("raid".to_string(), r#"raid("$free_room_near_me")"#.to_string())]);
        let (sc1, _) = ask(&sc, &given).unwrap();
        assert_eq!(wanted(&sc1), ["my_room", "free_room_near_me"]);
        // A room in an answer is found like one in the file; $me and unknown names stay.
        let found = BTreeMap::from([("free_room_near_me".to_string(), "W1N3".to_string()), ("my_room".to_string(), "W1N1".to_string())]);
        let done = filled(&sc1, &found);
        assert_eq!(done.steps[0].console.as_deref(), Some(r#"raid("W1N3")"#));
        assert_eq!(done.steps[1].cli.as_deref(), Some(r#"f("W1N1", $me, $x)"#));
        assert_eq!((done.players[0].room.as_str(), done.checks[0].room.as_deref()), ("W1N3", Some("W1N3")));
        // The next run starts with the last answers.
        assert_eq!(answers(&sc)["raid"], given["raid"]);
        assert!(ask(&sc, &BTreeMap::from([("left".to_string(), " ".to_string())])).unwrap_err().to_string().contains("How many"));
        assert!(ask(&sc, &BTreeMap::from([("other".to_string(), "x".to_string())])).is_err());
        std::env::remove_var("STILLSUIT_DATA_DIR");
    }

    #[test]
    fn what_a_file_may_name() {
        let bad = |from: &str, to: &str| Scenario::parse(&TEXT.replace(from, to), Path::new("t")).unwrap_err().to_string();
        assert!(bad("room = \"$free_room_near_me\"", "room = \"$free_room\"").contains("check name, room"));
        assert!(bad("name = \"left\"", "name = \"me\"").contains("taken"));
        assert!(bad("name = \"left\"", "name = \"Left\"").contains("small letters"));
        assert!(bad("<= $left", "about $left").contains("expect"));
        assert!(bad("ticks = 10", "ticks = 10\nplace = \"bench\"\ndeploy = false").contains("bench"));
    }

    #[test]
    fn rooms_one_can_walk_to() {
        let mut t = vec![b'0'; 2500];
        for i in 0..50 {
            t[i] = b'1'; // the north side
            t[i * 50] = b'3'; // the west side: wall and swamp
        }
        assert_eq!(exits("W0N1", std::str::from_utf8(&t).unwrap()), ["E0N1", "W0N0"]);
        let ctl = |user: Value| serde_json::json!({ "type": "controller", "user": user });
        assert!(is_free(&[ctl(Value::Null)]));
        assert!(!is_free(&[ctl("u".into())]));
        assert!(!is_free(&[ctl(Value::Null), serde_json::json!({ "type": "creep", "user": "u" })]));
    }
}
