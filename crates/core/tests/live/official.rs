//! The official server's read-only answers parsed for real (power creeps, Overview). Not run by default:
//!
//! `STILLSUIT_LIVE_MMO=<MMO profile> cargo test -p stillsuit-core --test live official:: -- --ignored --nocapture`
//!
//! Prints counts only, no names.

use stillsuit_core::{overview, power, profile::Profiles, secrets::Keyring, session::Session};

#[tokio::test]
#[ignore]
async fn power_and_overview() {
    let name = std::env::var("STILLSUIT_LIVE_MMO").expect("set STILLSUIT_LIVE_MMO to an MMO profile");
    let profiles = Profiles::load().unwrap();
    let (name, p) = profiles.resolve(Some(&name)).unwrap();
    let s = Session::open(&name, p, &Keyring).await.unwrap();

    let v = power::load(&s).await.unwrap();
    println!("GPL {} ({:.0} %), used {}, power creeps {}, spawned {}", v.level, v.progress * 100.0, v.used, v.creeps.len(), v.creeps.iter().filter(|c| c.shard.is_some()).count());
    assert!(v.creeps.iter().all(|c| !c.id.is_empty() && !c.class.is_empty()));

    for interval in [8, 180, 1440] {
        let o = overview::load(&s, interval, "energyHarvested", false).await.unwrap();
        let now = chrono::Utc::now().timestamp();
        let last = o.series.iter().flat_map(|x| x.points.last()).map(|p| p.0).max().unwrap_or(0);
        println!("interval {interval}: {} rooms, {} values each, last value ends {} min ago, totals {}", o.series.len(), o.series.first().map(|x| x.points.len()).unwrap_or(0), (now - last) / 60, o.totals.len());
        if last > 0 {
            assert!((now - last).abs() < interval as i64 * 60 * 3, "endTime × interval should be about now");
        }
    }
}
