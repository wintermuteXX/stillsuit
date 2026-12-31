//! The world map: who owns which room, novice and respawn zones, signs; and the terrain pictures.
//! - `POST /api/game/map-stats {rooms, statName: "minerals0", shard}` answers per room `status` ("normal", "out of
//!   borders"), `own {user, level}` (level 0: reserved), `novice` / `respawnArea` (unix ms until the zone ends),
//!   `sign {user, text, time}`, `isPowerEnabled`, `minerals0 {type, density}` (not in highway rooms), and
//!   `users {id: {username, badge}}`. ("owner0" gives the same without the minerals.) The MMO allows 60 of these an hour but
//!   400 rooms in one, so the map asks in blocks of 20 × 20 rooms and keeps each block 12 hours on disk; when the
//!   server does not answer, an older one stands in. Other servers have no such limit and can start a new world: there a
//!   block is kept 15 minutes, in memory.
//! - [`reset`] forgets everything kept for a shard's map.
//! - Terrain: the official server's map pictures, `https://d3os7yery2usni.cloudfront.net/map/<shard>/<room>.png`
//!   (150 × 150, unchanged since 2018); kept on disk once fetched. Private and local servers have their own
//!   terrain and no such pictures: there it is drawn from `room-terrain` ([`server_terrain_png`]), kept in memory
//!   for the session (a local world can be replaced, so not on disk).
//! - Sources are not on the map: `room-objects` of one room tells, asked only for the room the player looks at and
//!   kept for the session (sources do not change). The owner's rank: the World and Power boards of this season.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    paths,
    rooms::{self, RoomXY},
    session::Session,
    Error, Result,
};

pub const BLOCK: i32 = 20;
pub const KEEP: Duration = Duration::from_secs(15 * 60);
/// Official servers: blocks on disk are used this long, and up to `KEEP_OLD` when the server does not answer.
const KEEP_DISK: Duration = Duration::from_secs(12 * 3600);
const KEEP_OLD: Duration = Duration::from_secs(7 * 24 * 3600);
const CDN: &str = "https://d3os7yery2usni.cloudfront.net/map";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MapRoom {
    pub room: String,
    /// False outside the world's borders.
    pub exists: bool,
    pub owner: Option<String>,
    /// Controller level; 0 when reserved.
    pub level: Option<u32>,
    pub novice: bool,
    pub respawn: bool,
    /// Unix ms when the novice or respawn zone ends.
    pub zone_until: Option<i64>,
    pub sign: Option<String>,
    pub sign_by: Option<String>,
    pub power_enabled: bool,
    /// Mineral type ("H", "O", …) and density (1 low … 4 ultra).
    pub mineral: Option<String>,
    pub density: Option<u32>,
}

/// The block a room lies in (blocks of `BLOCK` rooms, aligned so that each holds whole sectors).
pub fn block_of(p: RoomXY) -> (i32, i32) {
    (p.x.div_euclid(BLOCK), p.y.div_euclid(BLOCK))
}

/// The rooms of a block, row by row.
pub fn block_rooms(bx: i32, by: i32) -> Vec<String> {
    let mut out = Vec::with_capacity((BLOCK * BLOCK) as usize);
    for y in by * BLOCK..(by + 1) * BLOCK {
        for x in bx * BLOCK..(bx + 1) * BLOCK {
            out.push(rooms::name(RoomXY { x, y }));
        }
    }
    out
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// The rooms of a `map-stats` answer; `now` in unix ms decides whether a zone still holds.
pub fn parse(v: &Value, rooms: &[String], now: i64) -> Vec<MapRoom> {
    let user = |id: Option<&str>| id.and_then(|u| v["users"][u]["username"].as_str()).map(String::from);
    rooms
        .iter()
        .map(|r| {
            let st = &v["stats"][r];
            let until = |k: &str| st[k].as_f64().map(|t| t as i64).filter(|t| *t > now);
            let novice = until("novice");
            let respawn = until("respawnArea");
            let text = st["sign"]["text"].as_str().filter(|t| !t.is_empty()).map(String::from);
            MapRoom {
                room: r.clone(),
                exists: st.is_object() && st["status"].as_str() != Some("out of borders"),
                owner: user(st["own"]["user"].as_str()),
                level: st["own"]["level"].as_u64().map(|l| l as u32),
                novice: novice.is_some(),
                respawn: respawn.is_some(),
                zone_until: novice.or(respawn),
                sign_by: text.as_ref().and_then(|_| user(st["sign"]["user"].as_str())),
                sign: text,
                power_enabled: st["isPowerEnabled"].as_bool().unwrap_or(false),
                mineral: st["minerals0"]["type"].as_str().map(String::from),
                density: st["minerals0"]["density"].as_u64().map(|d| d as u32),
            }
        })
        .collect()
}

/// A block of the map and when it was read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MapBlock {
    /// Unix ms.
    pub at: i64,
    pub rooms: Vec<MapRoom>,
    /// Why this is an old one: what the server said when it was asked for a new one.
    #[serde(default)]
    pub problem: Option<String>,
}

