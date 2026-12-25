//! The community's speedrun: ticks from a fresh respawn to RCL 5, ranked worldwide on speedrun.com (game "Screeps:
//! World", category "RCL 5", room W7N3; invaders and market off, the bot fully automatic). A scenario with
//! `speedrun = true` runs by these rules: the world around it is reset, no tick passes before the bot's own code is
//! in place, and the server itself notes the tick of every room level. Times there are ticks as milliseconds
//! (8.918 s are 8918 ticks).

use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    scenario::{cli_json, cli_run, js},
    server::ServerCli,
    Error, Result,
};

/// The room of the ranking.
pub const ROOM: &str = "W7N3";
const BOARD_URL: &str = "https://www.speedrun.com/api/v1/leaderboards/m1zy3306/category/ndxwg05k?var-ylpgr7rl=139wk031&embed=players";
/// Where to look at it and to submit a run.
pub const BOARD_PAGE: &str = "https://www.speedrun.com/Screeps_World";

/// The tick a room level was reached, counted from the respawn.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Split {
    pub rcl: u8,
    pub tick: u64,
    /// None: a run from before these were counted.
    #[serde(default)]
    pub stats: Option<LevelStats>,
}

/// How a bot played on its way from one room level to the next.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LevelStats {
    /// Extensions standing in the room when the level was reached.
    pub extensions: u32,
    /// The share of its time a spawn of the room was at work, 0 to 1.
    pub spawn_use: f64,
    /// CPU a tick, as the server measured it (whole milliseconds a tick, so it depends on the computer).
    pub cpu: f64,
    /// Errors nobody caught, and those the bot caught and logged.
    pub errors: u32,
}

// ---- the world ranking ----

/// A player's best run on speedrun.com.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct BoardRun {
    pub place: u32,
    pub player: String,
    pub ticks: u64,
    /// YYYY-MM-DD, when it was played.
    pub date: Option<String>,
    /// Its page on speedrun.com.
    pub url: Option<String>,
}

/// The ranking in an answer of speedrun.com's API, best first.
pub fn parse_board(v: &Value) -> Vec<BoardRun> {
    let name = |p: &Value| p["names"]["international"].as_str().or(p["name"].as_str()).map(String::from);
    let players: HashMap<&str, String> = v["data"]["players"]["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p["id"].as_str()?, name(p)?)))
        .collect();
    v["data"]["runs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let run = &r["run"];
            let p = &run["players"][0];
            Some(BoardRun {
                place: r["place"].as_u64()? as u32,
                player: p["id"].as_str().and_then(|id| players.get(id).cloned()).or_else(|| name(p)).unwrap_or_else(|| "?".into()),
                ticks: (run["times"]["ingame_t"].as_f64()? * 1000.0).round() as u64,
                date: run["date"].as_str().map(String::from),
                url: run["weblink"].as_str().filter(|u| u.starts_with("https://www.speedrun.com/")).map(String::from),
            })
        })
        .filter(|r| r.place > 0 && r.ticks > 0)
        .collect()
}

/// The world ranking (room W7N3), kept for an hour. Only asks speedrun.com; nothing about you is sent.
pub async fn board() -> Result<Vec<BoardRun>> {
    type Kept = Option<(Instant, Vec<BoardRun>)>;
    static KEPT: OnceLock<Mutex<Kept>> = OnceLock::new();
    let kept = KEPT.get_or_init(Default::default);
    if let Some((at, b)) = kept.lock().unwrap().as_ref() {
        if at.elapsed() < Duration::from_secs(3600) {
            return Ok(b.clone());
        }
    }
    let fail = |e: reqwest::Error| Error::Api(format!("speedrun.com: {}", e.without_url()));
    let client = reqwest::Client::builder().user_agent(concat!("stillsuit/", env!("CARGO_PKG_VERSION"))).timeout(Duration::from_secs(20)).build().map_err(fail)?;
    let v: Value = client.get(BOARD_URL).send().await.map_err(fail)?.error_for_status().map_err(fail)?.json().await.map_err(fail)?;
    let runs = parse_board(&v);
    if runs.is_empty() {
        return Err(Error::Api("speedrun.com: no runs in its answer".into()));
    }
    *kept.lock().unwrap() = Some((Instant::now(), runs.clone()));
    Ok(runs)
}

