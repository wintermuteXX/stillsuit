//! Starting other programs (docker, git, the bot's build command, speech). An installed app starts under other
//! conditions than one from a terminal, and each of these showed only there:
//! - from the desktop, `PATH` can lack the folders the user's shell adds (macOS: Homebrew, Docker; Linux: nvm), so
//!   docker or npm were "not found": the login shell is asked once for its `PATH`;
//! - the AppImage points library, Python and other search paths into itself, which the programs it starts must not
//!   inherit;
//! - on Windows each started console program would flash up a window of its own.

use std::{
    ffi::OsStr,
    process::Command,
    sync::OnceLock,
};

/// Like `Command::new`, for a program outside STILLSUIT. Every start of one goes through here.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    for (name, value) in changes() {
        match value {
            Some(v) => c.env(name, v),
            None => c.env_remove(name),
        };
    }
    c
}

/// Opens an address or folder with the desktop's program where the usual way would hand on the AppImage's paths.
/// `None`: not in an AppImage, use the usual way.
pub fn open_from_appimage(target: &str) -> Option<std::io::Result<()>> {
    std::env::var_os("APPDIR")?;
    Some(command("xdg-open").arg(target).spawn().map(|mut child| {
        std::thread::spawn(move || child.wait());
    }))
}

/// Finds out the environment for other programs ahead of the first one (asking the shell may take a second).
pub fn warm() {
    changes();
}

type Change = (String, Option<String>);

/// What to change in the environment for other programs.
fn changes() -> &'static [Change] {
    static C: OnceLock<Vec<Change>> = OnceLock::new();
    C.get_or_init(|| if cfg!(unix) { find_changes() } else { vec![] })
}

fn find_changes() -> Vec<Change> {
    let vars: Vec<(String, String)> = std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))).collect();
    let mut out = std::env::var("APPDIR").map(|dir| without_appdir(&vars, &dir)).unwrap_or_default();
    let own = match out.iter().find(|c| c.0 == "PATH") {
        Some((_, v)) => v.clone().unwrap_or_default(),
        None => std::env::var("PATH").unwrap_or_default(),
    };
    let shell = if from_terminal() { None } else { shell_path(&out) };
    let mut more: Vec<String> = shell.iter().flat_map(|p| p.split(':')).map(String::from).collect();
    if cfg!(target_os = "macos") {
        more.extend(["/opt/homebrew/bin", "/usr/local/bin", "/Applications/Docker.app/Contents/Resources/bin"].map(String::from));
    }
    let path = join_path(&own, &more);
    if path != own {
        out.retain(|c| c.0 != "PATH");
        out.push(("PATH".into(), Some(path)));
    }
    out
}

/// The AppImage's own folders taken out of all search paths; a variable with nothing else in it is dropped.
fn without_appdir(vars: &[(String, String)], appdir: &str) -> Vec<Change> {
    let appdir = appdir.trim_end_matches('/');
    if appdir.is_empty() {
        return vec![];
    }
    let inside = |p: &str| p == appdir || p.strip_prefix(appdir).is_some_and(|r| r.starts_with('/'));
    vars.iter()
        .filter(|(_, v)| v.split(':').any(inside))
        .map(|(k, v)| {
            let rest: Vec<&str> = v.split(':').filter(|p| !p.is_empty() && !inside(p)).collect();
            (k.clone(), (!rest.is_empty()).then(|| rest.join(":")))
        })
        .collect()
}

/// `own` followed by the folders of `more` it lacks.
fn join_path(own: &str, more: &[String]) -> String {
    let mut all: Vec<&str> = own.split(':').filter(|p| !p.is_empty()).collect();
    for p in more {
        if p.starts_with('/') && !all.contains(&p.as_str()) {
            all.push(p);
        }
    }
    all.join(":")
}

