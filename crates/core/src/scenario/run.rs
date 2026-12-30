//! Running a scenario in your local server's world, and what a run on the bench uses too: the server's command line,
//! making players, watching the checks.

use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::mpsc;

use super::{
    cli_command, expect::{unread, UNREAD}, first_number, holds, number_at, parse_expect, run_value, save_report, needs_bot, set_goal, CheckResult, CheckSpec,
    EventLine, Expect, Place, Played, PlayerSpec, Report, RunOutcome, Sample, Scenario,
};
use crate::{
    api::Api,
    deploy,
    events::{Event, Source},
    monitor,
    placeholders,
    profile::{Kind, Profile},
    secrets::SecretStore,
    server::ServerCli,
    session::Session,
    socket, Error, Result,
};

const MAX_EVENTS: usize = 300;

pub(crate) struct Ctx<'a> {
    pub(crate) api: Api,
    /// The signed-in user of the profile; benchmarks run without one.
    pub(crate) session: Option<&'a Session>,
    pub(crate) cli: Arc<ServerCli>,
    pub(crate) me_id: String,
    /// The profile whose server the run plays on.
    pub(crate) profile: String,
    pub(crate) user_ids: Mutex<HashMap<String, Option<String>>>,
    /// The caller holds the simulation paused while players are made (speedruns: no tick before the bot's own code).
    pub(crate) held: bool,
    /// Bench: where the login of the profile "bench" is kept. The player of the bot under test gets it, so the app can
    /// show the run as that player (room view, Empire, World map, console).
    pub(crate) follow: Option<Arc<dyn SecretStore>>,
}

pub(crate) async fn cli_run(cli: &Arc<ServerCli>, js: String) -> Result<String> {
    let cli = cli.clone();
    tokio::task::spawn_blocking(move || cli.run(&js)).await.map_err(|e| Error::Command(e.to_string()))?
}

pub(crate) async fn cli_json(cli: &Arc<ServerCli>, expr: String) -> Result<Value> {
    let cli = cli.clone();
    tokio::task::spawn_blocking(move || cli.json(&expr)).await.map_err(|e| Error::Command(e.to_string()))?
}

pub(crate) fn js(v: impl Serialize) -> String {
    serde_json::to_string(&v).expect("serialisable")
}

