//! Piper voices (neural, offline), downloaded on request into STILLSUIT's own data folder: nothing is installed on
//! the system (no package manager, nothing in `/usr` or the `PATH`, no service). STILLSUIT starts Piper from there for
//! each sentence and plays the result with the system's player (`pw-play`, `paplay` or `aplay`).
//!
//! Piper is the last release of the original project, `rhasspy/piper` 2023.11.14-2 (MIT; archived in October 2025):
//! a self-contained archive with the program, its libraries and espeak-ng's pronunciation data. Linux only for now;
//! macOS and Windows have good voices of their own. Voices come from `rhasspy/piper-voices` on Hugging Face, a fixed
//! list with free licences. Every file is checked against the SHA-256 recorded here before it is used.
//!
//! Layout: `<data>/voices/piper/piper/` (the program), `<data>/voices/piper/voices/<id>.onnx` and `.onnx.json`.

use std::{
    io::Write,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::{paths, Error, Result};

pub const RELEASE: &str = "2023.11.14-2";

/// The Piper program for one system.
pub struct Archive {
    pub arch: &'static str,
    pub file: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

pub const ARCHIVES: [Archive; 2] = [
    Archive {
        arch: "x86_64",
        file: "piper_linux_x86_64.tar.gz",
        size: 26_460_462,
        sha256: "a50cb45f355b7af1f6d758c1b360717877ba0a398cc8cbe6d2a7a3a26e225992",
    },
    Archive {
        arch: "aarch64",
        file: "piper_linux_aarch64.tar.gz",
        size: 26_004_717,
        sha256: "fea0fd2d87c54dbc7078d0f878289f404bd4d6eea6e7444a77835d1537ab88eb",
    },
];

/// A voice of the fixed list.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Voice {
    /// e.g. `de_DE-thorsten-medium`.
    pub id: &'static str,
    pub language: &'static str,
    pub name: &'static str,
    pub quality: &'static str,
    /// Folder in `rhasspy/piper-voices`.
    #[serde(skip)]
    pub path: &'static str,
    pub size: u64,
    #[serde(skip)]
    pub onnx_sha256: &'static str,
    #[serde(skip)]
    pub json_size: u64,
    #[serde(skip)]
    pub json_sha256: &'static str,
    pub licence: &'static str,
    pub licence_url: &'static str,
}

/// `rhasspy/piper-voices` at a fixed revision (August 2025): later revisions retrained several voices for Piper 1.5,
/// whose settings files this Piper release cannot read.
const HF: &str =
    "https://huggingface.co/rhasspy/piper-voices/resolve/b23e00315cccfa7360b3a7f89b95da786efc4656";

pub const VOICES: [Voice; 7] = [
    Voice {
        id: "en_US-joe-medium",
        language: "English (US)",
        name: "Joe",
        quality: "medium",
        path: "en/en_US/joe/medium",
        size: 63_201_294,
        onnx_sha256: "58afce0321b8d9c46d7cdf9c16500cc55a793b4220212dba6b70fb788b3baf06",
        json_size: 4794,
        json_sha256: "3d6d5410b3795cb1950595247ef8f06190719e6fdbfa3a2356d8ec368e1aad33",
        licence: "CC0",
        licence_url: "https://github.com/OHF-Voice/voice-datasets",
    },
    Voice {
        id: "en_GB-alba-medium",
        language: "English (UK)",
        name: "Alba",
        quality: "medium",
        path: "en/en_GB/alba/medium",
        size: 63_201_294,
        onnx_sha256: "401369c4a81d09fdd86c32c5c864440811dbdcc66466cde2d64f7133a66ad03b",
        json_size: 4888,
        json_sha256: "aa965a2f02ecced632c2694e1fc72bbff6d65f265fab567ca945918c73dd89f4",
        licence: "CC BY 4.0",
        licence_url: "https://creativecommons.org/licenses/by/4.0/",
    },
    Voice {
        id: "en_GB-cori-medium",
        language: "English (UK)",
        name: "Cori",
        quality: "medium",
        path: "en/en_GB/cori/medium",
        size: 63_531_379,
        onnx_sha256: "1899f98e5fb8310154f3c2973f4b8a929ba7245e722b3d3a85680b833d95f10d",
        json_size: 4965,
        json_sha256: "12357b7ac02fc00c5b520b6aa745c994e037ecd37f14d6038a24e93dcd1f098c",
        licence: "CC BY 4.0",
        licence_url: "https://www.openslr.org/109/",
    },
    Voice {
        id: "en_GB-cori-high",
        language: "English (UK)",
        name: "Cori",
        quality: "high",
        path: "en/en_GB/cori/high",
        size: 114_219_352,
        onnx_sha256: "470b4dd634c98f8a4850d7626ffc3dfc90774628eeef6605a6dd8f88f30a5903",
        json_size: 4963,
        json_sha256: "9e7fb5b5671612c22f3c81cbe46c1ae87b031a4632bcb509e499dad6f1e2adec",
        licence: "CC BY 4.0",
        licence_url: "https://www.openslr.org/109/",
    },
    Voice {
        id: "de_DE-thorsten-medium",
        language: "German",
        name: "Thorsten",
        quality: "medium",
        path: "de/de_DE/thorsten/medium",
        size: 63_201_294,
        onnx_sha256: "7e64762d8e5118bb578f2eea6207e1a35a8e0c30595010b666f983fc87bb7819",
        json_size: 4819,
        json_sha256: "974adee790533adb273a1ac88f49027d2a1b8f0f2cf4905954a4791e79264e85",
        licence: "CC0",
        licence_url: "https://github.com/thorstenMueller/Thorsten-Voice",
    },
    Voice {
        id: "de_DE-thorsten-high",
        language: "German",
        name: "Thorsten",
        quality: "high",
        path: "de/de_DE/thorsten/high",
        size: 113_895_201,
        onnx_sha256: "9df1c43c61149ef9b39e618e2b861fbe41e1fcea9390b2dac62e8761573ea4f1",
        json_size: 4875,
        json_sha256: "6de734444e4c3f9e33b7ebe2746dbc19b71e85f613e79c65acf623200b99a76a",
        licence: "CC0",
        licence_url: "https://github.com/thorstenMueller/Thorsten-Voice",
    },
    Voice {
        id: "de_DE-kerstin-low",
        language: "German",
        name: "Kerstin",
        quality: "low",
        path: "de/de_DE/kerstin/low",
        size: 63_104_526,
        onnx_sha256: "d352a7641892cebf2903859af94e9ba81a141110215fe3943bcda7f7da401b7a",
        json_size: 4158,
        json_sha256: "56e708556b7b9b7a53c4f8957e021421e69f11a600962bba554cffbe72cf2d47",
        licence: "CC0",
        licence_url: "https://github.com/rhasspy/dataset-voice-kerstin",
    },
];

pub fn find_voice(id: &str) -> Option<&'static Voice> {
    VOICES.iter().find(|v| v.id == id)
}

