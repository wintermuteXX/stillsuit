//! Profiles and their logins.

use std::{io::IsTerminal, process::ExitCode};

use anyhow::{bail, Context, Result};
use stillsuit_core::{
    api::Api,
    profile::{Auth, Kind, Profile, Profiles},
    secrets::{self, Keyring, SecretStore},
};

use crate::args::{AuthArg, KindArg, ProfileCmd};

pub fn read_secret(prompt: &str, from_stdin: bool) -> Result<String> {
    let s = if from_stdin || !std::io::stdin().is_terminal() {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        line
    } else {
        rpassword::prompt_password(prompt)?
    };
    Ok(s.trim().to_string())
}

pub async fn profile_cmd(action: ProfileCmd) -> Result<ExitCode> {
    let mut profiles = Profiles::load()?;
    match action {
        ProfileCmd::List => {
            for (name, p) in &profiles.profiles {
                let star = if profiles.default.as_deref() == Some(name) { "*" } else { " " };
                let shard = p.shard.as_deref().map(|s| format!(" {s}")).unwrap_or_default();
                println!("{star} {name:16} {:8} {}{shard}", format!("{:?}", p.kind).to_lowercase(), p.url);
            }
        }
        ProfileCmd::Show { name } => {
            let (name, p) = profiles.resolve(name.as_deref())?;
            println!("[{name}]");
            print!("{}", toml_string(p)?);
            if let Some(f) = p.compose_file() {
                println!("# compose file in use: {}", f.display());
            }
        }
        ProfileCmd::Add(a) => {
            let p = Profile {
                kind: match a.kind {
                    KindArg::Local => Kind::Local,
                    KindArg::Private => Kind::Private,
                    KindArg::Mmo => Kind::Mmo,
                },
                url: a.url.trim_end_matches('/').to_string(),
                shard: a.shard,
                shard_colors: Default::default(),
                record_bucket: false,
                branch: a.branch,
                auth: match a.auth {
                    AuthArg::None => Auth::None,
                    AuthArg::Password => Auth::Password,
                    AuthArg::Token => Auth::Token,
                },
                username: a.username,
                compose_file: a.compose_file.map(|f| f.canonicalize().unwrap_or(f)),
                server: None,
                bot: a.bot,
                code_dir: a.code_dir.map(|f| f.canonicalize().unwrap_or(f)),
                build_command: a.build_command,
            };
            profiles.insert(&a.name, p)?;
            profiles.save()?;
            stillsuit_core::mybots::adopt_from_profiles();
            println!("saved profile {} in {}", a.name, Profiles::path().display());
        }
        ProfileCmd::Remove { name } => {
            let p = profiles.remove(&name)?;
            for what in ["password", "token"] {
                Keyring.delete(&secrets::profile_key(&name, what))?;
            }
            profiles.save()?;
            println!("removed profile {name} ({})", p.url);
        }
        ProfileCmd::Default { name } => {
            profiles.resolve(Some(&name))?;
            profiles.default = Some(name.clone());
            profiles.save()?;
            println!("default profile: {name}");
        }
        ProfileCmd::Login { name, stdin } => {
            let (name, p) = profiles.resolve(name.as_deref())?;
            let api = Api::new(&p.url);
            match p.auth {
                Auth::None => bail!("profile {name} has auth = none; add it again with --auth password or --auth token"),
                Auth::Password => {
                    let user = p.username.clone().unwrap_or_default();
                    let pw = read_secret(&format!("password for {user} on {}: ", p.url), stdin)?;
                    api.signin(&user, &pw).await.context("login failed")?;
                    Keyring.set(&secrets::profile_key(&name, "password"), &pw)?;
                    println!("signed in as {user}; password stored in the keychain");
                }
                Auth::Token => {
                    let token = read_secret(&format!("API token for {}: ", p.url), stdin)?;
                    let user = api.whoami(&token).await.context("token rejected")?;
                    Keyring.set(&secrets::profile_key(&name, "token"), &token)?;
                    println!("token of {user} stored in the keychain");
                }
            }
        }
        ProfileCmd::Logout { name } => {
            let (name, _) = profiles.resolve(name.as_deref())?;
            for what in ["password", "token"] {
                Keyring.delete(&secrets::profile_key(&name, what))?;
            }
            println!("removed stored secrets of {name}");
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub fn toml_string(p: &Profile) -> Result<String> {
    // Reuse the on-disk format so `show` prints exactly what is stored.
    let mut one = Profiles::default();
    one.profiles.insert("x".into(), p.clone());
    let text = toml::to_string_pretty(&one)?;
    Ok(text.split_once("[profiles.x]\n").map(|(_, r)| r.to_string()).unwrap_or(text))
}
