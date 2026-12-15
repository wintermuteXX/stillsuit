//! Diagnostics: a log file (`<data>/logs/stillsuit.log`, moved to `stillsuit.1.log` at 1 MB, so at most 2 MB) and a
//! summary for bug reports. Secrets never go into either: they live in the system keychain, and the summary lists
//! only whether a profile has a login.

use std::{
    io::Write,
    path::PathBuf,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::Serialize;

use crate::{paths, profile::Profiles};

pub const MAX_BYTES: u64 = 1024 * 1024;
static WRITE: Mutex<()> = Mutex::new(());

pub fn log_dir() -> PathBuf {
    paths::data_dir().join("logs")
}

pub fn log_file() -> PathBuf {
    log_dir().join("stillsuit.log")
}

fn timestamp() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    chrono::DateTime::from_timestamp(secs, 0).map(|t| t.format("%Y-%m-%d %H:%M:%S UTC").to_string()).unwrap_or_default()
}

/// Appends a line (`level` such as "info", "error"); never fails the caller.
pub fn log(level: &str, message: &str) {
    let _guard = WRITE.lock();
    let file = log_file();
    let _ = std::fs::create_dir_all(log_dir());
    if std::fs::metadata(&file).map(|m| m.len() > MAX_BYTES).unwrap_or(false) {
        let _ = std::fs::rename(&file, log_dir().join("stillsuit.1.log"));
    }
    // One line per entry: line breaks inside a message are kept visible but do not start new entries.
    let one_line = message.replace('\n', " ⏎ ");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&file) {
        let _ = writeln!(f, "{} {:5} {}", timestamp(), level, one_line);
    }
}

/// The last `n` lines of the log (both files if the current one is short).
pub fn tail(n: usize) -> Vec<String> {
    let read = |p: PathBuf| std::fs::read_to_string(p).unwrap_or_default();
    let text = format!("{}{}", read(log_dir().join("stillsuit.1.log")), read(log_file()));
    let lines: Vec<String> = text.lines().map(String::from).collect();
    lines[lines.len().saturating_sub(n)..].to_vec()
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ProfileInfo {
    pub name: String,
    pub kind: String,
    pub url: String,
    pub shard: Option<String>,
    pub auth: String,
    pub has_login: bool,
}

/// Memory of the app in MB: the app itself and with its child processes (the web views run in their own processes).
/// Linux only (from /proc); elsewhere unknown.
pub fn memory_mb() -> Option<(f64, f64)> {
    #[cfg(target_os = "linux")]
    {
        let rss = |pid: &str| -> Option<f64> {
            let t = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
            let kb: f64 = t.lines().find_map(|l| l.strip_prefix("VmRSS:"))?.split_whitespace().next()?.parse().ok()?;
            Some(kb / 1024.0)
        };
        let me = std::process::id().to_string();
        let own = rss(&me)?;
        // Children and their children (the web view processes), found by parent id.
        let mut parents = vec![me.clone()];
        let mut total = own;
        let procs: Vec<(String, String)> = std::fs::read_dir("/proc")
            .ok()?
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let pid = e.file_name().to_string_lossy().to_string();
                if !pid.chars().all(|c| c.is_ascii_digit()) {
                    return None;
                }
                let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
                // The parent id is the 2nd field after the name, which is in parentheses and may contain spaces.
                let ppid = stat.rsplit(')').next()?.split_whitespace().nth(1)?.to_string();
                Some((pid, ppid))
            })
            .collect();
        while let Some(parent) = parents.pop() {
            for (pid, ppid) in &procs {
                if *ppid == parent {
                    total += rss(pid).unwrap_or(0.0);
                    parents.push(pid.clone());
                }
            }
        }
        Some((own, total))
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Diagnostics {
    pub version: String,
    pub os: String,
    pub arch: String,
    pub config_dir: String,
    pub data_dir: String,
    pub log_file: String,
    pub profiles: Vec<ProfileInfo>,
    pub log: Vec<String>,
    /// The app's memory in MB, alone and with its web view processes.
    pub memory_mb: Option<(f64, f64)>,
    /// What servers said about their limits, and requests per official host in the last minute.
    pub limits: Vec<crate::ratelimit::EndpointLimit>,
    pub requests_last_minute: Vec<(String, usize)>,
}

/// The system's name and version where it says so (Linux: /etc/os-release).
pub fn os_name() -> String {
    if let Ok(t) = std::fs::read_to_string("/etc/os-release") {
        if let Some(name) = t.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")) {
            return name.trim_matches('"').to_string();
        }
    }
    std::env::consts::OS.to_string()
}

