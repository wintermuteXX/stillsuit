//! The market: which resources are traded, the orders of one, the player's own orders, a resource's daily
//! statistics, credits and their history; and trading by hand (see `Trade`). The MMO allows each market
//! request 60 times an hour, so answers are kept for a few minutes and only asked for when the tab needs them.
//!
//! Answers as the server code sends them (`backend/lib/game/api/market.js`, `user.js`): prices in credits;
//! `orders-index` → `{list: [{_id: resource, count, buying, selling}]}`, `orders`/`my-orders` → `{list: [order]}`,
//! `stats` → `{stats: [{date, transactions, volume, avgPrice, stddevPrice}]}` (newest first),
//! `money-history` → `{list, hasMore}` (20 per page), credits in `auth/me` as `money`.

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{session::Session, Error, Result};

/// How long an answer is reused.
pub const KEEP: Duration = Duration::from_secs(300);

fn cache() -> &'static Mutex<HashMap<String, (Instant, Value)>> {
    static C: OnceLock<Mutex<HashMap<String, (Instant, Value)>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// A resource name as the API takes it (letters, digits, `_`).
pub fn valid_resource(r: &str) -> bool {
    !r.is_empty() && r.len() <= 40 && r.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn kept_key(base: &str, login: &str, path: &str) -> String {
    format!("{base}|{login}|{path}")
}

/// GET through the cache; `fresh` asks again unless the last answer is under a minute old.
async fn get(s: &Session, path: &str, fresh: bool) -> Result<Value> {
    let path = crate::api::with_shard(path, s.shard.as_deref());
    // Orders and credits are the player's own: two logins on one server keep theirs apart.
    let key = kept_key(s.api.base(), s.id(), &path);
    if let Some((at, v)) = cache().lock().unwrap().get(&key) {
        let age = at.elapsed();
        if age < KEEP && (!fresh || age < Duration::from_secs(60)) {
            return Ok(v.clone());
        }
    }
    let v = s.get(&path).await?;
    cache().lock().unwrap().insert(key, (Instant::now(), v.clone()));
    Ok(v)
}

/// One traded resource. Private servers send the number of orders (and how many buy or sell); the MMO sends the
/// amount on offer and the average price instead, sometimes twice for one resource (merged here).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct IndexEntry {
    pub resource: String,
    pub count: f64,
    pub buying: Option<u64>,
    pub selling: Option<u64>,
    pub avg_price: Option<f64>,
}

pub fn parse_index(list: &Value) -> Vec<IndexEntry> {
    let mut out: Vec<IndexEntry> = Vec::new();
    for e in list.as_array().into_iter().flatten() {
        let Some(resource) = e["_id"].as_str() else { continue };
        let count = e["count"].as_f64().unwrap_or(0.0);
        let (buying, selling, avg) = (e["buying"].as_u64(), e["selling"].as_u64(), e["avgPrice"].as_f64());
        match out.iter_mut().find(|x| x.resource == resource) {
            Some(x) => {
                // Weighted by count, so the merged average stays an average.
                x.avg_price = match (x.avg_price, avg) {
                    (Some(a), Some(b)) if x.count + count > 0.0 => Some((a * x.count + b * count) / (x.count + count)),
                    (a, b) => a.or(b),
                };
                x.count += count;
                x.buying = x.buying.zip(buying).map(|(a, b)| a + b).or(x.buying).or(buying);
                x.selling = x.selling.zip(selling).map(|(a, b)| a + b).or(x.selling).or(selling);
            }
            None => out.push(IndexEntry { resource: resource.to_string(), count, buying, selling, avg_price: avg }),
        }
    }
    out
}

/// Own orders: a list on private servers, `{shards: {shard3: [...]}}` on the MMO. On the MMO the orders of all
/// shards, each with its shard as `shard`.
pub fn parse_my_orders(v: &Value) -> Value {
    if v["list"].is_array() {
        return v["list"].clone();
    }
    match v["shards"].as_object() {
        Some(shards) => Value::Array(
            shards
                .iter()
                .flat_map(|(name, list)| {
                    list.as_array().cloned().unwrap_or_default().into_iter().map(move |mut o| {
                        o["shard"] = Value::String(name.clone());
                        o
                    })
                })
                .collect(),
        ),
        None => Value::Null,
    }
}