/// A random password (30 hex digits) for players STILLSUIT logs in on its own.
pub fn random_password() -> String {
    let mut b = [0u8; 15];
    getrandom::fill(&mut b).expect("random");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

impl Ctx<'_> {
    /// [`paused`], unless the caller holds the simulation already (resuming would end that).
    async fn paused<F, Fut, T>(&self, body: F) -> Result<T>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Result<T>>,
    {
        if self.held { body().await } else { crate::pause::paused(&self.cli, body).await }
    }

    async fn user_id(&self, name: &str) -> Result<Option<String>> {
        match name {
            "me" => return Ok(Some(self.me_id.clone())),
            "any" => return Ok(None),
            _ => {}
        }
        if let Some(id) = self.user_ids.lock().unwrap().get(name) {
            return Ok(id.clone());
        }
        let v = self.api.get_public(&format!("/api/user/find?username={name}")).await;
        let id = v.ok().and_then(|v| v["user"]["_id"].as_str().map(String::from));
        self.user_ids.lock().unwrap().insert(name.into(), id.clone());
        Ok(id)
    }

    async fn objects(&self, room: &str) -> Result<Vec<Value>> {
        Ok(self.api.room_objects(room).await?["objects"].as_array().cloned().unwrap_or_default())
    }

    async fn value(&self, c: &CheckSpec, events: &[(u64, Event)]) -> Result<Value> {
        if let Some(count) = &c.count {
            let room = c.room.as_deref().expect("validated");
            let user = match count.user.as_deref() {
                Some(u) => Some(self.user_id(u).await?.unwrap_or_else(|| format!("<unknown {u}>"))),
                None => None,
            };
            let objects = self.objects(room).await?;
            let matching = objects
                .iter()
                .filter(|o| count.ty.as_deref().is_none_or(|t| o["type"] == t))
                .filter(|o| user.as_deref().is_none_or(|u| o["user"] == u));
            return Ok(match &count.sum {
                Some(path) => json!(matching.map(|o| number_at(o, path)).sum::<f64>()),
                None => json!(matching.count()),
            });
        }
        if c.rcl {
            let room = c.room.as_deref().expect("validated");
            let level = self.objects(room).await?.iter().find(|o| o["type"] == "controller").and_then(|o| o["level"].as_u64());
            return Ok(json!(level.unwrap_or(0)));
        }
        if c.errors {
            return Ok(json!(events.iter().filter(|(_, e)| e.kind == "error" && e.source == Source::Console).count()));
        }
        if let Some(t) = &c.event {
            return Ok(json!(events.iter().filter(|(_, e)| e.source == Source::Bot && &e.kind == t).count()));
        }
        if let Some(re) = &c.console {
            let re = Regex::new(re).expect("validated");
            return Ok(json!(events.iter().filter(|(_, e)| e.source == Source::Console && e.kind == "log" && re.is_match(&e.text)).count()));
        }
        if let Some(path) = &c.memory {
            let session = self.session.ok_or_else(|| Error::Profile("memory checks need a login".into()))?;
            let v = session.get(&format!("/api/user/memory?path={path}")).await?;
            let data = &v["data"];
            return Ok(match data.as_str().and_then(|s| s.starts_with("gz:").then(|| socket::unpack(s))).flatten() {
                Some(text) => serde_json::from_str(&text).unwrap_or(Value::String(text)),
                None => data.clone(),
            });
        }
        unreachable!("validated")
    }

    /// Creates a test player; returns its user id. `code`: a file next to the scenario, `@profile` (the bot under
    /// test, `under_test`), `@opponent` (a duel's second bot) or `@bot:<id>` (a fetched bot from the catalogue).
    pub(crate) async fn create_player(
        &self,
        p: &PlayerSpec,
        base: &Path,
        under_test: Option<&serde_json::Map<String, Value>>,
        opponent: Option<&serde_json::Map<String, Value>>,
        log: &mut impl FnMut(&str),
    ) -> Result<String> {
        let objects = self.objects(&p.room).await?;
        let ctl = objects.iter().find(|o| o["type"] == "controller").ok_or_else(|| Error::Command(format!("{} has no controller", p.room)))?;
        if ctl["user"].is_string() || ctl["reservation"].is_object() {
            return Err(Error::Command(format!("{} is taken", p.room)));
        }
        if self.user_id(&p.name).await?.is_some() {
            return Err(Error::Command(format!("a player {} exists already", p.name)));
        }
        let id_of = || async {
            cli_json(&self.cli, format!("storage.db.users.findOne({{ username: {} }}).then((u) => u && u._id)", js(&p.name)))
                .await?
                .as_str()
                .map(String::from)
                .ok_or_else(|| Error::Command(format!("player {} was not created", p.name)))
        };
        let id = if let Some(code) = &p.code {
            // As a person would start: an account (screepsmod-auth), the code uploaded, then the first spawn placed. So
            // nothing but this code ever plays for it.
            let modules = if code == "@profile" {
                under_test.cloned().ok_or_else(|| Error::Profile("code = \"@profile\": pick a bot for the run".into()))?
            } else if code == "@opponent" {
                opponent.cloned().ok_or_else(|| Error::Profile("code = \"@opponent\": pick the second bot for the duel".into()))?
            } else if let Some(id) = code.strip_prefix("@bot:") {
                crate::bots::load_modules(id)?
            } else {
                let path = base.join(code);
                let text = std::fs::read_to_string(&path).map_err(|e| Error::io(&path, e))?;
                serde_json::Map::from_iter([("main".to_string(), Value::String(text))])
            };
            let (x, y) = match p.spawn {
                Some((x, y)) => (x as i32, y as i32),
                None => {
                    let at = |o: &Value| Some((o["x"].as_i64()? as i32, o["y"].as_i64()? as i32));
                    let sources: Vec<(i32, i32)> = objects.iter().filter(|o| o["type"] == "source").filter_map(at).collect();
                    let terrain = self.api.room_terrain(&p.room, None).await?;
                    at(ctl)
                        .and_then(|c| crate::speedrun::spawn_spot(&terrain, &sources, c))
                        .ok_or_else(|| Error::Command(format!("no good place for a spawn in {}; give one: spawn = [x, y]", p.room)))?
                }
            };
            let follow = self.follow.as_ref().filter(|_| code == "@profile");
            let password = follow.map(|s| crate::benchmark::password(s.as_ref())).unwrap_or_else(random_password);
            self.api.post_public("/api/register/submit", &json!({ "username": p.name, "password": password })).await?;
            let token = self.api.signin(&p.name, &password).await?;
            self.api.post_authed("/api/user/code", &token, &json!({ "branch": "default", "modules": modules })).await?;
            self.api.post_authed("/api/game/place-spawn", &token, &json!({ "room": p.room, "x": x, "y": y, "name": "Spawn1" })).await?;
            // The speedrun mod of open-screeps restarts the world for an upload when the player has a room. The upload
            // came first, but it looks a moment later: take back a restart it may have planned.
            cli_run(&self.cli, "storage.env.set('speedrun:status', 'running')".into()).await?;
            if let Some(s) = follow {
                // Only for watching: the run goes on without it.
                if let Err(e) = crate::benchmark::sign_in(&p.name, &password, s.as_ref()) {
                    log(&format!("profile bench could not be logged in as {}: {e}", p.name));
                }
            }
            log(&format!("player {}: {code} in {}, spawn at {x},{y}", p.name, p.room));
            id_of().await?
        } else {
            let bot = p.bot.as_deref().expect("validated");
            let at = p.spawn.map(|(x, y)| format!(", x: {x}, y: {y}")).unwrap_or_default();
            cli_run(&self.cli, format!("bots.spawn({}, {}, {{ username: {}{at} }})", js(bot), js(&p.room), js(&p.name))).await?;
            log(&format!("player {}: the server's bot {bot} in {}", p.name, p.room));
            id_of().await?
        };
        self.user_ids.lock().unwrap().remove(&p.name);

        if p.rcl.is_some() || p.towers.is_some() {
            let spawn = cli_json(&self.cli, format!("storage.db[\"rooms.objects\"].findOne({{ type: \"spawn\", user: {} }})", js(&id))).await?;
            let (sx, sy) = (spawn["x"].as_i64().unwrap_or(25), spawn["y"].as_i64().unwrap_or(25));
            let terrain = self.api.room_terrain(&p.room, None).await?;
            let mut taken: std::collections::HashSet<(i64, i64)> =
                self.objects(&p.room).await?.iter().filter_map(|o| Some((o["x"].as_i64()?, o["y"].as_i64()?))).collect();
            let mut tiles = Vec::new();
            let want = p.towers.unwrap_or(0) as usize;
            'outer: for r in 2..=4i64 {
                for dx in -r..=r {
                    for dy in -r..=r {
                        if tiles.len() >= want {
                            break 'outer;
                        }
                        let (x, y) = (sx + dx, sy + dy);
                        if dx.abs().max(dy.abs()) != r || !(3..=46).contains(&x) || !(3..=46).contains(&y) {
                            continue;
                        }
                        if terrain.as_bytes()[(y * 50 + x) as usize] & 1 == 1 || taken.contains(&(x, y)) {
                            continue;
                        }
                        taken.insert((x, y));
                        tiles.push((x, y));
                    }
                }
            }
            let level = p.rcl.map(|l| l.max(if want > 0 { 3 } else { 1 }));
            self.paused(|| async {
                if let Some(l) = level {
                    cli_run(&self.cli, format!(
                        "storage.db[\"rooms.objects\"].update({{ room: {}, type: \"controller\" }}, {{ $set: {{ level: {l}, progress: 0, safeMode: null, safeModeAvailable: 0, safeModeCooldown: null }} }})",
                        js(&p.room)
                    ))
                    .await?;
                }
                for (x, y) in &tiles {
                    let tower = json!({
                        "type": "tower", "x": x, "y": y, "room": p.room, "user": id, "notifyWhenAttacked": true,
                        "store": { "energy": 1000 }, "storeCapacityResource": { "energy": 1000 }, "hits": 3000, "hitsMax": 3000,
                        "actionLog": { "attack": null, "heal": null, "repair": null }
                    });
                    cli_run(&self.cli, format!("storage.db[\"rooms.objects\"].insert({tower})")).await?;
                }
                Ok(())
            })
            .await?;
            log(&format!("player {}: RCL {}, {} towers", p.name, level.map(|l| l.to_string()).unwrap_or_else(|| "unchanged".into()), tiles.len()));
        }
        Ok(id)
    }

    pub(crate) async fn remove_player(&self, p: &PlayerSpec) -> Result<()> {
        // bots.removeUser only takes players marked as bots; the name in the mark does not matter.
        cli_run(&self.cli, format!("storage.db.users.update({{ username: {} }}, {{ $set: {{ bot: 'test' }} }})", js(&p.name))).await?;
        cli_run(&self.cli, format!("bots.removeUser({})", js(&p.name))).await?;
        Ok(())
    }
}

