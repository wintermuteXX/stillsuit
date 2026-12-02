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

pub async fn index(s: &Session, fresh: bool) -> Result<Value> {
    Ok(get(s, "/api/game/market/orders-index", fresh).await?["list"].take())
}

pub async fn orders(s: &Session, resource: &str, fresh: bool) -> Result<Value> {
    if !valid_resource(resource) {
        return Err(Error::Profile(format!("not a resource: {resource:?}")));
    }
    Ok(get(s, &format!("/api/game/market/orders?resourceType={resource}"), fresh).await?["list"].take())
}

pub async fn my_orders(s: &Session, fresh: bool) -> Result<Value> {
    Ok(get(s, "/api/game/market/my-orders", fresh).await?["list"].take())
}

pub async fn stats(s: &Session, resource: &str, fresh: bool) -> Result<Value> {
    if !valid_resource(resource) {
        return Err(Error::Profile(format!("not a resource: {resource:?}")));
    }
    Ok(get(s, &format!("/api/game/market/stats?resourceType={resource}"), fresh).await?["stats"].take())
}

/// Credits and the newest page of their history.
pub async fn money(s: &Session, fresh: bool) -> Result<(Option<f64>, Value)> {
    let me = get(s, "/api/auth/me", fresh).await?;
    let history = get(s, "/api/user/money-history?page=0", fresh).await?;
    Ok((me["money"].as_f64(), history["list"].clone()))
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
}