pub async fn index(s: &Session, fresh: bool) -> Result<Vec<IndexEntry>> {
    Ok(parse_index(&get(s, "/api/game/market/orders-index", fresh).await?["list"]))
}

pub async fn orders(s: &Session, resource: &str, fresh: bool) -> Result<Value> {
    if !valid_resource(resource) {
        return Err(Error::Profile(format!("not a resource: {resource:?}")));
    }
    Ok(get(s, &format!("/api/game/market/orders?resourceType={resource}"), fresh).await?["list"].take())
}

pub async fn my_orders(s: &Session, fresh: bool) -> Result<Value> {
    Ok(parse_my_orders(&get(s, "/api/game/market/my-orders", fresh).await?))
}

pub async fn stats(s: &Session, resource: &str, fresh: bool) -> Result<Value> {
    if !valid_resource(resource) {
        return Err(Error::Profile(format!("not a resource: {resource:?}")));
    }
    Ok(get(s, &format!("/api/game/market/stats?resourceType={resource}"), fresh).await?["stats"].take())
}

/// Credits and the newest page of their history.
pub async fn money(s: &Session, fresh: bool) -> Result<(Option<f64>, Value, bool)> {
    let me = get(s, "/api/auth/me", fresh).await?;
    let (list, more) = money_page(s, 0, fresh).await?;
    Ok((me["money"].as_f64(), list, more))
}

/// One page (20 changes, newest first) of the credit history, and whether there are older ones.
pub async fn money_page(s: &Session, page: u32, fresh: bool) -> Result<(Value, bool)> {
    let v = get(s, &format!("/api/user/money-history?page={page}"), fresh).await?;
    Ok((v["list"].clone(), v["hasMore"].as_bool().unwrap_or(false)))
}

/// A trade by hand. The server has no HTTP call for these: the official client runs `Game.market.*` in the console,
/// and so does STILLSUIT. The answer comes back as a console line starting with `[STILLSUIT market]`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Trade {
    /// Buy from a sell order or sell to a buy order; `room` is the terminal that sends or receives.
    Deal { order: String, amount: u64, room: Option<String> },
    /// A new order; the server takes 5 % of price × amount as a fee.
    Create { buy: bool, resource: String, price: f64, amount: u64, room: Option<String> },
    Cancel { order: String },
    ChangePrice { order: String, price: f64 },
    Extend { order: String, add: u64 },
}

fn valid_order_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.chars().all(|c| c.is_ascii_hexdigit())
}

const MAX_AMOUNT: u64 = 1_000_000_000;

