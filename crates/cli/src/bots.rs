//! Bots: your own, the catalogue, uploading one; and the benchmark server they play on.

use std::process::ExitCode;

use anyhow::Result;
use stillsuit_core::{benchmark, bots, profile::Profiles, secrets::Keyring};

use crate::{
    ago,
    args::{BenchCmd, BotsCmd, MybotCmd},
};

pub fn mybot_cmd(action: MybotCmd) -> Result<ExitCode> {
    use stillsuit_core::mybots::{self, MyBot};
    match action {
        MybotCmd::List => {
            let all = mybots::load()?;
            if all.is_empty() {
                println!("no bots yet; stillsuit mybot add <name> <folder> [--build \"npm run build\"]");
            }
            for b in all {
                println!("{:16} {}{}", b.name, b.dir.display(), b.build.map(|c| format!("  (build: {c})")).unwrap_or_default());
            }
        }
        MybotCmd::Add { name, dir, build } => {
            let dir = dir.canonicalize().unwrap_or(dir);
            let original = mybots::get(&name).map(|b| b.name);
            mybots::save(original.as_deref(), MyBot { name: name.clone(), dir, build })?;
            println!("saved bot {name} in {}", mybots::path().display());
        }
        MybotCmd::Remove { name } => {
            mybots::remove(&name)?;
            println!("removed bot {name} (its folder is untouched)");
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub async fn bots_cmd(action: BotsCmd) -> Result<ExitCode> {
    match action {
        BotsCmd::List => {
            for b in bots::catalogue() {
                let inst = bots::installed(&b.id).map(|i| format!("fetched {} ({} modules, {} KB)", i.version, i.modules, i.bytes / 1024)).unwrap_or_else(|| "not fetched".into());
                let kind = match &b.source {
                    bots::Source::Npm { .. } => "npm",
                    bots::Source::Git { .. } => "git",
                    bots::Source::Archive { .. } => "tgz",
                    bots::Source::Local { .. } => "dir",
                };
                println!("{:10} {:10} {:4} {:9} {}{}\n{:10} {}", b.id, b.name, kind, b.license, inst, if b.copyleft() { "  (copyleft)" } else { "" }, "", b.about);
            }
        }
        BotsCmd::Get { id } => {
            let entry = bots::find(&id)?;
            let by = if entry.author.is_empty() { String::new() } else { format!(" by {}", entry.author) };
            let at = if entry.homepage.is_empty() { String::new() } else { format!(" from {}", entry.homepage) };
            println!("{}{by} ({}){at}", entry.name, entry.license);
            if entry.copyleft() {
                println!("note: {} requires sharing the source of changed versions you pass on", entry.license);
            }
            let i = bots::fetch(&entry, |l| println!("  {l}")).await?;
            println!("fetched {} {}", i.id, i.version);
        }
        BotsCmd::Remove { id } => {
            bots::remove(&id)?;
            println!("removed {id}");
        }
        BotsCmd::Add { source, id } => {
            let mut e = bots::detect(&source).await?;
            if let Some(id) = id {
                e.id = id;
            }
            let p = bots::save_user(&e)?;
            println!("added {} ({}, {}) as {}\n  {}", e.name, e.license, e.version(), e.id, p.display());
            if e.needs_docker() {
                println!("  it is built in a Docker container when fetched; check the build line in the file");
            }
            println!("fetch it with: stillsuit bots get {}", e.id);
        }
        BotsCmd::Forget { id } => {
            if !bots::user_ids().contains(&id) {
                return Err(stillsuit_core::Error::Command(format!("{id} is not a bot you added")).into());
            }
            bots::remove_user(&id)?;
            println!("removed {id} from the catalogue");
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub async fn bench_cmd(action: BenchCmd) -> Result<ExitCode> {
    match action {
        BenchCmd::Up => {
            benchmark::ensure_running(&Keyring, None, |l| println!("{l}")).await?;
            println!("benchmark server up at {}", benchmark::bench_url());
        }
        BenchCmd::Down => {
            benchmark::stop_server()?;
            println!("benchmark server stopped");
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Uploads a bot, shows what was uploaded before, or puts an earlier upload back.
pub async fn deploy_cmd(profile: Option<&str>, bot: Option<String>, yes: bool, history: bool, back: Option<usize>) -> Result<ExitCode> {
    use stillsuit_core::mybots::{self, BotRef};
    stillsuit_core::mybots::adopt_from_profiles();
    let profiles = Profiles::load()?;
    let (name, p) = profiles.resolve(profile)?;
    let past = stillsuit_core::deploy::history(&name);
    if history {
        if past.is_empty() {
            println!("nothing was deployed to {name} yet");
        }
        for (i, d) in past.iter().enumerate() {
            let r = &d.record;
            let back = r.back_to.map(|t| format!(", back to the one of {}", ago(t))).unwrap_or_default();
            let subject = r.git.as_ref().map(|g| format!("  {}", g.subject)).unwrap_or_default();
            println!("{:3}  {:14} {}  branch {}{back}{}{subject}", i + 1, ago(r.at), r.bot.as_deref().unwrap_or("?"), r.branch, if d.kept { "" } else { "  (code no longer kept)" });
        }
        return Ok(ExitCode::SUCCESS);
    }
    let confirmed = |what: &str| -> Result<bool> {
        eprint!("replace the code in branch {} on {name} ({}) with {what}? [y/N] ", p.branch, p.url);
        let mut answer = String::new();
        std::io::stdin().read_line(&mut answer)?;
        Ok(matches!(answer.trim(), "y" | "Y" | "yes"))
    };
    if let Some(n) = back {
        let d = n.checked_sub(1).and_then(|i| past.get(i)).ok_or_else(|| anyhow::anyhow!("no deploy {n} to {name} (see --history)"))?;
        let what = format!("{} of {}", d.record.bot.as_deref().unwrap_or("the code"), ago(d.record.at));
        if !yes && !confirmed(&what)? {
            println!("not deployed");
            return Ok(ExitCode::FAILURE);
        }
        let session = stillsuit_core::session::Session::open(&name, p, &Keyring).await?;
        let r = stillsuit_core::deploy::back(&name, p, &session, d.record.at, |l| println!("  {l}")).await?;
        println!("deployed {what} to {name}, branch {}", r.branch);
        return Ok(ExitCode::SUCCESS);
    }
    let bot = match bot {
        Some(b) => BotRef::parse(&b)?,
        None => BotRef::Mine(p.bot.clone().ok_or_else(|| anyhow::anyhow!("profile {name} suggests no bot; pass --bot mine:<name> or bot:<id>"))?),
    };
    if !yes && !confirmed(&bot.key())? {
        println!("not deployed");
        return Ok(ExitCode::FAILURE);
    }
    let session = stillsuit_core::session::Session::open(&name, p, &Keyring).await?;
    let code = mybots::code(&bot, &mut |l| println!("  {l}")).await?;
    let r = stillsuit_core::deploy::deploy(&name, p, &session, &code, |l| println!("  {l}")).await?;
    println!("deployed {} {} to {name}, branch {}", code.label, code.version, r.branch);
    Ok(ExitCode::SUCCESS)
}
