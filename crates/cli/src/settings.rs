//! Settings: the voice rules, and moving everything to another computer.

use std::{path::PathBuf, process::ExitCode};

use anyhow::{bail, Result};
use stillsuit_core::{paths, profile::Profiles, rules, settings_io, voice};

pub fn export_cmd(file: Option<PathBuf>) -> Result<ExitCode> {
    let file = file.unwrap_or_else(|| settings_io::file_name().into());
    if file.exists() {
        bail!("{} exists; name another file", file.display());
    }
    let b = settings_io::export(Default::default())?;
    std::fs::write(&file, serde_json::to_string_pretty(&b)?)?;
    println!("wrote {} ({} files). Logins are not in it: on another computer, `stillsuit profile login` each profile once.", file.display(), b.files.len());
    Ok(ExitCode::SUCCESS)
}

pub fn import_cmd(file: PathBuf, yes: bool) -> Result<ExitCode> {
    let b = settings_io::parse(&std::fs::read_to_string(&file)?)?;
    println!("from STILLSUIT {}, written {}", b.app_version, b.created);
    let changes = settings_io::preview(&b);
    for c in &changes {
        let what = match c.state {
            "new" => "new",
            "changed" => "replaces this computer's",
            _ => "the same",
        };
        println!("  {:<32} {what}", c.path);
    }
    let only: Vec<String> = changes.iter().filter(|c| c.state != "same").map(|c| c.path.clone()).collect();
    if only.is_empty() {
        println!("nothing to import");
    } else if !yes {
        println!("nothing written; run again with --yes to import {} file(s)", only.len());
    } else {
        match settings_io::apply(&b, &only)? {
            Some(dir) => println!("imported {} file(s); the replaced ones are in {}", only.len(), dir.display()),
            None => println!("imported {} file(s)", only.len()),
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub fn rules_init_cmd(profile: Option<String>, force: bool) -> Result<ExitCode> {
    let dir = paths::config_dir();
    let path = match &profile {
        Some(p) => dir.join("rules").join(format!("{p}.toml")),
        None => dir.join("rules.toml"),
    };
    if path.exists() && !force {
        bail!("{} exists (use --force to overwrite)", path.display());
    }
    std::fs::create_dir_all(path.parent().unwrap())?;
    std::fs::write(&path, rules::DEFAULT_RULES)?;
    println!("wrote {}; edit it, then check with `stillsuit rules check`", path.display());
    Ok(ExitCode::SUCCESS)
}

pub fn rules_check_cmd(profile: Option<&str>) -> Result<ExitCode> {
    let profiles = Profiles::load()?;
    let (name, _) = profiles.resolve(profile)?;
    let (file, from) = rules::load(&name)?;
    rules::Engine::new(&file)?;
    println!("rules for {name}: {from}");
    println!("voice: {:?} -> {:?}{}", file.voice.backend, voice::resolve(file.voice.backend), file.voice.voice.as_deref().map(|v| format!(", voice {v}")).unwrap_or_default());
    if let Some(q) = &file.quiet_hours {
        println!("quiet hours: {q}");
    }
    for r in &file.rules {
        let on = match (&r.event, &r.pattern) {
            (Some(e), Some(p)) => format!("event {e} + /{p}/"),
            (Some(e), None) => format!("event {e}"),
            (None, Some(p)) => format!("/{p}/"),
            (None, None) => unreachable!("checked"),
        };
        println!("  {:14} p{} {:28} \"{}\"{}", r.name, r.priority, on, r.say, if r.urgent { " (urgent)" } else { "" });
    }
    Ok(ExitCode::SUCCESS)
}