/// The console expression for a trade, from checked values only (nothing is pasted in unchecked).
pub fn expression(t: &Trade) -> Result<String> {
    let bad = |what: &str| Err(Error::Profile(format!("market: {what}")));
    let order = |id: &str| if valid_order_id(id) { Ok(format!("{id:?}")) } else { Err(Error::Profile(format!("market: not an order id: {id:?}"))) };
    let amount = |a: u64| if (1..=MAX_AMOUNT).contains(&a) { Ok(a.to_string()) } else { Err(Error::Profile(format!("market: amount {a} out of range"))) };
    let price = |p: f64| if p.is_finite() && p > 0.0 && p <= 1e9 { Ok(format!("{}", (p * 1000.0).round() / 1000.0)) } else { Err(Error::Profile(format!("market: price {p} out of range"))) };
    let room = |r: &Option<String>| match r {
        None => Ok("undefined".to_string()),
        Some(r) if crate::profile::valid_room_name(r) => Ok(format!("{r:?}")),
        Some(r) => Err(Error::Profile(format!("market: not a room: {r:?}"))),
    };
    let (what, call) = match t {
        Trade::Deal { order: o, amount: a, room: r } => (format!("deal {a} of order {o}"), format!("Game.market.deal({}, {}, {})", order(o)?, amount(*a)?, room(r)?)),
        Trade::Create { buy, resource, price: p, amount: a, room: r } => {
            if !valid_resource(resource) {
                return bad("not a resource");
            }
            let kind = if *buy { "ORDER_BUY" } else { "ORDER_SELL" };
            (
                format!("{} order {a} {resource} at {}", if *buy { "buy" } else { "sell" }, price(*p)?),
                format!("Game.market.createOrder({{type: {kind}, resourceType: {resource:?}, price: {}, totalAmount: {}, roomName: {}}})", price(*p)?, amount(*a)?, room(r)?),
            )
        }
        Trade::Cancel { order: o } => (format!("cancel order {o}"), format!("Game.market.cancelOrder({})", order(o)?)),
        Trade::ChangePrice { order: o, price: p } => (format!("price of order {o} to {}", price(*p)?), format!("Game.market.changeOrderPrice({}, {})", order(o)?, price(*p)?)),
        Trade::Extend { order: o, add } => (format!("add {add} to order {o}"), format!("Game.market.extendOrder({}, {})", order(o)?, amount(*add)?)),
    };
    // The game's answer as a word: OK or the error's name.
    Ok(format!(
        "(() => {{ const r = {call}; const n = {{0: 'OK', '-1': 'ERR_NOT_OWNER', '-6': 'ERR_NOT_ENOUGH_RESOURCES', '-8': 'ERR_FULL', '-10': 'ERR_INVALID_ARGS', '-11': 'ERR_TIRED', '-12': 'ERR_NOT_IN_RANGE'}}[r] || r; return '[STILLSUIT market] {what}: ' + n; }})()"
    ))
}

/// Runs a trade in the console and forgets the kept market answers, so the next look reads them again.
pub async fn trade(s: &Session, t: &Trade) -> Result<()> {
    let expr = expression(t)?;
    s.console(&expr).await?;
    let server = format!("{}|", s.api.base());
    cache().lock().unwrap().retain(|k, _| !k.starts_with(&server));
    Ok(())
}

/// The player's terminal in a room: what it holds and how many ticks until it can send again.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Terminal {
    pub store: std::collections::BTreeMap<String, u64>,
    pub cooldown: u64,
}

/// The player's terminal among a room's objects (`room-objects` answer), if there is one. `cooldownTime` is the game
/// time it can send again.
pub fn parse_terminal(objects: &Value, me: &str) -> Option<Terminal> {
    let time = objects["gameTime"].as_u64();
    let list = objects["objects"].as_array()?;
    let t = list.iter().find(|o| o["type"] == "terminal" && o["user"] == me)?;
    let store = t["store"]
        .as_object()
        .map(|m| m.iter().filter_map(|(k, v)| v.as_u64().filter(|n| *n > 0).map(|n| (k.clone(), n))).collect())
        .unwrap_or_default();
    let cooldown = match (t["cooldownTime"].as_u64(), time) {
        (Some(c), Some(now)) => c.saturating_sub(now),
        _ => 0,
    };
    Some(Terminal { store, cooldown })
}