impl MapBlock {
    fn age(&self, now: i64) -> Duration {
        Duration::from_millis(now.saturating_sub(self.at).max(0) as u64)
    }

    /// Without the novice and respawn zones that ended since it was read.
    fn without_ended_zones(mut self, now: i64) -> Self {
        for r in self.rooms.iter_mut().filter(|r| r.zone_until.is_some_and(|t| t <= now)) {
            (r.novice, r.respawn, r.zone_until) = (false, false, None);
        }
        self
    }
}

/// Whether an address is one of the official servers.
pub fn official(base: &str) -> bool {
    reqwest::Url::parse(base).ok().and_then(|u| u.host_str().map(crate::ratelimit::is_official)).unwrap_or(false)
}

/// What the keys of a shard's blocks and rooms begin with in the memory caches.
fn key_start(base: &str, shard: Option<&str>) -> String {
    format!("{}|{}|", base.trim_end_matches('/'), shard.unwrap_or(""))
}

fn block_dir(base: &str, shard: Option<&str>) -> PathBuf {
    let shard = shard.filter(|s| valid_shard(s)).unwrap_or("_");
    paths::data_dir().join("map-blocks").join(source_folder(base)).join(shard)
}

fn block_file(base: &str, shard: Option<&str>, bx: i32, by: i32) -> PathBuf {
    block_dir(base, shard).join(format!("{bx}_{by}.json"))
}

fn read_block(file: &Path) -> Option<MapBlock> {
    let b: MapBlock = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    (b.rooms.len() == (BLOCK * BLOCK) as usize).then_some(b)
}

/// A block that cannot be written is asked for again next time.
fn write_block(file: &Path, b: &MapBlock) {
    let _ = file.parent().map(std::fs::create_dir_all);
    if let Ok(text) = serde_json::to_vec(b) {
        let _ = std::fs::write(file, text);
    }
}

fn remove_dir(dir: &Path) -> Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::Api(format!("{}: {e}", dir.display()))),
        _ => Ok(()),
    }
}

/// Forgets what is kept for the map of a server's shard: owners, terrain, room facts and the server's badges.
pub async fn reset(base: &str, shard: Option<&str>) -> Result<()> {
    if shard.is_some_and(|s| !valid_shard(s)) {
        return Err(Error::Profile("no such shard".into()));
    }
    let start = key_start(base, shard);
    cache().lock().unwrap().retain(|k, _| !k.starts_with(&start));
    facts_cache().lock().unwrap().retain(|k, _| !k.starts_with(&start));
    let server = format!("{}|", base.trim_end_matches('/'));
    drawn().lock().unwrap().retain(|k, _| !k.starts_with(&server));
    if !official(base) {
        return Ok(());
    }
    remove_dir(&block_dir(base, shard))?;
    remove_dir(&crate::badges::folder(base))?;
    if let Some(shard) = shard {
        if let Some(dir) = terrain_file(&map_source(base).await, shard, "x").parent() {
            remove_dir(dir)?;
        }
    }
    Ok(())
}

type Blocks = Mutex<HashMap<String, MapBlock>>;

fn cache() -> &'static Blocks {
    static C: OnceLock<Blocks> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// One block of the map; `fresh` asks again unless the last answer is under 2 minutes old. If the server does not
