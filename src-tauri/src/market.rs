//! Market, credits and the MMO leaderboards.

use serde::Serialize;
use tauri::{State};
use crate::{err, CmdResult, profile, AppState, session_on, session};

// ---- market ----

#[derive(Serialize, specta::Type)]
pub struct MarketView {
    index: Vec<stillsuit_core::market::IndexEntry>,
    my_orders: serde_json::Value,
    credits: Option<f64>,
    /// Kept on disk, with the newest page put to it (see `market_money` for more).
    money: Option<stillsuit_core::credits::History>,
    /// Own rooms on this shard: the terminals a trade can use.
    rooms: Vec<String>,
}

/// The market overview: traded resources, own orders, credits and their history. Answers are reused for a few
/// minutes (the MMO allows 60 market requests an hour each); `fresh` asks again.
#[tauri::command]
#[specta::specta]
pub async fn market_overview(state: State<'_, AppState>, name: String, fresh: bool, shard: Option<String>) -> CmdResult<MarketView> {
    use stillsuit_core::market;
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    let index = market::index(&s, fresh).await.map_err(err)?;
    let my_orders = market::my_orders(&s, fresh).await.unwrap_or(serde_json::Value::Null);
    let (credits, money) = match stillsuit_core::credits::look(&s, &name, fresh).await {
        Ok((credits, money)) => (credits, Some(money)),
        Err(_) => (None, None),
    };
    let rooms = match s.me().await {
        Ok(me) => s.get(&format!("/api/user/rooms?id={}", me.id)).await.map(|r| stillsuit_core::empire::own_rooms(&r, s.shard.as_deref())).unwrap_or_default(),
        Err(_) => Vec::new(),
    };
    Ok(MarketView { index, my_orders, credits, money, rooms })
}

/// A trade by hand (deal, new order, cancel, new price, more amount), run in the console of `shard`; the game's
/// answer comes as a console line. Forgets the kept market answers.
#[tauri::command]
#[specta::specta]
pub async fn market_trade(state: State<'_, AppState>, name: String, shard: Option<String>, trade: stillsuit_core::market::Trade) -> CmdResult<()> {
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    stillsuit_core::market::trade(&s, &trade).await.map_err(err)
}

/// What the player's terminal in a room holds (for the trade panel's amounts); null without a terminal.
#[tauri::command]
#[specta::specta]
pub async fn market_terminal(state: State<'_, AppState>, name: String, shard: Option<String>, room: String) -> CmdResult<Option<stillsuit_core::market::Terminal>> {
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    stillsuit_core::market::terminal(&s, &room).await.map_err(err)
}

/// Reads on in the credit history: what is missing in a gap first, else older changes. One page; `auto`: a few, as
/// far as the server's limit leaves some for clicks.
#[tauri::command]
#[specta::specta]
pub async fn market_money(state: State<'_, AppState>, name: String, auto: bool) -> CmdResult<stillsuit_core::credits::History> {
    let (name, p) = profile(Some(&name))?;
    let s = session(&state, &name, &p, false).await?;
    stillsuit_core::credits::more(&s, &name, auto).await.map_err(err)
}

#[derive(Serialize, specta::Type)]
pub struct MarketResource {
    orders: serde_json::Value,
    stats: serde_json::Value,
}

/// One resource: its open orders and daily statistics.
#[tauri::command]
#[specta::specta]
pub async fn market_resource(state: State<'_, AppState>, name: String, resource: String, fresh: bool, shard: Option<String>) -> CmdResult<MarketResource> {
    use stillsuit_core::market;
    let (name, p) = profile(Some(&name))?;
    let s = session_on(&state, &name, &p, shard).await?;
    let orders = market::orders(&s, &resource, fresh).await.map_err(err)?;
    let stats = market::stats(&s, &resource, fresh).await.unwrap_or(serde_json::Value::Null);
    Ok(MarketResource { orders, stats })
}

// ---- rankings (MMO leaderboards) ----

#[derive(Serialize, specta::Type)]
pub struct RankingsView {
    seasons: Vec<stillsuit_core::leaderboard::Season>,
    season: String,
    username: String,
    /// The player's result this season; `None` when not ranked.
    me: Option<stillsuit_core::leaderboard::Standing>,
    /// The player's results in every season, oldest first.
    history: Vec<stillsuit_core::leaderboard::Standing>,
    /// Where `page` starts (counted from 0): around the player, else at the top.
    offset: u64,
    page: stillsuit_core::leaderboard::Page,
    /// The first ten of the board (the bars are measured against the first).
    top: Vec<stillsuit_core::leaderboard::Entry>,
}

/// A board as it first opens: the seasons, the player's place and history, and the page around that place.
/// `season` `None`: the newest. Answers are reused for 5 minutes; `fresh` asks again.
#[tauri::command]
#[specta::specta]
pub async fn rankings_get(state: State<'_, AppState>, name: String, mode: String, season: Option<String>, fresh: bool) -> CmdResult<RankingsView> {
    use stillsuit_core::leaderboard as lb;
    let (name, p) = profile(Some(&name))?;
    if p.kind != stillsuit_core::profile::Kind::Mmo {
        return Err("rankings exist on the official MMO only".into());
    }
    let s = session(&state, &name, &p, false).await?;
    let seasons = lb::seasons(&s).await.map_err(err)?;
    let season = match season {
        Some(x) => x,
        None => seasons.first().map(|x| x.id.clone()).ok_or("the server lists no seasons")?,
    };
    let username = s.me().await.map_err(err)?.username;
    let me = lb::standing(&s, &mode, &season, &username, fresh).await.map_err(err)?;
    let history = lb::history(&s, &mode, &username).await.unwrap_or_default();
    // The count comes with a page: read the top first when the place is unknown or near it.
    let mut offset = 0;
    let mut page = lb::page(&s, &mode, &season, 0, fresh).await.map_err(err)?;
    let top = page.entries.iter().take(10).cloned().collect();
    if let Some(m) = &me {
        let o = lb::centred_offset(m.rank, page.count);
        if o > 0 {
            page = lb::page(&s, &mode, &season, o, fresh).await.map_err(err)?;
            offset = o;
        }
    }
    Ok(RankingsView { seasons, season, username, me, history, offset, page, top })
}

/// Another page of a board while scrolling.
#[tauri::command]
#[specta::specta]
pub async fn rankings_page(state: State<'_, AppState>, name: String, mode: String, season: String, offset: u64) -> CmdResult<stillsuit_core::leaderboard::Page> {
    let (name, p) = profile(Some(&name))?;
    let s = session(&state, &name, &p, false).await?;
    stillsuit_core::leaderboard::page(&s, &mode, &season, offset, false).await.map_err(err)
}