/// What the player's terminal in `room` holds now (one room-objects request, not a market one; not kept).
pub async fn terminal(s: &Session, room: &str) -> Result<Option<Terminal>> {
    if !crate::profile::valid_room_name(room) {
        return Err(Error::Profile(format!("no room {room}")));
    }
    let me = s.me().await?;
    Ok(parse_terminal(&s.room_objects(room).await?, &me.id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trade_expressions() {
        let e = expression(&Trade::Deal { order: "5f3a9c".into(), amount: 1000, room: Some("W1N4".into()) }).unwrap();
        assert!(e.contains(r#"Game.market.deal("5f3a9c", 1000, "W1N4")"#), "{e}");
        assert!(e.contains("[STILLSUIT market] deal 1000 of order 5f3a9c: "));
        let e = expression(&Trade::Create { buy: false, resource: "XGHO2".into(), price: 1.23456, amount: 500, room: Some("W7N7".into()) }).unwrap();
        assert!(e.contains(r#"Game.market.createOrder({type: ORDER_SELL, resourceType: "XGHO2", price: 1.235, totalAmount: 500, roomName: "W7N7"})"#), "{e}");
        let e = expression(&Trade::Deal { order: "ab".into(), amount: 1, room: None }).unwrap();
        assert!(e.contains(r#"deal("ab", 1, undefined)"#));
        assert!(expression(&Trade::Cancel { order: "ab\"); Game.x(\"".into() }).is_err(), "only hex ids");
        assert!(expression(&Trade::Deal { order: "ab".into(), amount: 0, room: None }).is_err());
        assert!(expression(&Trade::ChangePrice { order: "ab".into(), price: f64::NAN }).is_err());
        assert!(expression(&Trade::Create { buy: true, resource: "x\"".into(), price: 1.0, amount: 1, room: None }).is_err());
        assert!(expression(&Trade::Deal { order: "ab".into(), amount: 1, room: Some("W1N1\"".into()) }).is_err());
        // Commands arrive as JSON from the UI.
        let t: Trade = serde_json::from_value(serde_json::json!({"kind": "extend", "order": "ab", "add": 10})).unwrap();
        assert_eq!(t, Trade::Extend { order: "ab".into(), add: 10 });
    }

    #[test]
    fn resources() {
        assert!(valid_resource("energy"));
        assert!(valid_resource("XGHO2"));
        assert!(valid_resource("utrium_bar"));
        assert!(!valid_resource("energy&shard=x"));
        assert!(!valid_resource(""));
    }

    #[test]
    fn both_index_shapes() {
        use serde_json::json;
        // Private server: numbers of orders.
        let private = parse_index(&json!([{"_id":"energy","count":3,"buying":1,"selling":2}]));
        assert_eq!(private, vec![IndexEntry { resource: "energy".into(), count: 3.0, buying: Some(1), selling: Some(2), avg_price: None }]);
        // MMO (as answered on 2026-12-02): amounts and average prices, pixel twice.
        let mmo = parse_index(&json!([
            {"_id":"energy","avgPrice":36.813,"count":1065131723,"stddevPrice":182.267},
            {"_id":"pixel","avgPrice":10000.0,"count":100,"stddevPrice":1.0},
            {"_id":"pixel","avgPrice":20000.0,"count":300,"stddevPrice":1.0}
        ]));
        assert_eq!(mmo.len(), 2, "one entry per resource");
        let pixel = mmo.iter().find(|e| e.resource == "pixel").unwrap();
        assert_eq!((pixel.count, pixel.avg_price), (400.0, Some(17500.0)));
        assert_eq!(pixel.buying, None);
    }

    #[test]
    fn both_my_orders_shapes() {
        use serde_json::json;
        assert_eq!(parse_my_orders(&json!({"list":[{"_id":"a"}]})), json!([{"_id":"a"}]));
        let mmo = json!({"ok":1,"shards":{"shard0":[],"shard1":[{"_id":"c"}],"shard3":[{"_id":"b"}]}});
        assert_eq!(parse_my_orders(&mmo), json!([{"_id":"c","shard":"shard1"},{"_id":"b","shard":"shard3"}]));
        assert_eq!(parse_my_orders(&json!({"ok":1})), serde_json::Value::Null);
    }

    #[test]
    fn terminal_stock() {
        let objs = serde_json::json!({"gameTime": 1000, "objects": [
            {"type": "terminal", "user": "other", "store": {"energy": 5}},
            {"type": "terminal", "user": "me", "store": {"energy": 3000, "O": 1200, "H": 0}, "cooldownTime": 1004},
        ]});
        let t = parse_terminal(&objs, "me").unwrap();
        assert_eq!(t.store.get("O"), Some(&1200));
        assert!(!t.store.contains_key("H"));
        assert_eq!(t.cooldown, 4);
        assert!(parse_terminal(&serde_json::json!({"objects": []}), "me").is_none());
    }

    #[test]
    fn two_players_on_one_server_keep_their_answers_apart() {
        let (a, b) = (kept_key("https://x", "a", "/my-orders"), kept_key("https://x", "b", "/my-orders"));
        assert_ne!(a, b);
        assert!(a.starts_with("https://x|") && b.starts_with("https://x|"), "a trade forgets both");
    }
}