/// answer, an older block comes back with its `problem`.
pub async fn block(s: &Session, bx: i32, by: i32, fresh: bool) -> Result<MapBlock> {
    if !(-10..10).contains(&bx) || !(-10..10).contains(&by) {
        return Err(Error::Profile(format!("no such map block {bx},{by}")));
    }
    let base = s.api.base().to_string();
    let file = official(&base).then(|| block_file(&base, s.shard.as_deref(), bx, by));
    let key = format!("{}{bx}|{by}", key_start(&base, s.shard.as_deref()));
    let now = now_ms();
    let kept = {
        let mut c = cache().lock().unwrap();
        if let (None, Some(b)) = (c.get(&key), file.as_deref().and_then(read_block)) {
            c.insert(key.clone(), b);
        }
        c.get(&key).cloned().map(|b| b.without_ended_zones(now))
    };
    let keep = if file.is_some() { KEEP_DISK } else { KEEP };
    if let Some(b) = &kept {
        if b.age(now) < if fresh { Duration::from_secs(120) } else { keep } {
            return Ok(b.clone());
        }
    }
    let names = block_rooms(bx, by);
    let mut body = json!({ "rooms": names, "statName": "minerals0" });
    if let Some(sh) = &s.shard {
        body["shard"] = json!(sh);
    }
    let v = match s.post("/api/game/map-stats", &body).await {
        Ok(v) => v,
        Err(e) => return kept.filter(|b| file.is_some() && b.age(now) < KEEP_OLD).map(|b| MapBlock { problem: Some(e.to_string()), ..b }).ok_or(e),
    };
    let out = MapBlock { at: now_ms(), rooms: parse(&v, &names, now_ms()), problem: None };
    if let Some(f) = &file {
        write_block(f, &out);
    }
    cache().lock().unwrap().insert(key, out.clone());
    Ok(out)
}

/// Every block kept for a shard's map, however old: from the disk (official servers), else from memory.
pub fn kept_blocks(base: &str, shard: Option<&str>) -> Vec<MapBlock> {
    if !official(base) {
        let start = key_start(base, shard);
        return cache().lock().unwrap().iter().filter(|(k, _)| k.starts_with(&start)).map(|(_, b)| b.clone()).collect();
    }
    let files = std::fs::read_dir(block_dir(base, shard)).into_iter().flatten().flatten();
    files.filter_map(|f| read_block(&f.path())).collect()
}

/// What the map does not tell about a room, from its objects.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RoomFacts {
    pub sources: usize,
    pub controller: bool,
    pub keeper_lairs: usize,
    pub portals: usize,
}

pub fn parse_facts(v: &Value) -> RoomFacts {
    let objs = v["objects"].as_array().map(|a| a.as_slice()).unwrap_or_default();
    let n = |t: &str| objs.iter().filter(|o| o["type"] == t).count();
    RoomFacts { sources: n("source"), controller: n("controller") > 0, keeper_lairs: n("keeperLair"), portals: n("portal") }
}

fn facts_cache() -> &'static Mutex<HashMap<String, RoomFacts>> {
    static C: OnceLock<Mutex<HashMap<String, RoomFacts>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// Sources and the like of one room; read once per session.
pub async fn room_facts(s: &Session, room: &str) -> Result<RoomFacts> {
    if !crate::profile::valid_room_name(room) {
        return Err(Error::Profile(format!("no room {room}")));
    }
    let key = format!("{}{room}", key_start(s.api.base(), s.shard.as_deref()));
    if let Some(f) = facts_cache().lock().unwrap().get(&key) {
        return Ok(f.clone());
    }
    let f = parse_facts(&s.room_objects(room).await?);
    facts_cache().lock().unwrap().insert(key, f.clone());
    Ok(f)
}

/// A player's place on the World and Power boards of this season (counted from 1), if ranked.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Ranks {
    pub season: String,
    pub world: Option<u64>,
    pub power: Option<u64>,
}

pub async fn ranks(s: &Session, username: &str) -> Result<Ranks> {
    use crate::leaderboard::standing;
    let season = chrono::Utc::now().format("%Y-%m").to_string();
    let world = standing(s, "world", &season, username, false).await?.map(|x| x.rank);
    let power = standing(s, "power", &season, username, false).await?.map(|x| x.rank);
    Ok(Ranks { season, world, power })
}

/// A shard name that may go into a path or URL.
pub fn valid_shard(s: &str) -> bool {
    !s.is_empty() && s.len() <= 20 && s.chars().all(|c| c.is_ascii_alphanumeric())
}