pub fn dir() -> PathBuf {
    paths::data_dir().join("voices").join("piper")
}

fn program_in(dir: &Path) -> PathBuf {
    dir.join("piper").join("piper")
}

pub fn program() -> PathBuf {
    program_in(&dir())
}

pub fn voice_file(id: &str) -> PathBuf {
    dir().join("voices").join(format!("{id}.onnx"))
}

/// The archive for this machine, if Piper runs here.
pub fn archive() -> Option<&'static Archive> {
    if std::env::consts::OS != "linux" {
        return None;
    }
    ARCHIVES.iter().find(|a| a.arch == std::env::consts::ARCH)
}

pub fn installed() -> bool {
    program().is_file()
}

pub fn voice_installed(id: &str) -> bool {
    let f = voice_file(id);
    f.is_file() && f.with_extension("onnx.json").is_file()
}

/// A player for WAV files, from the system (PipeWire, PulseAudio or ALSA).
pub fn player() -> Option<&'static str> {
    ["pw-play", "paplay", "aplay"].into_iter().find(|p| {
        crate::proc::command(p)
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok()
    })
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename = "PiperVoiceView")] // its name in the UI bindings (another type has the same)
pub struct VoiceView {
    #[serde(flatten)]
    pub voice: Voice,
    pub installed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename = "PiperStatus")] // its name in the UI bindings (another type has the same)