/// The place a run of `ticks` would take among the players' best runs.
pub fn place_of(board: &[BoardRun], ticks: u64) -> u32 {
    board.iter().filter(|r| r.ticks < ticks).count() as u32 + 1
}

// ---- where the spawn goes ----

type Tile = (i32, i32);

/// Steps from every tile to within `range` of `target`, around walls (swamp counts double: roads come later).
fn steps(wall: &dyn Fn(Tile) -> bool, swamp: &dyn Fn(Tile) -> bool, target: Tile, range: i32) -> Vec<u32> {
    let at = |(x, y): Tile| (y * 50 + x) as usize;
    let mut dist = vec![u32::MAX; 2500];
    let mut buckets: BTreeMap<u32, VecDeque<Tile>> = BTreeMap::new();
    for x in target.0 - range..=target.0 + range {
        for y in target.1 - range..=target.1 + range {
            if (1..49).contains(&x) && (1..49).contains(&y) && !wall((x, y)) {
                dist[at((x, y))] = 0;
                buckets.entry(0).or_default().push_back((x, y));
            }
        }
    }
    while let Some((d, mut q)) = buckets.pop_first() {
        while let Some((x, y)) = q.pop_front() {
            if dist[at((x, y))] < d {
                continue;
            }
            let next = d + if swamp((x, y)) { 2 } else { 1 };
            for dx in -1..=1 {
                for dy in -1..=1 {
                    let t = (x + dx, y + dy);
                    if (1..49).contains(&t.0) && (1..49).contains(&t.1) && !wall(t) && next < dist[at(t)] {
                        dist[at(t)] = next;
                        buckets.entry(next).or_default().push_back(t);
                    }
                }
            }
        }
    }
    dist
}

/// A good, always the same place for the first spawn: open ground with the shortest ways to all sources and the
/// controller. `terrain`: 2500 digits as the server gives them (1 wall, 2 swamp).
pub fn spawn_spot(terrain: &str, sources: &[Tile], controller: Tile) -> Option<Tile> {
    let t = terrain.as_bytes();
    if t.len() < 2500 || sources.is_empty() {
        return None;
    }
    let bits = |(x, y): Tile| t[(y * 50 + x) as usize] - b'0';
    let targets: Vec<Tile> = sources.iter().copied().chain([controller]).collect();
    let wall = |p: Tile| bits(p) & 1 == 1 || targets.contains(&p);
    let swamp = |p: Tile| bits(p) & 2 == 2;
    let mut maps: Vec<Vec<u32>> = sources.iter().map(|s| steps(&wall, &swamp, *s, 1)).collect();
    maps.push(steps(&wall, &swamp, controller, 3));
    // Room for creeps on all sides; in a cramped room less will do.
    [8, 6, 4].into_iter().find_map(|room| best_tile(&maps, &wall, &targets, room))
}

fn best_tile(maps: &[Vec<u32>], wall: &dyn Fn(Tile) -> bool, targets: &[Tile], room: usize) -> Option<Tile> {
    let mut best: Option<(u32, Tile)> = None;
    for y in 4..46 {
        for x in 4..46 {
            let open = (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy))).filter(|p| !wall(*p)).count();
            let near = targets.iter().any(|(tx, ty)| (tx - x).abs().max((ty - y).abs()) < 3);
            if wall((x, y)) || open < room || near {
                continue;
            }
            let Some(sum) = maps.iter().try_fold(0u32, |a, m| a.checked_add(m[(y * 50 + x) as usize])) else { continue };
            if best.is_none_or(|(b, _)| sum < b) {
                best = Some((sum, (x, y)));
            }
        }
    }
    best.map(|(_, p)| p)
}

// ---- on the server ----