fn terrain_file(base: &str, shard: &str, room: &str) -> PathBuf {
    let dir = paths::data_dir().join("map");
    // The official pictures as before; another source (a season's map) in a folder of its own.
    let dir = if base == CDN { dir } else { dir.join(source_folder(base)) };
    dir.join(shard).join(format!("{room}.png"))
}

/// A folder name for a picture source: its address without the scheme, letters and digits only.
pub(crate) fn source_folder(base: &str) -> String {
    let rest = base.split_once("://").map(|(_, r)| r).unwrap_or(base);
    let clean: String = rest.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let clean = clean.trim_matches('_');
    clean[clean.len().saturating_sub(60)..].to_string()
}

/// Beside the map pictures, so a season's map has counts of its own and a reset forgets them too. None on servers
/// that can start a new world.
async fn sources_file(base: &str, shard: Option<&str>) -> Option<PathBuf> {
    let shard = shard.filter(|s| valid_shard(s) && official(base))?;
    Some(terrain_file(&map_source(base).await, shard, "x").with_file_name("sources.json"))
}

type Counts = std::collections::BTreeMap<String, u8>;

fn read_counts(file: &Path) -> Counts {
    std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Adds to the counts in a file; written beside it first, so a crash cannot leave half a file.
fn add_counts(file: &Path, found: &Counts) -> Result<()> {
    static WRITING: Mutex<()> = Mutex::new(());
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = read_counts(file);
    all.extend(found.iter().filter(|(room, n)| crate::profile::valid_room_name(room) && (1..=20).contains(*n)).map(|(r, n)| (r.clone(), *n)));
    let fail = |e: std::io::Error| Error::Api(format!("{}: {e}", file.display()));
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    let new = file.with_extension("json.new");
    std::fs::write(&new, serde_json::to_vec(&all).map_err(|e| Error::Api(e.to_string()))?).map_err(fail)?;
    std::fs::rename(&new, file).map_err(fail)
}

/// How many sources the rooms of a shard have, as far as kept (official servers; sources never change).
pub async fn sources(base: &str, shard: Option<&str>) -> Counts {
    sources_file(base, shard).await.map(|f| read_counts(&f)).unwrap_or_default()
}

/// Keeps how many sources these rooms have.
pub async fn keep_sources(base: &str, shard: Option<&str>, found: &Counts) -> Result<()> {
    match sources_file(base, shard).await {
        Some(f) => add_counts(&f, found),
        None => Ok(()),
    }
}

/// The address of a server's map pictures when it names one (`map-url-replace` in `/api/version`, as the seasonal
/// server does: each season has a map of its own), without the trailing `/`.
pub fn parse_map_url(version: &Value) -> Option<String> {
    version["serverData"]["features"]
        .as_array()?
        .iter()
        .find(|f| f["name"] == "map-url-replace")?["mapUrl"]
        .as_str()
        .filter(|u| u.starts_with("https://"))
        .map(|u| u.trim_end_matches('/').to_string())
}

/// Where the map pictures of an official server are: the address the server names, else the usual one. Asked once
/// per server and session, or again a minute after a failure. Every picture of the map calls this, hundreds at once
/// when it opens: the lock is held while asking, so they wait for the one answer instead of each asking the server.
pub async fn map_source(server: &str) -> String {
    type Known = HashMap<String, (String, Option<Instant>)>;
    static KNOWN: OnceLock<tokio::sync::Mutex<Known>> = OnceLock::new();
    let mut known = KNOWN.get_or_init(Default::default).lock().await;
    if let Some((base, failed)) = known.get(server) {
        if failed.is_none_or(|at| at.elapsed() < Duration::from_secs(60)) {
            return base.clone();
        }
    }
    let (base, failed) = match crate::api::Api::new(server).get_public("/api/version").await {
        Ok(v) => (parse_map_url(&v).unwrap_or_else(|| CDN.into()), None),
        Err(_) => (CDN.into(), Some(Instant::now())),
    };
    known.insert(server.to_string(), (base.clone(), failed));
    base
}

/// Pixels per terrain tile in the drawn pictures (150 × 150 like the official ones).
const TILE: usize = 3;

/// A room's terrain (`room-terrain` encoded: 2500 digits, 1 wall, 2 swamp) as a PNG in the map's colours.
pub fn draw_terrain(terrain: &str) -> Result<Vec<u8>> {
    let cells = terrain.as_bytes();
    if cells.len() != 2500 {
        return Err(Error::Api(format!("terrain of {} cells, not 2500", cells.len())));
    }
    let side = 50 * TILE;
    let mut raw = Vec::with_capacity(side * (side * 3 + 1));
    for y in 0..side {
        raw.push(0); // no filter
        for x in 0..side {
            let c = cells[(y / TILE) * 50 + x / TILE].wrapping_sub(b'0');
            raw.extend_from_slice(match c {
                c if c & 1 == 1 => &[0x11, 0x11, 0x11],
                2 => &[0x2a, 0x3b, 0x1d],
                _ => &[0x2b, 0x2b, 0x2b],
            });
        }
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut z, &raw).map_err(|e| Error::Api(e.to_string()))?;
    let data = z.finish().map_err(|e| Error::Api(e.to_string()))?;

    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8; 4], body: &[u8]| {
        png.extend_from_slice(&(body.len() as u32).to_be_bytes());
        let mut crc = flate2::Crc::new();
        crc.update(kind);
        crc.update(body);
        png.extend_from_slice(kind);
        png.extend_from_slice(body);
        png.extend_from_slice(&crc.sum().to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(side as u32).to_be_bytes());
    ihdr.extend_from_slice(&(side as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // 8 bit, RGB
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &data);
    chunk(b"IEND", &[]);
    Ok(png)
}

fn drawn() -> &'static Mutex<HashMap<String, Vec<u8>>> {
    static D: OnceLock<Mutex<HashMap<String, Vec<u8>>>> = OnceLock::new();
    D.get_or_init(Default::default)
}

/// A room's terrain picture on a server without official pictures (private, local), drawn from the server's
/// `room-terrain` and kept for the session.
pub async fn server_terrain_png(base_url: &str, room: &str) -> Result<Vec<u8>> {
    if !crate::profile::valid_room_name(room) {
        return Err(Error::Profile(format!("no room {room}")));
    }
    let key = format!("{}|{room}", base_url.trim_end_matches('/'));
    if let Some(png) = drawn().lock().unwrap().get(&key) {
        return Ok(png.clone());
    }
    let terrain = crate::api::Api::new(base_url).room_terrain(room, None).await?;
    let png = draw_terrain(&terrain)?;
    drawn().lock().unwrap().insert(key, png.clone());
    Ok(png)
}

/// A room's map picture (MMO) from a picture source (see [`map_source`]), from the disk cache or fetched once.
pub async fn terrain_png_from(base: &str, shard: &str, room: &str) -> Result<Vec<u8>> {
    if !valid_shard(shard) || !crate::profile::valid_room_name(room) {
        return Err(Error::Profile(format!("no map picture for {shard}/{room}")));
    }
    let file = terrain_file(base, shard, room);
    if let Ok(b) = std::fs::read(&file) {
        return Ok(b);
    }
    let url = format!("{base}/{shard}/{room}.png");
    let res = reqwest::Client::new().get(&url).timeout(Duration::from_secs(20)).send().await.map_err(|e| Error::Http { url: url.clone(), message: e.to_string() })?;
    if !res.status().is_success() {
        return Err(Error::Http { url, message: res.status().to_string() });
    }
    let bytes = res.bytes().await.map_err(|e| Error::Http { url: url.clone(), message: e.to_string() })?.to_vec();
    if !bytes.starts_with(b"\x89PNG") {
        return Err(Error::Http { url, message: "not a PNG".into() });
    }
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(&file, &bytes);
    }
    Ok(bytes)
}