/// Started from a terminal: its shell has set `PATH` already (and an interactive shell started here would take the
/// terminal over).
fn from_terminal() -> bool {
    std::fs::File::open("/dev/tty").is_ok()
}

/// The `PATH` of the user's login shell, waiting at most 3 seconds for it.
fn shell_path(env: &[Change]) -> Option<String> {
    use std::{io::Read, process::Stdio, time::{Duration, Instant}};
    let shell = std::env::var("SHELL").ok().filter(|s| s.starts_with('/'))?;
    let mut c = Command::new(shell);
    c.args(["-ilc", "/usr/bin/env"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    for (name, value) in env {
        match value {
            Some(v) => c.env(name, v),
            None => c.env_remove(name),
        };
    }
    let mut child = c.spawn().ok()?;
    let mut out = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = out.read_to_end(&mut text);
        let _ = tx.send(String::from_utf8_lossy(&text).into_owned());
    });
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(3) {
        if matches!(child.try_wait(), Ok(Some(_)) | Err(_)) {
            return path_line(&rx.recv_timeout(Duration::from_secs(1)).ok()?);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
    None
}

/// The last `PATH=` line of `env`'s output (the shell's start files may print, too).
fn path_line(text: &str) -> Option<String> {
    text.lines().rev().find_map(|l| l.strip_prefix("PATH=")).map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_appimages_paths_stay_in_it() {
        let v = |k: &str, v: &str| (k.to_string(), v.to_string());
        let vars = [
            v("LD_LIBRARY_PATH", "/tmp/.mount_a/usr/lib/:/tmp/.mount_a/lib/:/opt/own"),
            v("PYTHONHOME", "/tmp/.mount_a/usr/"),
            v("PATH", "/tmp/.mount_a/usr/bin/:/usr/bin:/bin"),
            v("APPDIR", "/tmp/.mount_a"),
            v("HOME", "/home/me"),
            v("OTHER", "/tmp/.mount_ab/x"),
        ];
        let some = |s: &str| Some(s.to_string());
        assert_eq!(
            without_appdir(&vars, "/tmp/.mount_a/"),
            vec![
                ("LD_LIBRARY_PATH".to_string(), some("/opt/own")),
                ("PYTHONHOME".to_string(), None),
                ("PATH".to_string(), some("/usr/bin:/bin")),
                ("APPDIR".to_string(), None),
            ]
        );
        assert!(without_appdir(&vars, "").is_empty());
    }

    #[test]
    fn the_shells_folders_come_after_the_own_ones() {
        let more = ["/usr/bin", "/opt/homebrew/bin", "", "relative", "/opt/homebrew/bin"].map(String::from);
        assert_eq!(join_path("/usr/bin:/bin", &more), "/usr/bin:/bin:/opt/homebrew/bin");
        assert_eq!(path_line("Welcome\nPATH=/a\nPATH=/a:/b\nX=1\n").as_deref(), Some("/a:/b"));
        assert_eq!(path_line("nothing"), None);
    }

    /// By hand, as the desktop starts an app: `setsid env -i HOME=$HOME SHELL=$SHELL PATH=/usr/bin:/bin <test> …`.
    #[test]
    #[ignore = "asks the login shell of the machine"]
    fn what_other_programs_get() {
        let started = std::time::Instant::now();
        println!("from a terminal: {}, changes: {:?}, {} ms", from_terminal(), find_changes(), started.elapsed().as_millis());
    }

    /// No start of another program past this file: it would work from a terminal and fail in the installed app.
    #[test]
    fn every_program_starts_through_here() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        for dir in [root.join("src"), root.join("../../src-tauri/src")] {
            for f in std::fs::read_dir(dir).unwrap().flatten().map(|f| f.path()) {
                if f.extension().is_some_and(|e| e == "rs") && !f.ends_with("proc.rs") {
                    assert!(!std::fs::read_to_string(&f).unwrap().contains("Command::new("), "{}: use proc::command", f.display());
                }
            }
        }
    }
}