/// What watching a run gave.
pub(crate) struct Watched {
    pub(crate) samples: Vec<Sample>,
    pub(crate) last: Vec<Value>,
    pub(crate) specs: Vec<Expect>,
    pub(crate) ended_by: String,
    /// Duels: 'a', 'b', or none (a draw).
    pub(crate) winner: Option<char>,
    pub(crate) gcl: (u64, u64),
}

/// One CLI expression: spawns and GCL (control points) of two players, `[[spawns, gcl], [spawns, gcl]]`.
fn duel_look(a: &str, b: &str) -> String {
    format!(
        "Promise.all([{a}, {b}].map((id) => Promise.all([storage.db['rooms.objects'].find({{ type: 'spawn', user: id }}), storage.db.users.findOne({{ _id: id }})]).then(([s, u]) => [s.length, (u && u.gcl) || 0])))",
        a = js(a),
        b = js(b)
    )
}

static STOP: AtomicBool = AtomicBool::new(false);

/// Ends the run going on at its next look (within a second once it plays); its report is kept, with what it reached.
pub fn stop() {
    STOP.store(true, Ordering::Relaxed);
}
pub(crate) fn stopped() -> bool {
    STOP.load(Ordering::Relaxed)
}
/// What a run ended by [`stop`] says it ended by.
pub const STOPPED: &str = "stopped by you";

