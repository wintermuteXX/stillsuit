//! Examples from the official API documentation, loaded at runtime from docs.screeps.com (the documentation has no
//! licence, so nothing of it is shipped). The page is read like a browser would, its JavaScript examples are taken
//! per anchor (`Creep.moveTo`, `Source`, …) as plain text, and kept in a cache that is refreshed weekly.

use std::{
    collections::BTreeMap,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::{paths, Error, Result};

pub const DOCS_URL: &str = "https://docs.screeps.com/api/";
const MAX_AGE: u64 = 7 * 24 * 3600;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Examples {
    /// Anchor -> examples (plain JavaScript text).
    pub examples: BTreeMap<String, Vec<String>>,
    /// When the page was read (unix seconds).
    pub fetched: u64,
    /// Set when the page could not be read and an older copy (or nothing) is shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn cache_path() -> std::path::PathBuf {
    paths::data_dir().join("cache").join("docs-examples.json")
}

/// HTML of a code block to its text: tags removed, entities decoded.
fn text_of(html: &str) -> String {
    let tags = Regex::new(r"<[^>]*>").expect("regex");
    let plain = tags.replace_all(html, "");
    let num = Regex::new(r"&#(x[0-9a-fA-F]+|[0-9]+);").expect("regex");
    let plain = num.replace_all(&plain, |c: &regex::Captures| {
        let v = &c[1];
        let n = match v.strip_prefix('x') {
            Some(h) => u32::from_str_radix(h, 16).ok(),
            None => v.parse().ok(),
        };
        n.and_then(char::from_u32).map(String::from).unwrap_or_default()
    });
    plain.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&nbsp;", " ").replace("&amp;", "&").trim_end().to_string()
}

/// The JavaScript examples of the API page, grouped by the `h1`/`h2` anchor they follow.
pub fn parse(html: &str) -> BTreeMap<String, Vec<String>> {
    let heads = Regex::new(r#"<h[12] id="([^"]+)""#).expect("regex");
    let code = Regex::new(r#"(?s)<pre class="highlight javascript[^"]*"><code>(.*?)</code></pre>"#).expect("regex");
    let anchors: Vec<(usize, &str)> = heads.captures_iter(html).map(|c| (c.get(0).unwrap().start(), c.get(1).unwrap().as_str())).collect();
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for c in code.captures_iter(html) {
        let at = c.get(0).unwrap().start();
        let Some((_, anchor)) = anchors.iter().rev().find(|(p, _)| *p < at) else { continue };
        let text = text_of(&c[1]);
        if !text.trim().is_empty() {
            out.entry(anchor.to_string()).or_default().push(text);
        }
    }
    out
}

fn read_cache() -> Option<Examples> {
    serde_json::from_str(&std::fs::read_to_string(cache_path()).ok()?).ok()
}

async fn download() -> Result<String> {
    let http = reqwest::Client::builder()
        .user_agent(concat!("stillsuit/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(30))
        .build()
        .expect("http client");
    let err = |e: reqwest::Error| Error::Http { url: DOCS_URL.into(), message: e.to_string() };
    let r = http.get(DOCS_URL).send().await.map_err(err)?;
    if !r.status().is_success() {
        return Err(Error::Http { url: DOCS_URL.into(), message: r.status().to_string() });
    }
    r.text().await.map_err(err)
}

/// The examples: from the cache while it is younger than a week (unless `refresh`), else from the site. If the site
/// cannot be read, an older copy is returned with the problem noted.
pub async fn examples(refresh: bool) -> Examples {
    let cached = read_cache();
    if let Some(c) = &cached {
        if !refresh && now().saturating_sub(c.fetched) < MAX_AGE {
            return c.clone();
        }
    }
    let fresh = match download().await {
        Ok(html) => {
            let examples = parse(&html);
            if examples.is_empty() {
                Err("the page has no examples any more (its layout may have changed)".to_string())
            } else {
                Ok(Examples { examples, fetched: now(), problem: None })
            }
        }
        Err(e) => Err(e.to_string()),
    };
    match fresh {
        Ok(e) => {
            let p = cache_path();
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&p, serde_json::to_string(&e).expect("json"));
            e
        }
        Err(problem) => Examples { problem: Some(problem), ..cached.unwrap_or_default() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn examples_follow_their_anchor() {
        let html = r#"<h1 id="Thing"><a>Thing</a></h1>
<pre class="highlight javascript tab-javascript nosidebar"><code><span class="token keyword">const</span> a <span class="token operator">=</span> &#123; b: <span class="token string">'&lt;x&gt; &amp; y'</span> &#125;;</code></pre>
<h2 id="Thing.go" class="api-property">go</h2>
<pre class="highlight javascript tab-javascript "><code>thing.go();
</code></pre>
<h3 id="Return-value-1">Return value</h3>
<pre class="highlight javascript tab-javascript "><code>thing.go(1);</code></pre>
<pre class="highlight json tab-json"><code>{}</code></pre>
<pre class="language-javascript"><code>opts</code></pre>"#;
        let m = parse(html);
        assert_eq!(m["Thing"], vec!["const a = { b: '<x> & y' };"]);
        assert_eq!(m["Thing.go"], vec!["thing.go();", "thing.go(1);"], "h3 sections belong to their h2; json and option blocks are skipped");
        assert_eq!(m.len(), 2);
    }
}

#[cfg(test)]
mod real_page {
    /// `STILLSUIT_DOCS_HTML=<saved docs.screeps.com/api/> cargo test -p stillsuit-core real_page -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn saved_page() {
        let html = std::fs::read_to_string(std::env::var("STILLSUIT_DOCS_HTML").unwrap()).unwrap();
        let m = super::parse(&html);
        let total: usize = m.values().map(Vec::len).sum();
        println!("{} anchors, {total} examples", m.len());
        for a in ["Source", "Creep.moveTo", "Game.getObjectById", "PathFinder.search"] {
            println!("--- {a}: {:?}", m.get(a).map(|v| v.iter().map(|s| s.lines().count()).collect::<Vec<_>>()));
        }
        assert!(total > 200);
    }
}

#[cfg(test)]
mod online {
    /// Reads the real site: `cargo test -p stillsuit-core docs::online -- --ignored`
    #[tokio::test]
    #[ignore]
    // The lock keeps other tests from moving the data folder while this one waits for the site; holding it across
    // the await is the point.
    #[allow(clippy::await_holding_lock)]
    async fn site_and_cache() {
        let d = tempfile::tempdir().unwrap();
        let _env = crate::paths::TEST_ENV.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("STILLSUIT_DATA_DIR", d.path());
        let e = super::examples(false).await;
        assert!(e.problem.is_none(), "{:?}", e.problem);
        assert!(e.examples["Creep.moveTo"].len() >= 2);
        assert!(super::cache_path().exists());
        let again = super::examples(false).await;
        assert_eq!(again.fetched, e.fetched, "second call comes from the cache");
    }
}
