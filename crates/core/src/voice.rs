//! Speech output through the system's own speech tools, run as processes (no build dependencies):
//! speech-dispatcher (`spd-say`) or `espeak-ng` on Linux, `say` on macOS, SAPI through PowerShell on
//! Windows, or Piper voices downloaded on request (`piper`). Text goes in as an argument or on stdin, never through
//! a shell.

use std::{
    collections::VecDeque,
    io::Write,
    path::Path,
    process::Stdio,
    sync::{Arc, Condvar, Mutex},
    thread,
};

use crate::{
    rules::{Backend, VoiceConfig},
    Error, Result,
};

/// At most this many messages wait; the lowest priority one is dropped first.
const MAX_QUEUE: usize = 5;

fn has(program: &str) -> bool {
    crate::proc::command(program)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok()
}

/// The backend `auto` resolves to on this machine.
pub fn resolve(backend: Backend) -> Backend {
    if backend != Backend::Auto {
        return backend;
    }
    match std::env::consts::OS {
        // Piper's voices sound best; used once Piper and a voice are downloaded.
        "linux" if crate::piper::installed() && crate::piper::pick_voice(None).is_some() => Backend::Piper,
        "linux" | "freebsd" if has("spd-say") => Backend::SpeechDispatcher,
        "linux" | "freebsd" if has("espeak-ng") => Backend::Espeak,
        "macos" => Backend::Say,
        "windows" => Backend::Windows,
        _ => Backend::None,
    }
}

/// Keeps text from being read as a command-line option.
fn clean(text: &str) -> String {
    text.trim().trim_start_matches('-').replace(['\n', '\r'], " ")
}

/// Speaks `text` and waits until it is done.
pub fn speak(cfg: &VoiceConfig, text: &str) -> Result<()> {
    let text = clean(text);
    if text.is_empty() {
        return Ok(());
    }
    let backend = resolve(cfg.backend);
    let mut cmd = match backend {
        Backend::None => return Ok(()),
        Backend::Piper => return crate::piper::speak(cfg.voice.as_deref(), cfg.rate, &text),
        Backend::Auto => unreachable!("resolved"),
        Backend::SpeechDispatcher => {
            let mut c = crate::proc::command("spd-say");
            c.arg("-w"); // wait until spoken
            if let Some(v) = &cfg.voice {
                c.args(["-l", v]);
            }
            if let Some(r) = cfg.rate {
                c.args(["-r", &r.clamp(-100, 100).to_string()]);
            }
            c.arg(&text);
            c
        }
        Backend::Espeak => {
            let mut c = crate::proc::command("espeak-ng");
            if let Some(v) = &cfg.voice {
                c.args(["-v", v]);
            }
            if let Some(r) = cfg.rate {
                c.args(["-s", &r.to_string()]);
            }
            c.arg(&text);
            c
        }
        Backend::Say => {
            let mut c = crate::proc::command("say");
            if let Some(v) = &cfg.voice {
                c.args(["-v", v]);
            }
            if let Some(r) = cfg.rate {
                c.args(["-r", &r.to_string()]);
            }
            c.arg(&text);
            c
        }
        Backend::Windows => {
            let mut c = crate::proc::command("powershell");
            c.args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.Speak([Console]::In.ReadToEnd())",
            ]);
            c
        }
    };
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Error::Command(format!("speech ({backend:?}): {e}")))?;
    if backend == Backend::Windows {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
    } else {
        drop(child.stdin.take());
    }
    let out = child.wait_with_output().map_err(|e| Error::Command(e.to_string()))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(Error::Command(format!("speech ({backend:?}) failed: {}", String::from_utf8_lossy(&out.stderr).trim())))
    }
}

/// Writes speech to a WAV file with espeak-ng (tests and checks without a speaker).
pub fn speak_to_wav(cfg: &VoiceConfig, text: &str, path: &Path) -> Result<()> {
    let mut c = crate::proc::command("espeak-ng");
    if let Some(v) = &cfg.voice {
        c.args(["-v", v]);
    }
    let status = c
        .arg("-w")
        .arg(path)
        .arg(clean(text))
        .stdin(Stdio::null())
        .status()
        .map_err(|e| Error::Command(format!("espeak-ng: {e}")))?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::Command(format!("espeak-ng failed ({status})")))
    }
}

