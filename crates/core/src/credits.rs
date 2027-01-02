//! The credit history kept on disk, one file per profile in `<data>/credits/`. The server sends 20 changes a page,
//! newest first, and the MMO allows 60 such requests an hour, so what was read once stays.
//!
//! When more than a page of changes came since the last look, some are missing between the new and the kept ones: a gap.
//! Pages have no fixed content (each new change moves the others down), so a page is placed by the changes it shares
//! with the kept ones. Pages after the first are never taken from the cache: an older answer could hide a gap.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{market, paths, ratelimit, session::Session, Error, Result};

/// Changes a page.
const PAGE: usize = 20;
/// Older changes go, but never the newest `KEEP_LEAST`: who trades seldom keeps a long history.
const KEEP_DAYS: i64 = 30;
const KEEP_LEAST: usize = 1000;
/// Pages read by themselves in one go, and how many requests of the hour's limit are left for clicks.
const AT_ONCE: usize = 5;
const RESERVE: u64 = 10;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Kept {
    /// Whose: the server and the player's id. Another login under the same profile starts anew.
    #[serde(default)]
    owner: String,
    /// Newest first, as the server sent them.
    #[serde(default)]
    list: Vec<Value>,
    /// Keys of changes after which (towards older ones) some are missing.
    #[serde(default)]
    gaps: Vec<String>,
    /// The server has changes older than the last one here.
    #[serde(default)]
    more: bool,
}

/// What the market tab shows.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename = "CreditHistory")]
pub struct History {
    pub list: Value,
    pub gaps: Vec<String>,
    pub more: bool,
    /// Reading by itself stopped because the server's limit is nearly used up; unix seconds when it starts afresh.
    pub wait: Option<i64>,
}

/// A change's id; a server without ids has the date and the balance. The UI builds the same key.
fn key(m: &Value) -> String {
    match m["_id"].as_str() {
        Some(id) => id.to_string(),
        None => format!("{}|{}", m["date"].as_str().unwrap_or_default(), m["balance"]),
    }
}

impl Kept {
    fn index(&self, k: &str) -> Option<usize> {
        self.list.iter().position(|m| key(m) == k)
    }

    /// Where the next page belongs: below the first gap, else below the last change.
    fn next_at(&self) -> usize {
        self.gaps.iter().filter_map(|g| self.index(g)).min().map(|i| i + 1).unwrap_or(self.list.len())
    }

    /// Puts a page in. `at`: where its first change goes when it is not known yet. False when the page ends above
    /// `at` or has nothing new, so the next one is needed.
    fn add(&mut self, page: &[Value], more: bool, at: usize) -> bool {
        let Some(last) = page.last().map(key) else {
            // Nothing there: nothing is missing below either.
            let above: Vec<String> = self.list[..at].iter().map(key).collect();
            self.gaps.retain(|g| !above.contains(g));
            self.more = self.more && at < self.list.len();
            return true;
        };
        let known = self.index(&last);
        // Ends within what stands above `at`: new changes moved the page up by more than its length.
        let too_high = at > 0 && known.is_some_and(|i| i < at);
        let gap_above = at.checked_sub(1).and_then(|i| self.list.get(i)).map(key);
        let mut cursor = at;
        for m in page {
            match self.index(&key(m)) {
                Some(i) => cursor = i + 1,
                None => {
                    self.list.insert(cursor, m.clone());
                    cursor += 1;
                }
            }
        }
        // Within a page nothing is missing.
        let inside: Vec<String> = page[..page.len() - 1].iter().map(key).collect();
        self.gaps.retain(|g| !inside.contains(g));
        if too_high {
            return false;
        }
        self.gaps.retain(|g| Some(g) != gap_above.as_ref() || *g == last && known.is_some());
        let end = self.index(&last).expect("just put in") + 1 == self.list.len();
        if end {
            self.more = more;
        } else if !more {
            // The server has nothing older; what stands below is what it has dropped since.
            self.gaps.retain(|g| *g != last);
        } else if known.is_none() {
            self.gaps.push(last);
        }
        true
    }