pub struct Status {
    /// Piper runs on this machine (Linux, x86_64 or aarch64).
    pub supported: bool,
    pub installed: bool,
    /// Size of the program download.
    pub program_size: Option<u64>,
    pub player: Option<String>,
    /// Bytes used in the folder.
    pub used: u64,
    pub folder: String,
    pub voices: Vec<VoiceView>,
}

fn du(p: &Path) -> u64 {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => std::fs::read_dir(p)
            .map(|r| r.flatten().map(|e| du(&e.path())).sum())
            .unwrap_or(0),
        Ok(m) => m.len(),
        Err(_) => 0,
    }
}

pub fn status() -> Status {
    Status {
        supported: archive().is_some(),
        installed: installed(),
        program_size: archive().map(|a| a.size),
        player: player().map(String::from),
        used: du(&dir()),
        folder: dir().display().to_string(),
        voices: VOICES
            .iter()
            .map(|v| VoiceView {
                voice: *v,
                installed: voice_installed(v.id),
            })
            .collect(),
    }
}

// ---- downloads ----

/// Downloads `url` into `dest`, checking size and SHA-256 on the way; only a checked file gets the final name.
/// `progress(done, total)` is called as it goes.
pub async fn fetch(
    url: &str,
    size: u64,
    sha256: &str,
    dest: &Path,
    progress: &mut (dyn FnMut(u64, u64) + Send),
) -> Result<()> {
    if !url.starts_with("https://") || sha256.len() != 64 {
        return Err(Error::Command(format!("not a checked download: {url}")));
    }
    let client = reqwest::Client::builder()
        .user_agent(concat!("stillsuit/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(1800))
        .build()
        .map_err(|e| Error::Http {
            url: url.into(),
            message: e.to_string(),
        })?;
    let mut r = client.get(url).send().await.map_err(|e| Error::Http {
        url: url.into(),
        message: e.to_string(),
    })?;
    if !r.status().is_success() {
        return Err(Error::Http {
            url: url.into(),
            message: r.status().to_string(),
        });
    }
    let dir = dest.parent().expect("in a folder");
    std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    let part = dest.with_extension("part");
    let mut out = std::fs::File::create(&part).map_err(|e| Error::io(&part, e))?;
    let mut hash = Sha256::new();
    let mut done = 0u64;
    let result = async {
        while let Some(chunk) = r.chunk().await.map_err(|e| Error::Http {
            url: url.into(),
            message: e.to_string(),
        })? {
            done += chunk.len() as u64;
            if done > size {
                return Err(Error::Command(format!(
                    "{url} is larger than expected; stopped"
                )));
            }
            hash.update(&chunk);
            out.write_all(&chunk).map_err(|e| Error::io(&part, e))?;
            progress(done, size);
        }
        let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if done != size || got != sha256 {
            return Err(Error::Command(format!(
                "{url} does not match its recorded checksum; nothing was kept"
            )));
        }
        Ok(())
    }
    .await;
    drop(out);
    if let Err(e) = result {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    std::fs::rename(&part, dest).map_err(|e| Error::io(dest, e))
}

/// Unpacks Piper's archive into `dest`: files, folders, and links that stay in their own folder (the libraries'
/// version names); nothing that leaves `dest`.
pub fn unpack(archive: &Path, dest: &Path) -> Result<()> {
    let f = std::fs::File::open(archive).map_err(|e| Error::io(archive, e))?;
    std::fs::create_dir_all(dest).map_err(|e| Error::io(dest, e))?;
    let mut ar = tar::Archive::new(flate2::read::GzDecoder::new(f));
    for entry in ar.entries().map_err(|e| Error::io(dest, e))? {
        let mut entry = entry.map_err(|e| Error::io(dest, e))?;
        let t = entry.header().entry_type();
        if t.is_symlink() {
            let target = entry
                .link_name()
                .map_err(|e| Error::io(dest, e))?
                .unwrap_or_default()
                .into_owned();
            let plain = target.components().count() == 1
                && matches!(
                    target.components().next(),
                    Some(std::path::Component::Normal(_))
                );
            if !plain {
                continue;
            }
        } else if !t.is_file() && !t.is_dir() {
            continue;
        }
        entry.unpack_in(dest).map_err(|e| Error::io(dest, e))?; // refuses `..` and absolute paths
    }
    Ok(())
}

/// Downloads and unpacks Piper for this machine.
pub async fn install(progress: &mut (dyn FnMut(u64, u64) + Send)) -> Result<()> {
    let a = archive().ok_or_else(|| {
        Error::Command("Piper voices are for Linux (x86_64 or aarch64) for now".into())
    })?;
    let dir = dir();
    let tmp = dir.join(a.file);
    let url = format!(
        "https://github.com/rhasspy/piper/releases/download/{RELEASE}/{}",
        a.file
    );
    fetch(&url, a.size, a.sha256, &tmp, progress).await?;
    let fresh = dir.join("piper");
    if fresh.exists() {
        std::fs::remove_dir_all(&fresh).map_err(|e| Error::io(&fresh, e))?;
    }
    let r = unpack(&tmp, &dir);
    let _ = std::fs::remove_file(&tmp);
    r?;
    if !installed() {
        return Err(Error::Command(
            "the Piper archive did not contain the program".into(),
        ));
    }
    Ok(())
}

/// Downloads a voice of the list (model and its settings).
pub async fn install_voice(id: &str, progress: &mut (dyn FnMut(u64, u64) + Send)) -> Result<()> {
    let v = find_voice(id).ok_or_else(|| Error::Command(format!("no voice {id:?} in the list")))?;
    let onnx = voice_file(v.id);
    let json = onnx.with_extension("onnx.json");
    fetch(
        &format!("{HF}/{}/{}.onnx.json", v.path, v.id),
        v.json_size,
        v.json_sha256,
        &json,
        &mut |_, _| {},
    )
    .await?;
    if let Err(e) = fetch(
        &format!("{HF}/{}/{}.onnx", v.path, v.id),
        v.size,
        v.onnx_sha256,
        &onnx,
        progress,
    )
    .await
    {
        let _ = std::fs::remove_file(&json);
        return Err(e);
    }
    Ok(())
}

pub fn remove_voice(id: &str) -> Result<()> {
    let v = find_voice(id).ok_or_else(|| Error::Command(format!("no voice {id:?} in the list")))?;
    for p in [
        voice_file(v.id),
        voice_file(v.id).with_extension("onnx.json"),
    ] {
        if p.exists() {
            std::fs::remove_file(&p).map_err(|e| Error::io(&p, e))?;
        }
    }
    Ok(())
}

/// Removes Piper and every voice: the whole folder.
pub fn remove_all() -> Result<()> {
    let d = dir();
    if d.exists() {
        std::fs::remove_dir_all(&d).map_err(|e| Error::io(&d, e))?;
    }
    Ok(())
}

// ---- speaking ----

/// Piper's `length_scale` for a speed: 0 normal, +50 faster, -50 slower (-90..200).
pub fn length_scale(rate: Option<i32>) -> f32 {
    let r = rate.unwrap_or(0).clamp(-90, 200) as f32;
    1.0 / (1.0 + r / 100.0)
}

/// The voice to use: the one named, else the first installed one.
pub fn pick_voice(name: Option<&str>) -> Option<&'static Voice> {
    name.and_then(find_voice)
        .filter(|v| voice_installed(v.id))
        .or_else(|| VOICES.iter().find(|v| voice_installed(v.id)))
}

/// Writes speech to a WAV file.
pub fn synthesize(voice: &Voice, rate: Option<i32>, text: &str, wav: &Path) -> Result<()> {
    if !installed() {
        return Err(Error::Command(
            "Piper is not downloaded (Settings → Voice)".into(),
        ));
    }
    let prog = program();
    let mut child = crate::proc::command(&prog)
        .current_dir(prog.parent().expect("in a folder"))
        .arg("--model")
        .arg(voice_file(voice.id))
        .arg("--espeak_data")
        .arg(prog.parent().expect("in a folder").join("espeak-ng-data"))
        .args(["--length_scale", &length_scale(rate).to_string()])
        .arg("--output_file")
        .arg(wav)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Error::Command(format!("piper: {e}")))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(text.as_bytes());
    }
    let out = child
        .wait_with_output()
        .map_err(|e| Error::Command(e.to_string()))?;
    if !out.status.success() || !wav.is_file() {
        let err = String::from_utf8_lossy(&out.stderr);
        let last = err
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("no output");
        return Err(Error::Command(format!("piper failed: {last}")));
    }
    Ok(())
}

