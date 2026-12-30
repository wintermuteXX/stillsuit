//! Files STILLSUIT keeps: written whole or not at all, and a damaged one is put aside instead of overwritten.

use std::path::{Path, PathBuf};

use serde::{de::DeserializeOwned, Serialize};

use crate::{Error, Result};

/// Writes a file: next to it first, then renamed, so a crash or a full disk never leaves half a file. Makes the folder
/// if needed. A link (settings kept in a dotfiles folder) stays one: the file it points at is written.
pub fn write(path: &Path, text: &str) -> Result<()> {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    }
    let tmp = beside(&path, &format!("{}.tmp", std::process::id()));
    let done = std::fs::write(&tmp, text)
        .and_then(|_| match std::fs::metadata(&path) {
            Ok(m) => std::fs::set_permissions(&tmp, m.permissions()),
            Err(_) => Ok(()),
        })
        .and_then(|_| std::fs::rename(&tmp, &path));
    done.map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        Error::io(&path, e)
    })
}

pub fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    write(path, &serde_json::to_string(value).expect("serialisable"))
}

pub fn write_json_pretty(path: &Path, value: &impl Serialize) -> Result<()> {
    write(path, &serde_json::to_string_pretty(value).expect("serialisable"))
}

/// Reads a file STILLSUIT writes itself; what is not there is empty. One that cannot be read is renamed to
/// `<name>.damaged-<time>` and logged, so that the next save does not wipe out what may still be saved from it.
pub fn read_json<T: DeserializeOwned + Default>(path: &Path) -> T {
    let why = match std::fs::read(path) {
        Ok(b) => match serde_json::from_slice(&b) {
            Ok(v) => return v,
            Err(e) => e.to_string(),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return T::default(),
        Err(e) => e.to_string(),
    };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let aside = beside(path, &format!("damaged-{now}"));
    let kept = match std::fs::rename(path, &aside) {
        Ok(()) => format!("kept as {}", aside.display()),
        Err(e) => format!("could not be put aside: {e}"),
    };
    crate::diag::log("error", &format!("{} is damaged ({why}); {kept}", path.display()));
    T::default()
}

fn beside(path: &Path, end: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(end);
    path.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    type Map = BTreeMap<String, u32>;

    #[test]
    fn a_damaged_file_is_kept_aside() {
        let data = tempfile::tempdir().unwrap();
        let _env = crate::paths::TEST_ENV.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("STILLSUIT_DATA_DIR", data.path());
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("new/x.json");
        assert_eq!(read_json::<Map>(&p), Map::new());
        write_json(&p, &Map::from([("a".into(), 1)])).unwrap();
        assert_eq!(read_json::<Map>(&p)["a"], 1);
        std::fs::write(&p, "{\"a\": 1, \"b\"").unwrap();
        assert_eq!(read_json::<Map>(&p), Map::new());
        write_json(&p, &Map::from([("c".into(), 3)])).unwrap();
        let mut files: Vec<_> = std::fs::read_dir(p.parent().unwrap()).unwrap().map(|e| e.unwrap().path()).collect();
        files.sort();
        assert_eq!(files.len(), 2, "no temporary file left: {files:?}");
        assert_eq!(std::fs::read_to_string(&files[1]).unwrap(), "{\"a\": 1, \"b\"");
        std::env::remove_var("STILLSUIT_DATA_DIR");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_stays_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let (real, link) = (dir.path().join("real.toml"), dir.path().join("link.toml"));
        std::fs::write(&real, "old").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        write(&link, "new").unwrap();
        assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "new");
    }
}
