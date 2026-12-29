//! Running a scenario with `place = "bench"`: on the benchmark server, in start rooms chosen once for the scenario
//! (`rooms`), reset before every run, with players only (no player of yours). `runs` times; a duel's two bots swap
//! rooms every run. One report for all runs, saved like any scenario's. Benchmarks and duels are such scenarios.

use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
    sync::{atomic::AtomicU64, Arc, Mutex},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use crate::{
    api::Api,
    benchmark::{self, BENCH_PROFILE},
    mybots::BotRef,
    scenario::{self, check_results, cli_run, median_value, paused, run_value, save_report, watch, Ctx, DuelScore, Played, PlayerSpec, Report, RunOutcome, Scenario},
    secrets::SecretStore,
    server::ServerCli,
    speedrun, Error, Result,
};

/// What a report says that was saved while its run went on: it stays when the run broke off.
const UNFINISHED: &str = "broken off";

fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Picks `count` rooms out of the free ones (sorted by name): the first, then each next one `distance` rooms from
/// the one before (any free room when no distance is asked).
pub fn pick_rooms(free: &[String], count: usize, distance: Option<u8>) -> Option<Vec<String>> {
    let Some(d) = distance else {
        return (free.len() >= count).then(|| free[..count].to_vec());
    };
    for start in free {
        let mut chain = vec![start.clone()];
        while chain.len() < count {
            let (lx, ly) = crate::duel::room_xy(chain.last().expect("one"))?;
            let next = free.iter().find(|r| {
                !chain.contains(r) && crate::duel::room_xy(r).is_some_and(|(x, y)| (x - lx).abs().max((y - ly).abs()) == d as i32)
            });
            match next {
                Some(r) => chain.push(r.clone()),
                None => break,
            }
        }
        if chain.len() == count {
            return Some(chain);
        }
    }
    None
}

/// The start rooms kept for a bench scenario (chosen at its first run), `@room1` first; None before that.
pub fn kept_rooms(name: &str) -> Option<Vec<String>> {
    let known: BTreeMap<String, String> = std::fs::read_to_string(benchmark::rooms_path()).ok().and_then(|t| serde_json::from_str(&t).ok())?;
    known.get(&format!("scenario:{name}")).map(|v| v.split(' ').map(String::from).collect())
}

/// The scenario's start rooms: chosen once, then kept (in the benchmark server's room file, as `scenario:<name>`),
/// so every bot plays on the same map.
async fn start_rooms(api: &Api, sc: &Scenario) -> Result<Vec<String>> {
    let Some(want) = &sc.rooms else { return Ok(vec![]) };
    let key = format!("scenario:{}", sc.name);
    let path = benchmark::rooms_path();
    let mut known: BTreeMap<String, String> = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if let Some(v) = known.get(&key) {
        let rooms: Vec<String> = v.split(' ').map(String::from).collect();
        if rooms.len() == want.count as usize {
            return Ok(rooms);
        }
    }
    let free = benchmark::free_rooms(api).await?;
    let rooms = pick_rooms(&free, want.count as usize, want.distance).ok_or_else(|| {
        Error::Command(format!(
            "no {} free rooms{} with a controller and two sources",
            want.count,
            want.distance.map(|d| format!(" {d} apart")).unwrap_or_default()
        ))
    })?;
    known.insert(key, rooms.join(" "));
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| Error::io(d, e))?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(&known).expect("json")).map_err(|e| Error::io(&path, e))?;
    Ok(rooms)
}

/// A speedrun's start: the world reset, the player placed and its own code in, all while the simulation stands, so
/// the bot plays from the first tick on. Returns that tick.
async fn respawn(
    ctx: &Ctx<'_>,
    player: &PlayerSpec,
    base: &Path,
    code: Option<&serde_json::Map<String, serde_json::Value>>,
    log: &mut (impl FnMut(&str) + Send),
) -> Result<u64> {
    paused(&ctx.cli, || async {
        speedrun::reset_world(&ctx.cli).await?;
        ctx.create_player(player, base, code, None, log).await?;
        speedrun::start_clock(&ctx.cli, &player.room).await
    })
    .await
}

