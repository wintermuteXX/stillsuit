//! Player badges for the world map and the rankings. On the official server each is a request of its own and a map
//! shows hundreds of players: they are read one after the other, never use more than half of the pace (see
//! `ratelimit`), so what the user waits for goes first, and are kept on disk for a week.

use std::{
    path::PathBuf,
    time::{Duration, SystemTime},
};

use crate::{api::Api, error::Result, paths, ratelimit, worldmap::source_folder};

const KEEP: Duration = Duration::from_secs(7 * 24 * 3600);

/// Where the badges of the server at `base` are kept.
pub(crate) fn folder(base: &str) -> PathBuf {
    paths::data_dir().join("badges").join(source_folder(base))
}

fn file(base: &str, user: &str) -> Option<PathBuf> {
    let ok = !user.is_empty() && user.len() <= 100 && user.chars().all(|c| c.is_ascii_alphanumeric() || "-_%.".contains(c));
    ok.then(|| folder(base).join(format!("{user}.svg")))
}

/// The badge of `user` (URL-safe) on the server at `base`, without hurry.
pub async fn badge(base: &str, user: &str) -> Result<Vec<u8>> {
    let api = Api::new(base);
    let host = reqwest::Url::parse(base).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default();
    if !ratelimit::is_official(&host) {
        return api.badge_svg(user).await;
    }
    let file = file(base, user);
    let kept = || {
        let f = file.as_ref()?;
        let at = std::fs::metadata(f).ok()?.modified().ok()?;
        Some((SystemTime::now().duration_since(at).unwrap_or_default(), std::fs::read(f).ok()?))
    };
    if let Some((_, svg)) = kept().filter(|(age, _)| *age < KEEP) {
        return Ok(svg);
    }
    let _turn = ratelimit::background(&host).await;
    // Asked for twice (e.g. again after a reset): the other one got it while this one waited.
    if let Some((_, svg)) = kept().filter(|(age, _)| *age < KEEP) {
        return Ok(svg);
    }
    match api.badge_svg(user).await {
        Ok(svg) => {
            if let Some(f) = &file {
                let _ = f.parent().map(std::fs::create_dir_all);
                let _ = std::fs::write(f, &svg);
            }
            Ok(svg)
        }
        // An old one is better than none.
        Err(e) => kept().map(|(_, svg)| svg).ok_or(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_stay_in_their_folder() {
        assert!(file("https://screeps.com", "Some-One").unwrap().ends_with("badges/screeps_com/Some-One.svg"));
        assert!(file("https://screeps.com/season", "x").unwrap().ends_with("badges/screeps_com_season/x.svg"));
        for bad in ["", "../x", "a/b", "a b"] {
            assert!(file("https://screeps.com", bad).is_none(), "{bad}");
        }
    }
}