/// Inserts by priority (stable within one priority) and drops the last one beyond [`MAX_QUEUE`].
/// Returns false if the new message itself was dropped.
fn enqueue(items: &mut VecDeque<(u8, String)>, priority: u8, text: &str) -> bool {
    let pos = items.iter().position(|(p, _)| *p < priority).unwrap_or(items.len());
    items.insert(pos, (priority, text.to_string()));
    if items.len() > MAX_QUEUE {
        let dropped_new = pos == items.len() - 1;
        items.pop_back();
        return !dropped_new;
    }
    true
}

struct Queue {
    items: VecDeque<(u8, String)>,
    muted: bool,
}

/// A background speaker: messages are spoken one after another, highest priority first.
#[derive(Clone)]
pub struct Speaker {
    inner: Arc<(Mutex<Queue>, Condvar)>,
    config: Arc<Mutex<VoiceConfig>>,
}

impl Speaker {
    pub fn new(config: VoiceConfig, on_error: impl Fn(String) + Send + 'static) -> Self {
        let s = Speaker {
            inner: Arc::new((Mutex::new(Queue { items: VecDeque::new(), muted: false }), Condvar::new())),
            config: Arc::new(Mutex::new(config)),
        };
        let inner = s.inner.clone();
        let config = s.config.clone();
        thread::Builder::new()
            .name("stillsuit-voice".into())
            .spawn(move || loop {
                let text = {
                    let (lock, cv) = &*inner;
                    let mut q = lock.lock().unwrap();
                    while q.items.is_empty() {
                        q = cv.wait(q).unwrap();
                    }
                    q.items.pop_front().unwrap().1
                };
                let cfg = config.lock().unwrap().clone();
                if let Err(e) = speak(&cfg, &text) {
                    on_error(e.to_string());
                }
            })
            .expect("voice thread");
        s
    }

    /// Queues a message. Returns false if it was dropped (muted, or the queue is full of more important ones).
    pub fn say(&self, priority: u8, text: &str) -> bool {
        let (lock, cv) = &*self.inner;
        let mut q = lock.lock().unwrap();
        if q.muted {
            return false;
        }
        let kept = enqueue(&mut q.items, priority, text);
        cv.notify_one();
        kept
    }

    pub fn set_muted(&self, muted: bool) {
        let mut q = self.inner.0.lock().unwrap();
        q.muted = muted;
        if muted {
            q.items.clear();
        }
    }

    pub fn muted(&self) -> bool {
        self.inner.0.lock().unwrap().muted
    }

    pub fn set_config(&self, cfg: VoiceConfig) {
        *self.config.lock().unwrap() = cfg;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_cannot_be_injected() {
        assert_eq!(clean("--help me"), "help me");
        assert_eq!(clean(" a\nb "), "a b");
    }

    #[test]
    fn none_backend_is_silent() {
        let cfg = VoiceConfig { backend: Backend::None, ..Default::default() };
        speak(&cfg, "nothing").unwrap();
    }

    #[test]
    fn queue_priority_and_limit() {
        let mut q = VecDeque::new();
        for (p, t) in [(5, "a"), (9, "b"), (5, "c"), (1, "d"), (7, "e")] {
            assert!(enqueue(&mut q, p, t));
        }
        let order: Vec<_> = q.iter().map(|(_, t)| t.as_str()).collect();
        assert_eq!(order, vec!["b", "e", "a", "c", "d"]);
        assert!(!enqueue(&mut q, 0, "f"), "full: the new, least important one goes");
        assert!(enqueue(&mut q, 10, "g"), "full: the least important waiting one goes");
        let order: Vec<_> = q.iter().map(|(_, t)| t.as_str()).collect();
        assert_eq!(order, vec!["g", "b", "e", "a", "c"]);
    }

    #[test]
    fn muted_speaker_drops() {
        let cfg = VoiceConfig { backend: Backend::None, ..Default::default() };
        let s = Speaker::new(cfg, |_| {});
        s.set_muted(true);
        assert!(!s.say(5, "x"));
        s.set_muted(false);
        assert!(!s.muted());
    }

    #[test]
    fn wav_when_espeak_is_there() {
        if !has("espeak-ng") {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("t.wav");
        speak_to_wav(&VoiceConfig { voice: Some("de".into()), ..Default::default() }, "Angriff in W7N7", &wav).unwrap();
        let bytes = std::fs::read(&wav).unwrap();
        assert_eq!(&bytes[..4], b"RIFF");
        assert!(bytes.len() > 10_000, "{} bytes", bytes.len());
    }
}