#[cfg(test)]
mod drawing_tests {
    use super::*;

    #[test]
    fn map_sources() {
        let season = json!({"serverData": {"features": [{"name": "season12", "version": 1},
            {"name": "map-url-replace", "version": 1, "mapUrl": "https://s3.amazonaws.com/static.screeps.com/seasons/season12/map/"}]}});
        let url = parse_map_url(&season).unwrap();
        assert_eq!(url, "https://s3.amazonaws.com/static.screeps.com/seasons/season12/map");
        assert_eq!(parse_map_url(&json!({"serverData": {"features": []}})), None);
        assert_eq!(parse_map_url(&json!({"serverData": {"features": [{"name": "map-url-replace", "mapUrl": "file:///etc"}]}})), None);
        assert!(terrain_file(CDN, "shard3", "W1N1").ends_with("map/shard3/W1N1.png"));
        assert!(terrain_file(&url, "shardSeason", "W1N1").ends_with("map/s3_amazonaws_com_static_screeps_com_seasons_season12_map/shardSeason/W1N1.png"));
    }

    #[tokio::test]
    async fn many_pictures_ask_for_their_source_once() {
        use crate::api::tests::{limit_server, reply};
        for (status, what) in [("200 OK", "answered"), ("500 Internal Server Error", "failed")] {
            let (base, seen) = limit_server(if status == "200 OK" { |_| reply("200 OK", "") } else { |_| reply("500 Internal Server Error", "") });
            let all = futures_util::future::join_all((0..300).map(|_| map_source(&base))).await;
            assert!(all.iter().all(|b| b == CDN));
            assert_eq!(seen.lock().unwrap().len(), 1, "{what}: one request for 300 pictures");
        }
    }