/// The run going on in this process: its profile and the game tick it counts from.
static RUN_START: Mutex<Option<(String, u64)>> = Mutex::new(None);

/// The game tick the run going on on this profile's server counts its ticks from, if one plays.
pub fn run_start(profile: &str) -> Option<u64> {
    RUN_START.lock().unwrap().as_ref().filter(|(p, _)| p == profile).map(|(_, t)| *t)
}

/// Tells [`run_start`] of a run until it is dropped, however the run ends.
struct Counting;
impl Counting {
    fn from(profile: &str, tick: u64) -> Self {
        *RUN_START.lock().unwrap() = Some((profile.to_string(), tick));
        Self
    }
}
impl Drop for Counting {
    fn drop(&mut self) {
        *RUN_START.lock().unwrap() = None;
    }
}

/// What a run on the bench does differently than its file says.
#[derive(Debug, Clone, Default)]
pub struct BenchOptions {
    /// This speedrun mod in the place of the one the scenario names.
    pub speedrun_mod: Option<String>,
    /// A speedrun: to this room level.
    pub goal: Option<u8>,
}

/// Told about every room level a speedrun reached, with all of them so far.
pub(crate) type OnLevels<'a> = &'a mut (dyn FnMut(&[crate::speedrun::Split]) + Send);