/// Speaks `text` with Piper and the system's player, and waits until it is done.
pub fn speak(voice: Option<&str>, rate: Option<i32>, text: &str) -> Result<()> {
    let v = pick_voice(voice)
        .ok_or_else(|| Error::Command("no Piper voice downloaded (Settings → Voice)".into()))?;
    let player = player()
        .ok_or_else(|| Error::Command("no audio player found (pw-play, paplay or aplay)".into()))?;
    let wav = dir().join(format!("say-{}.wav", std::process::id()));
    let r = synthesize(v, rate, text, &wav).and_then(|_| {
        let mut c = crate::proc::command(player);
        if player == "aplay" {
            c.arg("-q");
        }
        let out = c
            .arg(&wav)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| Error::Command(format!("{player}: {e}")))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(Error::Command(format!(
                "{player} failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            )))
        }
    });
    let _ = std::fs::remove_file(&wav);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_and_speed() {
        for v in VOICES {
            assert_eq!(v.onnx_sha256.len(), 64, "{}", v.id);
            assert_eq!(v.json_sha256.len(), 64, "{}", v.id);
            assert!(v.path.ends_with(v.quality) && v.id.contains(v.quality));
        }
        for a in ARCHIVES {
            assert_eq!(a.sha256.len(), 64, "{}", a.file);
        }
        assert_eq!(length_scale(None), 1.0);
        assert!(length_scale(Some(50)) < 1.0 && length_scale(Some(-50)) > 1.0);
        assert!(length_scale(Some(-1000)).is_finite());
    }

    #[tokio::test]
    async fn refuses_a_wrong_download() {
        let d = tempfile::tempdir().unwrap();
        let dest = d.path().join("x.onnx");
        let e = fetch(
            "http://example.com/x",
            1,
            &"0".repeat(64),
            &dest,
            &mut |_, _| {},
        )
        .await
        .unwrap_err();
        assert!(e.to_string().contains("not a checked download"));
        assert!(!dest.exists());
    }

    #[test]
    fn unpack_keeps_links_inside() {
        let d = tempfile::tempdir().unwrap();
        let tgz = d.path().join("a.tar.gz");
        {
            let f = std::fs::File::create(&tgz).unwrap();
            let mut b = tar::Builder::new(flate2::write::GzEncoder::new(
                f,
                flate2::Compression::fast(),
            ));
            let mut h = tar::Header::new_gnu();
            h.set_size(3);
            h.set_mode(0o755);
            h.set_cksum();
            b.append_data(&mut h, "piper/piper", &b"bin"[..]).unwrap();
            for (name, target) in [
                ("piper/libx.so", "libx.so.1"),
                ("piper/evil", "../../etc/passwd"),
                ("piper/abs", "/etc/passwd"),
            ] {
                let mut h = tar::Header::new_gnu();
                h.set_entry_type(tar::EntryType::Symlink);
                h.set_size(0);
                h.set_cksum();
                b.append_link(&mut h, name, target).unwrap();
            }
            b.into_inner().unwrap().finish().unwrap();
        }
        let out = d.path().join("out");
        unpack(&tgz, &out).unwrap();
        assert!(program_in(&out).is_file());
        assert!(
            std::fs::symlink_metadata(out.join("piper/libx.so")).is_ok(),
            "a link to a sibling stays"
        );
        assert!(
            std::fs::symlink_metadata(out.join("piper/evil")).is_err()
                && std::fs::symlink_metadata(out.join("piper/abs")).is_err()
        );
    }
}