    #[test]
    fn draws_a_png() {
        let mut t = "0".repeat(2500);
        t.replace_range(0..1, "1");
        t.replace_range(1..2, "2");
        let png = draw_terrain(&t).unwrap();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_eq!(&png[16..24], &[0, 0, 0, 150, 0, 0, 0, 150]);
        assert!(png.ends_with(&[0xae, 0x42, 0x60, 0x82]), "IEND crc");
        assert!(draw_terrain("012").is_err());
        // Every chunk's CRC holds, and the pixels decode: wall, swamp, then plain at the start of row 0.
        let (mut i, mut idat) = (8, Vec::new());
        while i < png.len() {
            let n = u32::from_be_bytes(png[i..i + 4].try_into().unwrap()) as usize;
            let mut crc = flate2::Crc::new();
            crc.update(&png[i + 4..i + 8 + n]);
            assert_eq!(crc.sum().to_be_bytes(), png[i + 8 + n..i + 12 + n]);
            if &png[i + 4..i + 8] == b"IDAT" {
                idat.extend_from_slice(&png[i + 8..i + 8 + n]);
            }
            i += 12 + n;
        }
        let mut raw = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::ZlibDecoder::new(&idat[..]), &mut raw).unwrap();
        assert_eq!(raw.len(), 150 * (150 * 3 + 1));
        assert_eq!(&raw[1..4], &[0x11, 0x11, 0x11]);
        assert_eq!(&raw[1 + 9..1 + 12], &[0x2a, 0x3b, 0x1d]);
        assert_eq!(&raw[1 + 18..1 + 21], &[0x2b, 0x2b, 0x2b]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks() {
        let p = rooms::parse("W1N1").unwrap();
        assert_eq!(block_of(p), (-1, -1));
        assert_eq!(block_of(rooms::parse("E0S0").unwrap()), (0, 0));
        assert_eq!(block_of(rooms::parse("E19S19").unwrap()), (0, 0));
        assert_eq!(block_of(rooms::parse("E20S0").unwrap()), (1, 0));
        let b = block_rooms(-1, -1);
        assert_eq!(b.len(), 400);
        assert_eq!(b.first().unwrap(), "W19N19");
        assert_eq!(b.last().unwrap(), "W0N0");
    }

    #[test]
    fn parses_map_stats() {
        let v = json!({"ok": 1,
            "stats": {
                "W1N1": {"status": "normal", "own": {"user": "u1", "level": 8}, "sign": {"user": "u2", "text": "hi", "time": 1}, "isPowerEnabled": true, "minerals0": {"type": "O", "density": 2}},
                "W2N1": {"status": "normal", "own": {"user": "u2", "level": 0}, "novice": 2_000, "respawnArea": 10},
                "W3N1": {"status": "out of borders"}
            },
            "users": {"u1": {"username": "Alpha"}, "u2": {"username": "Beta"}}});
        let names: Vec<String> = ["W1N1", "W2N1", "W3N1", "W4N1"].iter().map(|s| s.to_string()).collect();
        let r = parse(&v, &names, 1_000);
        assert_eq!(r[0].owner.as_deref(), Some("Alpha"));
        assert_eq!(r[0].level, Some(8));
        assert_eq!((r[0].sign.as_deref(), r[0].sign_by.as_deref()), (Some("hi"), Some("Beta")));
        assert!(r[0].power_enabled);
        assert_eq!(r[1].level, Some(0), "reserved");
        assert!(r[1].novice && !r[1].respawn, "the respawn zone ended at 10");
        assert_eq!(r[1].zone_until, Some(2_000));
        assert!(!r[2].exists, "out of borders");
        assert!(!r[3].exists, "missing from the answer");
        assert_eq!((r[0].mineral.as_deref(), r[0].density), (Some("O"), Some(2)));
        assert_eq!(r[1].mineral, None);
    }

    #[test]
    fn blocks_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a/b/0_0.json");
        assert_eq!(read_block(&file), None);
        let names = block_rooms(0, 0);
        let v = json!({"stats": {"E0S0": {"status": "normal", "novice": 5_000}, "E1S0": {"status": "normal", "respawnArea": 50_000}}, "users": {}});
        let b = MapBlock { at: 1_000, rooms: parse(&v, &names, 1_000), problem: None };
        write_block(&file, &b);
        assert_eq!(read_block(&file).as_ref(), Some(&b));
        assert_eq!(b.age(61_000), Duration::from_secs(60));
        assert_eq!(b.age(0), Duration::ZERO, "a clock set back");
        let later = b.without_ended_zones(10_000);
        assert!(!later.rooms[0].novice && later.rooms[0].zone_until.is_none(), "the zone ended meanwhile");
        assert!(later.rooms[1].respawn);
        std::fs::write(&file, b"{\"at\": 1, \"rooms\": []}").unwrap();
        assert_eq!(read_block(&file), None, "not a whole block");
        remove_dir(dir.path()).unwrap();
        remove_dir(dir.path()).expect("nothing there is fine");
    }