/// The whole world of the benchmark server as nobody had played in it: nothing left but terrain objects, sources
/// full, controllers free. Neighbours matter: fast bots mine there too. Call it with the simulation paused.
pub(crate) async fn reset_world(cli: &Arc<ServerCli>) -> Result<()> {
    for q in [
        "storage.db['rooms.objects'].removeWhere({ type: { $nin: ['source', 'mineral', 'controller', 'keeperLair', 'extractor', 'portal'] } })",
        "storage.db['rooms.objects'].update({ type: 'controller' }, { $set: { level: 0, progress: 0, user: null, reservation: null, downgradeTime: null, safeMode: null, safeModeAvailable: 0, safeModeCooldown: null, sign: null, upgradeBlocked: null } })",
        "storage.db['rooms.objects'].update({ $and: [{ type: 'source' }, { energyCapacity: { $lt: 4000 } }] }, { $set: { energy: 1500, energyCapacity: 1500, ticksToRegeneration: null, nextRegenerationTime: null, invaderHarvested: 0 } })",
        "storage.db['rooms.objects'].update({ $and: [{ type: 'source' }, { energyCapacity: { $gte: 4000 } }] }, { $set: { energy: 4000, ticksToRegeneration: null, nextRegenerationTime: null, invaderHarvested: 0 } })",
    ] {
        cli_run(cli, q.into()).await?;
    }
    Ok(())
}

/// Starts the clock (simulation paused, the player in place): safe mode as after a respawn, and from now on the
/// server notes the tick of every new level of the room's controller. Returns the tick the run starts at.
pub(crate) async fn start_clock(cli: &Arc<ServerCli>, room: &str) -> Result<u64> {
    let now = cli_json(cli, "storage.env.get(storage.env.keys.GAMETIME).then((t) => parseInt(t))".into())
        .await?
        .as_u64()
        .ok_or_else(|| Error::Command("the server did not say its game time".into()))?;
    let room = js(room);
    cli_run(cli, format!("storage.db['rooms.objects'].update({{ room: {room}, type: 'controller' }}, {{ $set: {{ safeMode: {} }} }})", now + 20000)).await?;
    cli_run(cli, format!("({CLOCK})({room}, {now}, {})", js(LOGGED_ERROR))).await?;
    Ok(now)
}

/// A logged line that tells of an error the bot caught itself: an error's name or a stack ("at x (main:1:2)").
const LOGGED_ERROR: &str = r"\b(Type|Reference|Range|Syntax|URI|Eval)?Error: |\n\s*at .*:\d+";

/// Runs in the server's console process: one listener for good, one run at a time; it reads what the last call set.
/// Per tick: the CPU the server measured and which spawns work. What is counted belongs to the stretch since the last
/// level and starts anew with each.
const CLOCK: &str = r#"(room, start, logged) => {
    const before = storage.stillsuitSpeedrun, zero = { ticks: 0, cpu: 0, spawns: 0, busy: 0, errors: 0 };
    const run = storage.stillsuitSpeedrun = { room, start, level: 1, splits: [], logged: new RegExp(logged), now: Object.assign({}, zero), heard: before ? before.heard : {} };
    const objects = storage.db['rooms.objects'];
    if (!before) storage.pubsub.subscribe(storage.pubsub.keys.ROOMS_DONE, (time) => {
        const run = storage.stillsuitSpeedrun;
        if (!run.user) return;
        Promise.all([
            objects.findOne({ room: run.room, type: 'controller' }),
            objects.find({ room: run.room, type: 'spawn' }),
            objects.count({ room: run.room, type: 'extension' }),
            storage.db.users.findOne({ _id: run.user }),
        ]).then(([c, spawns, extensions, user]) => {
            const n = run.now;
            n.ticks++;
            n.cpu += user && user.lastUsedCpu || 0;
            n.spawns += spawns.length;
            n.busy += spawns.filter((s) => s.spawning).length;
            if (!c || c.level <= run.level) return;
            run.level = c.level;
            run.splits.push({ rcl: c.level, tick: parseInt(time) - run.start, stats: { extensions, spawn_use: n.spawns ? n.busy / n.spawns : 0, cpu: n.cpu / n.ticks, errors: n.errors } });
            run.now = Object.assign({}, zero);
        }).catch(() => {});
    });
    return objects.findOne({ room, type: 'controller' }).then((c) => {
        const id = run.user = c.user;
        if (run.heard[id]) return 'OK';
        run.heard[id] = true;
        storage.pubsub.subscribe('user:' + id + '/console', (data) => {
            const run = storage.stillsuitSpeedrun;
            if (run.user !== id) return;
            const said = JSON.parse(data);
            if (said.error) run.now.errors++;
            if (said.messages) run.now.errors += (said.messages.log || []).filter((l) => run.logged.test(l)).length;
        });
        return 'OK';
    });
}"#;