/// Watches a run from tick 0: steps at their ticks, a sample of every check every `sample_every` seconds, until a
/// stop check holds, the ticks are up, or (`duel`: the two players' ids) one side has no spawn left. `start`: the
/// game tick to count from (none: now).
#[allow(clippy::too_many_arguments)]
pub(crate) async fn watch(
    ctx: &Ctx<'_>,
    sc: &Scenario,
    session: Option<&Session>,
    events: &Arc<Mutex<Vec<(u64, Event)>>>,
    tick_now: &AtomicU64,
    duel: Option<(&str, &str)>,
    start: Option<u64>,
    mut on_levels: Option<OnLevels<'_>>,
    log: &mut (impl FnMut(&str) + Send),
) -> Result<Watched> {
    let game_time = || async { ctx.api.get_public("/api/game/time").await.map(|v| v["time"].as_u64().unwrap_or(0)) };
    let t0 = match start {
        Some(t) => t,
        None => game_time().await?,
    };
    let _counting = Counting::from(&ctx.profile, t0);
    let clock = Instant::now();
    let deadline = clock + Duration::from_secs(sc.ticks * 5 + 300);
    let specs: Vec<Expect> = sc.checks.iter().map(|c| parse_expect(&c.expect)).collect::<Result<_>>()?;
    let mut done = vec![false; sc.steps.len()];
    let mut samples = Vec::new();
    let mut last: Vec<Value>;
    let ended_by;
    let mut winner = None;
    let mut gcl = (0, 0);
    let mut levels = 0;
    loop {
        let tick = game_time().await?.saturating_sub(t0);
        tick_now.store(tick, Ordering::Relaxed);
        for (i, s) in sc.steps.iter().enumerate() {
            if done[i] || s.at > tick {
                continue;
            }
            done[i] = true;
            if let Some(c) = &s.console {
                session.ok_or_else(|| Error::Profile("console steps need your player".into()))?.console(c).await?;
                log(&format!("tick {tick}: console {c}"));
            } else if let Some(c) = &s.cli {
                let out = cli_run(&ctx.cli, cli_command(c, &ctx.me_id)).await?;
                log(&format!("tick {tick}: cli → {}", out.chars().take(120).collect::<String>()));
            }
            events.lock().unwrap().push((tick, Event::new(Source::Server, "step", None, format!("step at {}", s.at))));
        }
        let snapshot = events.lock().unwrap().clone();
        let mut values = Vec::new();
        for c in &sc.checks {
            values.push(ctx.value(c, &snapshot).await.unwrap_or_else(|e| json!(format!("{UNREAD}{e}"))));
        }
        let summary: Vec<String> = sc.checks.iter().zip(&values).map(|(c, v)| format!("{}={}", c.name, v)).collect();
        log(&format!("tick {tick}: {}", summary.join(", ")));
        samples.push(Sample { tick, values: values.clone() });
        last = values;
        if let Some(on) = on_levels.as_mut() {
            // A look that fails is no reason to end the run: the next one has them all.
            let splits = crate::speedrun::splits(&ctx.cli).await.unwrap_or_default();
            if splits.len() > levels {
                for s in &splits[levels..] {
                    log(&format!("RCL {} at tick {}", s.rcl, s.tick));
                }
                levels = splits.len();
                on(&splits);
            }
        }
        if let Some((a, b)) = duel {
            let v = cli_json(&ctx.cli, duel_look(a, b)).await?;
            let n = |i: usize, j: usize| v[i][j].as_f64().unwrap_or(0.0) as u64;
            let (sa, ga, sb, gb) = (n(0, 0), n(0, 1), n(1, 0), n(1, 1));
            gcl = (ga, gb);
            let out = tick >= sc.ticks || Instant::now() > deadline;
            if let Some((w, by)) = crate::duel::decide(sa, sb, ga, gb, out) {
                winner = w;
                ended_by = format!("duel: {by}");
                break;
            }
            log(&format!("tick {tick}: spawns {sa}:{sb}, GCL {ga}:{gb}"));
        }
        if let Some(c) = sc.checks.iter().zip(&specs).zip(&last).find(|((c, e), v)| c.stop && holds(e, v)).map(|((c, _), _)| c) {
            ended_by = format!("stop: {}", c.name);
            break;
        }
        if tick >= sc.ticks {
            ended_by = "ticks".to_string();
            break;
        }
        if Instant::now() > deadline {
            ended_by = "time limit (server too slow)".to_string();
            break;
        }
        if stopped() {
            ended_by = STOPPED.to_string();
            break;
        }
        let next = Instant::now() + Duration::from_secs(sc.sample_every);
        while Instant::now() < next && !stopped() {
            tokio::time::sleep(Duration::from_millis(500).min(next.saturating_duration_since(Instant::now()))).await;
        }
    }
    Ok(Watched { samples, last, specs, ended_by, winner, gcl })
}