    #[test]
    fn source_counts_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("map/shard3/sources.json");
        assert!(read_counts(&file).is_empty());
        let of = |l: &[(&str, u8)]| l.iter().map(|(r, n)| (r.to_string(), *n)).collect::<Counts>();
        add_counts(&file, &of(&[("W1N1", 2), ("../x", 1), ("W2N1", 0), ("W3N1", 200)])).unwrap();
        add_counts(&file, &of(&[("W4N1", 1)])).unwrap();
        assert_eq!(read_counts(&file), of(&[("W1N1", 2), ("W4N1", 1)]));
        std::fs::write(&file, "{half").unwrap();
        assert!(read_counts(&file).is_empty(), "damaged: read again from the server");
    }

    #[tokio::test]
    async fn source_counts_only_of_official_worlds() {
        assert_eq!(sources_file("http://127.0.0.1:1", Some("shard0")).await, None);
        assert_eq!(sources_file("https://screeps.com", None).await, None);
        assert_eq!(sources_file("https://screeps.com", Some("../x")).await, None);
    }

    #[test]
    fn block_places() {
        let a = block_file("https://screeps.com", Some("shard3"), -1, 2);
        assert!(a.ends_with("map-blocks/screeps_com/shard3/-1_2.json"), "{a:?}");
        assert!(block_dir("https://screeps.com/season", Some("../x")).ends_with("map-blocks/screeps_com_season/_"));
        assert!(official("https://screeps.com/season") && !official("http://127.0.0.1:21025"));
        assert_eq!(key_start("http://a:1/", None), "http://a:1||");
    }

    #[test]
    fn room_facts_from_objects() {
        let v = json!({"objects": [{"type": "source"}, {"type": "source"}, {"type": "mineral"}, {"type": "controller"}, {"type": "creep"}]});
        assert_eq!(parse_facts(&v), RoomFacts { sources: 2, controller: true, keeper_lairs: 0, portals: 0 });
        let v = json!({"objects": [{"type": "source"}, {"type": "source"}, {"type": "source"}, {"type": "keeperLair"}, {"type": "keeperLair"}]});
        assert_eq!(parse_facts(&v).keeper_lairs, 2);
    }

    #[test]
    fn shard_names() {
        assert!(valid_shard("shard3") && !valid_shard("../x") && !valid_shard(""));
    }
}