/// The levels noted so far.
pub(crate) async fn splits(cli: &Arc<ServerCli>) -> Result<Vec<Split>> {
    let v = cli_json(cli, "storage.stillsuitSpeedrun ? storage.stillsuitSpeedrun.splits : []".into()).await?;
    serde_json::from_value(v).map_err(|e| Error::Command(format!("the levels of the run: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_the_board() {
        // Cut from a real answer of speedrun.com.
        let v = json!({ "data": {
            "runs": [
                { "place": 1, "run": { "weblink": "https://www.speedrun.com/Screeps_World/runs/yow9577z", "date": "2026-12-23", "players": [{ "rel": "user", "id": "8dyv3598" }], "times": { "ingame_t": 8.918 } } },
                { "place": 2, "run": { "weblink": "javascript:x", "date": null, "players": [{ "rel": "guest", "name": "Tigga" }], "times": { "ingame_t": 12.943999999999999 } } },
                { "place": 3, "run": { "players": [], "times": { "ingame_t": 0 } } }
            ],
            "players": { "data": [{ "rel": "user", "id": "8dyv3598", "names": { "international": "_TXR" } }] }
        } });
        let b = parse_board(&v);
        assert_eq!(b.len(), 2);
        assert_eq!((b[0].place, b[0].player.as_str(), b[0].ticks), (1, "_TXR", 8918));
        assert_eq!((b[1].player.as_str(), b[1].ticks, b[1].url.clone()), ("Tigga", 12944, None));
        assert_eq!((place_of(&b, 8000), place_of(&b, 8918), place_of(&b, 9000), place_of(&b, 20000)), (1, 1, 2, 3));
        assert!(parse_board(&json!({ "status": 404 })).is_empty());
    }

    #[test]
    fn errors_a_bot_logs_itself() {
        let re = regex::Regex::new(LOGGED_ERROR).unwrap();
        for l in ["TypeError: x is undefined", "[kernel] Error: no path", "creep failed\n    at run (main:12:5)"] {
            assert!(re.is_match(l), "{l}");
        }
        for l in ["W7N3: spawned harvester", "errors: 0", "no errors", "meet at 12:30"] {
            assert!(!re.is_match(l), "{l}");
        }
        let old: Split = serde_json::from_value(json!({ "rcl": 2, "tick": 400 })).unwrap();
        assert_eq!(old.stats, None);
    }

    #[test]
    fn spawn_between_the_sources_and_the_controller() {
        let mut t = vec![b'0'; 2500];
        // A wall across the room at y = 30 with one gap at x = 40.
        for x in 0..50 {
            t[30 * 50 + x] = if x == 40 { b'0' } else { b'1' };
        }
        let t = String::from_utf8(t).unwrap();
        let (x, y) = spawn_spot(&t, &[(10, 10), (30, 10)], (20, 20)).unwrap();
        assert!((10..=30).contains(&x) && (10..=20).contains(&y), "{x},{y}");
        assert_eq!(spawn_spot(&t, &[(10, 10), (30, 10)], (20, 20)), Some((x, y)), "always the same");
        assert_eq!(spawn_spot(&"1".repeat(2500), &[(10, 10)], (20, 20)), None);
        assert_eq!(spawn_spot(&t, &[], (20, 20)), None);
    }
}