pub(crate) async fn run(
    path: &Path,
    sc: Scenario,
    bot: Option<BotRef>,
    opponent: Option<BotRef>,
    secrets: Arc<dyn SecretStore>,
    mut log: impl FnMut(&str) + Send,
) -> Result<Report> {
    let base = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let started = now_unix();
    let clock = Instant::now();
    // The bots: A (the bot picked for the run) when a player plays it, B for a duel.
    let wants_a = sc.players.iter().any(|p| p.code.as_deref() == Some("@profile"));
    let a_ref = if wants_a { Some(bot.ok_or_else(|| Error::Profile("pick a bot for the run".into()))?) } else { None };
    let b_ref = if sc.duel { Some(opponent.ok_or_else(|| Error::Profile("pick the second bot for the duel".into()))?) } else { None };
    if let (Some(a), Some(b)) = (&a_ref, &b_ref) {
        if a.key() == b.key() {
            return Err(Error::Profile("a duel needs two different bots".into()));
        }
    }
    let mut code_a = None;
    let mut code_b = None;
    for (r, slot) in [(&a_ref, &mut code_a), (&b_ref, &mut code_b)] {
        if let Some(r) = r {
            let mut l = |m: &str| log(m);
            *slot = Some(crate::mybots::code(r, &mut l).await?);
        }
    }
    let played = |r: &Option<BotRef>, c: &Option<crate::mybots::Code>| match (r, c) {
        (Some(r), Some(c)) => Some(Played { key: r.key(), label: c.label.clone(), version: c.version.clone() }),
        _ => None,
    };

    let bench = benchmark::ensure_running(secrets.as_ref(), sc.mods.as_deref(), &mut log).await?;
    let mods = crate::servers::get(crate::servers::BENCH).map(|i| i.mods()).unwrap_or_default();
    log(&format!("server mods: {}", mods.join(", ")));
    let ctx = Ctx {
        api: Api::new(&bench.url),
        session: None,
        cli: Arc::new(ServerCli::for_profile(BENCH_PROFILE, &bench)?),
        me_id: String::new(),
        profile: BENCH_PROFILE.into(),
        user_ids: Mutex::new(HashMap::new()),
        held: sc.speedrun,
        follow: Some(secrets.clone()),
    };
    // The last run's players are still there to look at: they go now, before free rooms are looked for.
    benchmark::remove_players(&ctx).await?;
    let rooms = start_rooms(&ctx.api, &sc).await?;
    if !rooms.is_empty() {
        log(&format!("start rooms: {}", rooms.join(", ")));
    }
    let old_duration = cli_run(&ctx.cli, "system.getTickDuration()".into()).await.ok().and_then(|s| s.chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse::<u64>().ok());
    if let Some(d) = sc.tick_duration {
        cli_run(&ctx.cli, format!("system.setTickDuration({d})")).await?;
    }

    let placed = sc.placed(&rooms);
    let mut runs: Vec<RunOutcome> = Vec::new();
    // What the report says from the start on; the rest follows.
    let blank = Report {
        scenario: sc.name.clone(),
        file: path.display().to_string(),
        profile: BENCH_PROFILE.into(),
        started,
        git: code_a.as_ref().and_then(|c| c.git.clone()),
        bot: code_a.as_ref().map(|c| format!("{} {}", c.label, c.version)),
        played: played(&a_ref, &code_a),
        ticks_run: 0,
        seconds: 0,
        ended_by: UNFINISHED.into(),
        ok: false,
        checks: vec![],
        samples: vec![],
        events: vec![],
        error: None,
        restored: None,
        filled: BTreeMap::new(),
        place: sc.place,
        opponent: played(&b_ref, &code_b),
        runs: vec![],
        value: None,
        better: sc.better,
        duel: None,
        mods,
    };
    let mut last = None;
    for n in 0..sc.runs {
        if scenario::stopped() {
            break;
        }
        let mut this = placed.clone();
        // A duel's bots swap rooms every second run.
        if sc.duel && n % 2 == 1 {
            let ia = this.players.iter().position(|p| p.code.as_deref() == Some("@profile")).expect("validated");
            let ib = this.players.iter().position(|p| p.code.as_deref() == Some("@opponent")).expect("validated");
            let ra = this.players[ia].room.clone();
            this.players[ia].room = std::mem::replace(&mut this.players[ib].room, ra);
        }
        let room_of = |code: &str| this.players.iter().find(|p| p.code.as_deref() == Some(code)).map(|p| p.room.clone());
        let run_rooms: Vec<String> = if sc.duel {
            [room_of("@profile"), room_of("@opponent")].into_iter().flatten().collect()
        } else {
            let mut r: Vec<String> = this.players.iter().map(|p| p.room.clone()).collect();
            r.dedup();
            r
        };
        log(&format!("run {}/{}: {}", n + 1, sc.runs, run_rooms.join(", ")));
        let run_clock = Instant::now();
        let events = Arc::new(Mutex::new(Vec::new()));
        let tick_now = AtomicU64::new(0);
        let result = async {
            let mut reset: Vec<&String> = this.players.iter().map(|p| &p.room).collect();
            reset.sort();
            reset.dedup();
            for r in reset {
                benchmark::reset_room(&ctx, r).await?;
            }
            if sc.speedrun {
                let start = respawn(&ctx, &this.players[0], &base, code_a.as_ref().map(|c| &c.modules), &mut log).await?;
                // Every level reached is saved at once: a run that breaks off (the app closed) keeps them.
                let mut keep = |splits: &[speedrun::Split]| {
                    let ticks = splits.last().map_or(0, |s| s.tick);
                    let mut all = runs.clone();
                    all.push(RunOutcome {
                        rooms: run_rooms.clone(),
                        ok: false,
                        ticks,
                        ended_by: UNFINISHED.into(),
                        value: None,
                        winner: None,
                        seconds: run_clock.elapsed().as_secs(),
                        error: None,
                        splits: splits.to_vec(),
                    });
                    let _ = save_report(&Report { runs: all, ticks_run: ticks, seconds: clock.elapsed().as_secs(), ..blank.clone() });
                };
                return watch(&ctx, &this, None, &events, &tick_now, None, Some(start), Some(&mut keep), &mut log).await;
            }
            let mut ids = HashMap::new();
            for p in &this.players {
                let id = ctx.create_player(p, &base, code_a.as_ref().map(|c| &c.modules), code_b.as_ref().map(|c| &c.modules), &mut log).await?;
                if let Some(code) = &p.code {
                    ids.insert(code.clone(), id);
                }
            }
            let duel = sc.duel.then(|| (ids["@profile"].clone(), ids["@opponent"].clone()));
            watch(&ctx, &this, None, &events, &tick_now, duel.as_ref().map(|(a, b)| (a.as_str(), b.as_str())), None, None, &mut log).await
        }
        .await;
        let splits = if sc.speedrun && result.is_ok() { speedrun::splits(&ctx.cli).await.unwrap_or_default() } else { vec![] };
        let outcome = match result {
            Ok(w) => {
                let checks = check_results(&this, &w.samples, w.last, &w.specs);
                let mut ticks = w.samples.last().map_or(0, |s| s.tick);
                // A speedrun ends at the tick its level was reached, not at the sample that saw it.
                if let Some(s) = splits.last().filter(|_| w.ended_by.starts_with("stop: ")) {
                    ticks = s.tick;
                }
                let ok = if sc.duel { w.winner == Some('a') } else { checks.iter().all(|c| c.ok) };
                let value = if ok && !sc.duel { run_value(&sc, &w.ended_by, ticks, &checks) } else { None };
                let winner = w.winner.map(|c| c.to_string());
                let who = match w.winner {
                    Some('a') => "A won".to_string(),
                    Some(_) => "B won".to_string(),
                    None if sc.duel => "a draw".to_string(),
                    None => if ok { "passed".into() } else { "failed".into() },
                };
                log(&format!(
                    "run {}: {who} ({}) after {ticks} ticks{}",
                    n + 1,
                    w.ended_by,
                    if sc.duel { format!(", GCL {}:{}", w.gcl.0, w.gcl.1) } else { value.map(|v| format!(", value {v}")).unwrap_or_default() }
                ));
                let o = RunOutcome { rooms: run_rooms, ok, ticks, ended_by: w.ended_by.clone(), value, winner, seconds: run_clock.elapsed().as_secs(), error: None, splits };
                last = Some((checks, w.samples, w.ended_by));
                o
            }
            Err(e) => {
                log(&format!("run {}: error: {e}", n + 1));
                RunOutcome { rooms: run_rooms, ok: false, ticks: 0, ended_by: "error".into(), value: None, winner: None, seconds: run_clock.elapsed().as_secs(), error: Some(e.to_string()), splits: vec![] }
            }
        };
        runs.push(outcome);
    }
    if let (Some(_), Some(d)) = (sc.tick_duration, old_duration) {
        let _ = cli_run(&ctx.cli, format!("system.setTickDuration({d})")).await;
    }

    if runs.is_empty() {
        return Err(Error::Command("stopped before the run began".into()));
    }
    let count = |w: Option<&str>| runs.iter().filter(|r| r.error.is_none() && !(r.winner.is_none() && r.ended_by == scenario::STOPPED) && r.winner.as_deref() == w).count() as u32;
    let duel = sc.duel.then(|| DuelScore { a: count(Some("a")), b: count(Some("b")), draws: count(None) });
    let passed = runs.iter().filter(|r| r.ok).count();
    let ok = match duel {
        Some(d) => d.a > d.b,
        None => passed * 2 > runs.len(),
    };
    let value = if sc.duel { None } else { median_value(&runs) };
    let ended_by = match (duel, runs.len()) {
        (Some(d), _) => format!("A {}, B {}{}", d.a, d.b, if d.draws > 0 { format!(", {} drawn", d.draws) } else { String::new() }),
        (None, 1) => runs[0].ended_by.clone(),
        (None, n) => format!("{passed} of {n} runs passed"),
    };
    let errors: Vec<String> = runs.iter().enumerate().filter_map(|(i, r)| r.error.as_ref().map(|e| format!("run {}: {e}", i + 1))).collect();
    let (checks, samples, _) = last.unwrap_or_default();
    let report = Report {
        ticks_run: runs.last().map_or(0, |r| r.ticks),
        seconds: clock.elapsed().as_secs(),
        ended_by,
        ok: ok && errors.len() < runs.len(),
        checks,
        samples,
        error: (!errors.is_empty()).then(|| errors.join("; ")),
        runs,
        value,
        duel,
        ..blank
    };
    save_report(&report)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rooms_in_a_chain() {
        let free: Vec<String> = ["W1N1", "W2N1", "W3N1", "W5N5"].iter().map(|s| s.to_string()).collect();
        assert_eq!(pick_rooms(&free, 1, None), Some(vec!["W1N1".to_string()]));
        assert_eq!(pick_rooms(&free, 2, Some(2)), Some(vec!["W1N1".to_string(), "W3N1".to_string()]));
        assert_eq!(pick_rooms(&free, 3, Some(1)), Some(vec!["W1N1".to_string(), "W2N1".to_string(), "W3N1".to_string()]));
        assert_eq!(pick_rooms(&free, 2, Some(5)), None);
        assert_eq!(pick_rooms(&free, 5, None), None);
    }
}
