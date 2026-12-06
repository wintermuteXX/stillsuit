//! The market, to look at (trading stays with the bot's code): which resources are traded, the orders of one, the
//! player's own orders, a resource's daily statistics, credits and their history. The MMO allows each market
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

use serde::Serialize;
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

/// GET through the cache; `fresh` asks again unless the last answer is under a minute old.
async fn get(s: &Session, path: &str, fresh: bool) -> Result<Value> {
    let path = match &s.shard {
        Some(sh) => format!("{path}{}shard={sh}", if path.contains('?') { '&' } else { '?' }),
        None => path.to_string(),
    };
    let key = format!("{}{path}", s.api.base());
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