    /// The page begins with an unknown change that is newer than the one above `at`.
    fn has_newer(&self, page: &[Value], at: usize) -> bool {
        let date = |m: &Value| m["date"].as_str().and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok());
        let (Some(first), Some(above)) = (page.first(), at.checked_sub(1).and_then(|i| self.list.get(i))) else { return false };
        self.index(&key(first)).is_none() && date(first) > date(above)
    }

    fn trim(&mut self, now: chrono::DateTime<chrono::Utc>) {
        let cut = now - chrono::Duration::days(KEEP_DAYS);
        let old = |m: &Value| m["date"].as_str().and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok()).is_some_and(|d| d < cut);
        let before = self.list.len();
        while self.list.len() > KEEP_LEAST && self.list.last().is_some_and(old) {
            self.list.pop();
        }
        if self.list.len() < before {
            // Reading them again would only drop them again.
            self.more = false;
            let left: std::collections::HashSet<String> = self.list.iter().map(key).collect();
            let end = self.list.last().map(key);
            self.gaps.retain(|g| left.contains(g) && Some(g) != end.as_ref());
        }
    }

    /// Nothing is missing, and there is nothing older to read.
    fn complete(&self) -> bool {
        self.gaps.is_empty() && !self.more
    }

    fn view(&self, wait: Option<i64>) -> History {
        History { list: Value::Array(self.list.clone()), gaps: self.gaps.clone(), more: self.more, wait }
    }
}

fn file(profile: &str) -> std::path::PathBuf {
    let safe: String = profile.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    paths::data_dir().join("credits").join(format!("{safe}.json"))
}

/// One at a time: two looks would overwrite each other's file.
static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn load(profile: &str, owner: &str) -> Kept {
    let kept: Kept = crate::store::read_json(&file(profile));
    if kept.owner == owner {
        kept
    } else {
        Kept { owner: owner.to_string(), ..Default::default() }
    }
}

fn save(profile: &str, kept: &mut Kept) {
    kept.trim(chrono::Utc::now());
    if let Err(e) = crate::store::write_json(&file(profile), kept) {
        crate::diag::log("error", &format!("credit history not saved: {e}"));
    }
}

fn owner(s: &Session, id: &str) -> String {
    format!("{}|{id}", s.api.base())
}

/// The credits now and their history: the newest page, put to what is kept.
pub async fn look(s: &Session, profile: &str, fresh: bool) -> Result<(Option<f64>, History)> {
    let (credits, id) = market::credits(s, fresh).await?;
    let _one = LOCK.lock().await;
    let mut kept = load(profile, &owner(s, &id));
    match market::money_page(s, 0, fresh, true).await {
        Ok((page, more)) => {
            let before = kept.clone();
            kept.add(&page, more, 0);
            if kept != before {
                save(profile, &mut kept);
            }
        }
        // Without an answer the kept ones are still worth showing.
        Err(e) if kept.list.is_empty() => return Err(e),
        Err(_) => {}
    }
    Ok((credits, kept.view(None)))
}

/// Reads on: the changes missing in the first gap, or the ones older than the last. By hand that is one page; `auto`
/// reads a few, steps back for other requests, and leaves the last `RESERVE` the server allows (see `History::wait`).
pub async fn more(s: &Session, profile: &str, auto: bool) -> Result<History> {
    let (_, id) = market::credits(s, false).await?;
    let host = reqwest::Url::parse(s.api.base()).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default();
    // Before the lock: this may take a while, and a look must not wait for it.
    let _turn = if auto { Some(ratelimit::background(&host).await) } else { None };
    let _one = LOCK.lock().await;
    let mut kept = load(profile, &owner(s, &id));
    let wait = || if auto { ratelimit::left(&host, market::MONEY_HISTORY).filter(|l| l.0 <= RESERVE).map(|l| l.1) } else { None };
    let mut done = Ok(());
    for _ in 0..if auto { AT_ONCE } else { 1 } {
        if wait().is_some() || auto && kept.complete() {
            break;
        }
        done = read_on(&mut kept, |n| market::money_page(s, n, false, false)).await;
        if done.is_err() {
            break;
        }
    }
    save(profile, &mut kept);
    let wait = wait();
    match done {
        // Used up by somebody else in between: wait as well.
        Err(Error::Limit(_)) if wait.is_some() => {}
        other => other?,
    }
    Ok(kept.view(wait))
}