/// The checks' results at the end of a run (`always` ones: the first sample where they broke, if any; a
/// look that failed breaks nothing, but the last one has to be there).
pub(crate) fn check_results(sc: &Scenario, samples: &[Sample], last: Vec<Value>, specs: &[Expect]) -> Vec<CheckResult> {
    sc.checks
        .iter()
        .zip(specs)
        .zip(last)
        .enumerate()
        .map(|(i, ((c, e), v))| {
            let broken = c.always.then(|| samples.iter().find_map(|s: &Sample| s.values.get(i).filter(|v| !unread(v) && !holds(e, v)).cloned())).flatten();
            match broken {
                Some(bad) => CheckResult { name: c.name.clone(), expect: c.expect.clone(), ok: false, value: bad },
                None => CheckResult { name: c.name.clone(), expect: c.expect.clone(), ok: holds(e, &v), value: v },
            }
        })
        .collect()
}

fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// The snapshot a scenario's run keeps of the world before it (one per scenario, replaced by the next run).
pub fn snapshot_name(scenario: &str) -> String {
    let clean: String = scenario.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).take(50).collect();
    format!("before-{clean}")
}

/// Runs a scenario on a local profile. `bot`: what plays as your player (and as players with `code = "@profile"`);
/// without one, the bot the profile suggests for deploy. `restore`: put the world back afterwards (none: as the
/// scenario says).
/// Runs a scenario: in the world of a local profile (`name`, `profile`), or on the benchmark server (`place =
/// "bench"`; the profile is not used). `bot`: the bot picked for the run; `opponent`: a duel's second bot. `answers`: to
/// what the scenario asks; what is missing is taken from the run before.
#[allow(clippy::too_many_arguments)]
pub async fn run(
    path: &Path,
    name: &str,
    profile: &Profile,
    bot: Option<crate::mybots::BotRef>,
    opponent: Option<crate::mybots::BotRef>,
    restore: Option<bool>,
    bench: BenchOptions,
    answers: &BTreeMap<String, String>,
    secrets: Arc<dyn SecretStore>,
    mut log: impl FnMut(&str) + Send,
) -> Result<Report> {
    let mut sc = Scenario::load(path)?;
    // A server an earlier run left standing (the program ended in the middle of it).
    let _ = tokio::task::spawn_blocking(crate::pause::release_left).await;
    STOP.store(false, Ordering::Relaxed);
    if sc.place == Place::Bench {
        if let (Some(m), Some(mods)) = (bench.speedrun_mod, &sc.mods) {
            sc.mods = Some(crate::mods::swap_speedrun(mods, &m)?);
        }
        if let Some(rcl) = bench.goal {
            set_goal(&mut sc, rcl)?;
        }
        return crate::bench_run::run(path, sc, bot, opponent, secrets, log).await;
    }
    let base = path.parent().map(Path::to_path_buf).unwrap_or_default();
    if profile.kind != Kind::Local {
        return Err(Error::Profile(format!("scenarios change the world; profile {name} is not local")));
    }
    let (sc, mut filled) = placeholders::ask(&sc, answers)?;
    let session = Session::open(name, profile, secrets.as_ref()).await?;
    let me = session.me().await?;
    let (sc, found) = placeholders::rooms(&sc, &session, &me.id).await?;
    for (what, room) in &found {
        log(&format!("{}: {room}", placeholders::about(what)));
    }
    filled.extend(found);
    // Before anything changes: the world as it is.
    let snapshot = if restore.unwrap_or(sc.restore) {
        let info = crate::snapshots::server_of(profile).ok_or_else(|| {
            Error::Profile(format!("putting the world back needs one of STILLSUIT's servers; profile {name} uses its own compose file (run it with the world kept: --keep-world, or World after a run: keep the changes)"))
        })?;
        let snap = snapshot_name(&sc.name);
        log("saving the world…");
        let (i, n) = (info.clone(), snap.clone());
        let taken = tokio::task::spawn_blocking(move || crate::snapshots::take(&i, &n)).await.map_err(|e| Error::Command(e.to_string()))??;
        log(&format!("world saved as snapshot {snap} ({} KB); it is put back after the run", taken.bytes / 1024));
        Some((info, snap))
    } else {
        None
    };
    let ctx = Ctx {
        api: Api::new(&profile.url),
        session: Some(&session),
        cli: Arc::new(ServerCli::for_profile(name, profile)?),
        me_id: me.id.clone(),
        profile: name.to_string(),
        user_ids: Mutex::new(HashMap::new()),
        held: false,
        follow: None,
    };
    let started = now_unix();
    let clock = Instant::now();

    // Events (console errors, bot events) for checks and the report.
    let events: Arc<Mutex<Vec<(u64, Event)>>> = Arc::new(Mutex::new(Vec::new()));
    let tick_now = Arc::new(AtomicU64::new(0));
    let (tx, mut rx) = mpsc::channel(512);
    let mon = tokio::spawn(monitor::run(name.into(), profile.clone(), secrets.clone(), tx, Duration::from_secs(3600)));
    let collector = {
        let (events, tick_now) = (events.clone(), tick_now.clone());
        tokio::spawn(async move {
            while let Some(e) = rx.recv().await {
                if e.kind == "monitor" || (e.kind == "log" && e.source == Source::Console && events.lock().unwrap().len() > 5000) {
                    continue;
                }
                events.lock().unwrap().push((tick_now.load(Ordering::Relaxed), e));
            }
        })
    };

    let old_duration = first_number(&cli_run(&ctx.cli, "system.getTickDuration()".into()).await?);
    let mut created: Vec<&PlayerSpec> = Vec::new();
    let mut git = None;
    let mut bot_label = None;
    let mut played = None;

    let body = async {
        let code = if needs_bot(&sc) {
            let bot = bot.clone().or_else(|| profile.bot.clone().map(crate::mybots::BotRef::Mine)).ok_or_else(|| Error::Profile("pick a bot for the run".into()))?;
            let mut l = |s: &str| log(s);
            let c = crate::mybots::code(&bot, &mut l).await?;
            played = Some(Played { key: bot.key(), label: c.label.clone(), version: c.version.clone() });
            Some(c)
        } else {
            None
        };
        if let Some(c) = &code {
            git = c.git.clone();
            bot_label = Some(format!("{} {}", c.label, c.version));
            if sc.deploy {
                deploy::deploy(name, profile, &session, c, |s| log(s)).await?;
            }
        }
        for p in &sc.players {
            ctx.create_player(p, &base, code.as_ref().map(|c| &c.modules), None, &mut log).await?;
            created.push(p);
        }
        if let Some(d) = sc.tick_duration {
            cli_run(&ctx.cli, format!("system.setTickDuration({d})")).await?;
            log(&format!("tick duration {d} ms"));
        }
        // Give the monitor a moment to connect before tick 0.
        tokio::time::sleep(Duration::from_secs(2)).await;
        let w = watch(&ctx, &sc, Some(&session), &events, &tick_now, None, None, None, &mut log).await?;
        Ok::<_, Error>((w.samples, w.last, w.specs, w.ended_by))
    };
    let outcome = body.await;

    // Clean up whatever happened.
    let mut cleanup_errors = Vec::new();
    if let (Some(_), Some(d)) = (sc.tick_duration, old_duration) {
        if let Err(e) = cli_run(&ctx.cli, format!("system.setTickDuration({d})")).await {
            cleanup_errors.push(e.to_string());
        }
    }
    for p in created.iter().filter(|p| !p.keep) {
        match ctx.remove_player(p).await {
            Ok(()) => log(&format!("player {} removed", p.name)),
            Err(e) => cleanup_errors.push(e.to_string()),
        }
    }
    mon.abort();
    collector.abort();
    let mut restored = None;
    if let Some((info, snap)) = snapshot {
        let (s, n) = (secrets.clone(), snap.clone());
        let (ltx, mut lrx) = mpsc::unbounded_channel::<String>();
        let job = tokio::task::spawn_blocking(move || {
            crate::snapshots::restore(&info, &n, s.as_ref(), Duration::from_secs(600), &mut |line| {
                let _ = ltx.send(line.to_string());
            })
        });
        while let Some(line) = lrx.recv().await {
            log(&line);
        }
        match job.await.map_err(|e| Error::Command(e.to_string())).and_then(|r| r) {
            Ok(()) => restored = Some(snap),
            Err(e) => cleanup_errors.push(format!("putting the world back: {e}")),
        }
    }

    let ticks_run = tick_now.load(Ordering::Relaxed);
    let event_lines: Vec<EventLine> = events
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, e)| !(e.source == Source::Console && e.kind == "log"))
        .take(MAX_EVENTS)
        .map(|(t, e)| EventLine { tick: *t, kind: e.kind.clone(), text: e.text.chars().take(300).collect() })
        .collect();
    let (samples, checks, ended_by, error) = match outcome {
        Ok((samples, last, specs, ended_by)) => {
            let checks = check_results(&sc, &samples, last, &specs);
            (samples, checks, ended_by, None)
        }
        Err(e) => (vec![], vec![], "error".to_string(), Some(e.to_string())),
    };
    let error = match (error, cleanup_errors.is_empty()) {
        (Some(e), _) => Some(e),
        (None, false) => Some(format!("cleanup: {}", cleanup_errors.join("; "))),
        (None, true) => None,
    };
    let ok = error.is_none() && checks.iter().all(|c: &CheckResult| c.ok);
    let value = if ok { run_value(&sc, &ended_by, ticks_run, &checks) } else { None };
    let ended_by_copy = ended_by.clone();
    let report = Report {
        scenario: sc.name.clone(),
        file: path.display().to_string(),
        profile: name.into(),
        started,
        git,
        bot: bot_label,
        played,
        ticks_run,
        seconds: clock.elapsed().as_secs(),
        ended_by,
        ok,
        checks,
        samples,
        events: event_lines,
        error: error.clone(),
        restored,
        filled,
        place: Place::World,
        opponent: None,
        runs: vec![RunOutcome { rooms: vec![], ok, ticks: ticks_run, ended_by: ended_by_copy, value, winner: None, seconds: clock.elapsed().as_secs(), error, splits: vec![] }],
        value,
        better: sc.better,
        duel: None,
        mods: crate::snapshots::server_of(profile).map(|i| i.mods()).unwrap_or_default(),
    };
    save_report(&report)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_tells_its_start_while_it_plays() {
        let run = Counting::from("bench-x", 54073);
        assert_eq!(run_start("bench-x"), Some(54073));
        assert_eq!(run_start("local"), None);
        drop(run);
        assert_eq!(run_start("bench-x"), None);
    }
}