/// The summary for a bug report; `has_login` tells for a profile whether a login is stored.
pub fn collect(version: &str, has_login: impl Fn(&str) -> bool) -> Diagnostics {
    let profiles = Profiles::load()
        .map(|all| {
            all.profiles
                .iter()
                .map(|(name, p)| ProfileInfo {
                    name: name.clone(),
                    kind: format!("{:?}", p.kind).to_lowercase(),
                    url: p.url.clone(),
                    shard: p.shard.clone(),
                    auth: format!("{:?}", p.auth).to_lowercase(),
                    has_login: has_login(name),
                })
                .collect()
        })
        .unwrap_or_default();
    Diagnostics {
        version: version.to_string(),
        os: os_name(),
        arch: std::env::consts::ARCH.to_string(),
        config_dir: paths::config_dir().display().to_string(),
        data_dir: paths::data_dir().display().to_string(),
        log_file: log_file().display().to_string(),
        profiles,
        log: tail(200),
        memory_mb: memory_mb(),
        limits: crate::ratelimit::snapshot().0,
        requests_last_minute: crate::ratelimit::snapshot().1,
    }
}

/// The summary as plain text, to paste into a bug report.
pub fn as_text(d: &Diagnostics) -> String {
    let mut s = format!(
        "STILLSUIT {}\nSystem: {} ({})\nConfig: {}\nData: {}\n\nProfiles:\n",
        d.version, d.os, d.arch, d.config_dir, d.data_dir
    );
    if d.profiles.is_empty() {
        s.push_str("  (none)\n");
    }
    for p in &d.profiles {
        s.push_str(&format!(
            "  {}: {} {}{} auth={} login={}\n",
            p.name,
            p.kind,
            p.url,
            p.shard.as_deref().map(|sh| format!(" ({sh})")).unwrap_or_default(),
            p.auth,
            if p.has_login { "yes" } else { "no" }
        ));
    }
    if let Some((own, total)) = d.memory_mb {
        s.push_str(&format!("\nMemory: {own:.0} MB, {total:.0} MB with the web views\n"));
    }
    if !d.limits.is_empty() {
        s.push_str("\nServer limits:\n");
        for l in &d.limits {
            s.push_str(&format!("  {}{}: {:?} of {:?} left\n", l.host, l.endpoint, l.remaining, l.limit));
        }
    }
    s.push_str(&format!("\nLast log lines ({}):\n", d.log_file));
    for l in &d.log {
        s.push_str(l);
        s.push('\n');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logs_rotate_and_tail() {
        let d = tempfile::tempdir().unwrap();
        let _env = crate::paths::TEST_ENV.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("STILLSUIT_DATA_DIR", d.path());
        log("error", "first\nsecond line");
        log("info", "next");
        let t = tail(10);
        assert_eq!(t.len(), 2);
        assert!(t[0].contains("error first ⏎ second line"), "{t:?}");
        // Over the limit: the file moves aside, the newest lines stay readable.
        std::fs::write(log_file(), "x".repeat(MAX_BYTES as usize + 1)).unwrap();
        log("info", "after rotation");
        assert!(log_dir().join("stillsuit.1.log").exists());
        assert!(tail(1)[0].contains("after rotation"));
        let text = as_text(&collect("0.0.0", |_| false));
        assert!(text.contains("STILLSUIT 0.0.0") && text.contains("after rotation"));
        #[cfg(target_os = "linux")]
        {
            let (own, total) = memory_mb().unwrap();
            assert!(own > 1.0 && total >= own, "{own} {total}");
        }
    }
}