async fn read_on<F: std::future::Future<Output = Result<(Vec<Value>, bool)>>>(kept: &mut Kept, mut page: impl FnMut(u32) -> F) -> Result<()> {
    let mut at = kept.next_at();
    let mut n = at / PAGE;
    let mut looked = false;
    for _ in 0..4 {
        let (list, more) = page(n as u32).await?;
        // So many came since the last look that this page has some of them: they belong on top, so that comes first.
        if !looked && kept.has_newer(&list, at) {
            looked = true;
            let (top, more) = page(0).await?;
            kept.add(&top, more, 0);
            at = kept.next_at();
            n = at / PAGE;
            continue;
        }
        if kept.add(&list, more, at) {
            break;
        }
        // Ends above `at`: where its last change stands here and there tells how far everything has moved down.
        let here = list.last().and_then(|m| kept.index(&key(m))).unwrap_or(at);
        let moved = (n * PAGE + list.len() - 1).saturating_sub(here);
        n = ((at + moved) / PAGE).max(n + 1);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Changes `from` down to `to`: a higher number is newer.
    fn m(from: u32, to: u32) -> Vec<Value> {
        (to..=from).rev().map(|n| {
            // Three a tick.
            let date = chrono::DateTime::from_timestamp(1_798_880_000 + i64::from(n / 3) * 3, 0).unwrap().to_rfc3339();
            json!({"_id": n.to_string(), "date": date, "balance": n})
        }).collect()
    }
    fn ids(k: &Kept) -> Vec<u32> {
        k.list.iter().map(|m| key(m).parse().unwrap()).collect()
    }
    fn down(from: u32, to: u32) -> Vec<u32> {
        (to..=from).rev().collect()
    }

    #[test]
    fn pages_follow_each_other() {
        let mut k = Kept::default();
        assert!(k.add(&m(100, 81), true, 0));
        assert_eq!((k.next_at(), k.more, k.gaps.len()), (20, true, 0));
        // Three new changes moved the next page down by three.
        assert!(k.add(&m(83, 64), true, 20));
        assert_eq!(ids(&k), down(100, 64));
        assert!(k.add(&m(103, 84), true, 0));
        assert_eq!(ids(&k), down(103, 64));
        assert!(k.gaps.is_empty() && k.more);
        assert!(k.add(&m(63, 60), false, 40));
        assert_eq!(ids(&k), down(103, 60));
        assert!(!k.more);
    }

    #[test]
    fn a_gap_opens_and_closes() {
        let mut k = Kept::default();
        k.add(&m(100, 81), true, 0);
        k.add(&m(150, 131), true, 0);
        assert_eq!((k.gaps.clone(), k.next_at()), (vec!["131".to_string()], 20));
        assert!(k.add(&m(130, 111), true, 20));
        assert_eq!((k.gaps.clone(), k.next_at()), (vec!["111".to_string()], 40));
        // The same answer for the newest page changes nothing.
        let same = k.clone();
        k.add(&m(150, 131), true, 0);
        assert_eq!(k, same);
        assert!(k.add(&m(110, 91), true, 40));
        assert!(k.gaps.is_empty() && k.more);
        assert_eq!(ids(&k), down(150, 81));
    }

    #[test]
    fn two_gaps_from_the_top() {
        let mut k = Kept::default();
        k.add(&m(20, 1), false, 0);
        k.add(&m(60, 41), true, 0);
        k.add(&m(100, 81), true, 0);
        assert_eq!(k.gaps, ["41", "81"]);
        assert_eq!(k.next_at(), 20);
        k.add(&m(80, 61), true, 20);
        assert_eq!(k.next_at(), 40);
        k.add(&m(60, 41), true, 40);
        assert_eq!((k.gaps.clone(), k.next_at()), (vec!["41".to_string()], 60));
        k.add(&m(40, 21), true, 60);
        k.add(&m(20, 1), false, k.next_at());
        assert_eq!(ids(&k), down(100, 1));
        assert!(k.gaps.is_empty() && !k.more);
    }

    /// A server whose history grows between the requests, and a player who looks and reads on at any time.
    #[tokio::test]
    async fn whatever_comes_in_between() {
        let mut seed = 7u32;
        let mut rnd = move |n: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % n
        };
        for round in 0..300 {
            let mut newest = 1 + rnd(60);
            let mut k = Kept::default();
            for step in 0..25 {
                newest += if rnd(3) == 0 { rnd(90) } else { rnd(4) };
                let page = |n: u32| {
                    let from = newest.saturating_sub(n * 20);
                    let to = from.saturating_sub(19).max(1);
                    (if from == 0 { vec![] } else { m(from, to) }, to > 1 && from > 0)
                };
                if step == 0 || rnd(3) == 0 {
                    let (p, more) = page(0);
                    k.add(&p, more, 0);
                } else {
                    read_on(&mut k, |n| std::future::ready(Ok(page(n)))).await.unwrap();
                }
                let have = ids(&k);
                let holes: Vec<u32> = have.windows(2).filter(|w| w[0] != w[1] + 1).map(|w| w[0]).collect();
                assert!(have.windows(2).all(|w| w[0] > w[1]), "round {round} step {step}: order {have:?}");
                // A page that ends right above a known change leaves a gap too: only the next one shows nothing is missing.
                let gaps: Vec<u32> = k.gaps.iter().map(|g| g.parse().unwrap()).collect();
                assert!(holes.iter().all(|h| gaps.contains(h)), "round {round} step {step}: {holes:?} in {gaps:?}");
                assert_eq!(k.more, *have.last().unwrap() > 1, "round {round} step {step}");
            }
            // Nothing new any more: reading on ends with everything.
            for _ in 0..200 {
                if k.gaps.is_empty() && !k.more {
                    break;
                }
                let page = |n: u32| {
                    let from = newest.saturating_sub(n * 20);
                    let to = from.saturating_sub(19).max(1);
                    (if from == 0 { vec![] } else { m(from, to) }, to > 1 && from > 0)
                };
                read_on(&mut k, |n| std::future::ready(Ok(page(n)))).await.unwrap();
            }
            assert!(k.gaps.is_empty() && !k.more, "round {round} never ends: newest {newest}, gaps {:?}, next {}, more {}, {:?}", k.gaps, k.next_at(), k.more, ids(&k));
            let have = ids(&k);
            assert_eq!(have, down(have[0], 1), "round {round}: complete");
        }
    }

    #[test]
    fn the_server_has_dropped_the_old_ones() {
        let mut k = Kept::default();
        k.add(&m(20, 1), true, 0);
        k.add(&m(100, 81), true, 0);
        k.add(&m(80, 75), false, 20);
        assert!(k.gaps.is_empty());
        k.add(&m(200, 181), true, 0);
        k.add(&[], false, 20);
        assert!(k.gaps.is_empty());
    }

    #[test]
    fn old_ones_go_but_not_all() {
        let mut k = Kept { list: m(1200, 1), more: true, gaps: vec!["500".into(), "150".into()], ..Default::default() };
        k.trim("2027-01-20T00:00:00Z".parse().unwrap());
        assert_eq!(k.list.len(), 1200, "not a month old");
        k.trim("2027-03-01T00:00:00Z".parse().unwrap());
        assert_eq!((k.list.len(), k.more, k.gaps.clone()), (KEEP_LEAST, false, vec!["500".to_string()]));
    }
}
