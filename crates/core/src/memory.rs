//! A player's Memory and memory segments through the server API (needs a login).
//! - Read: `GET /api/user/memory?path=a.b` answers `gz:<base64 of gzip(JSON)>`, nothing for a missing key, or the text
//!   "Incorrect memory path" when a key on the way is missing (`a` for `a.b`; checked on a private server). Both read
//!   as `Null`.
//! - Write: `POST /api/user/memory {path, value}` runs `Memory['a']['b'] = value` in the player's next tick; without a
//!   value it deletes the path. Without a path it replaces all of Memory, which STILLSUIT never sends.
//! - Segments: `GET/POST /api/user/memory-segment` with `segment` 0..=99, text up to 100 KB.

use std::io::Read;

use base64::Engine;
use serde_json::{json, Value};

use crate::{session::Session, Error, Result};

pub const SEGMENT_MAX: usize = 100 * 1024;

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// A path the API can address: dot-separated keys, none empty. Keys with dots cannot be written one by one.
pub fn valid_path(path: &str) -> bool {
    !path.is_empty() && path.len() <= 1000 && path.split('.').all(|k| !k.is_empty())
}

/// The answer of `GET /api/user/memory` to a value (`Null` for a missing path).
pub fn decode(data: &Value) -> Result<Value> {
    let Some(text) = data.as_str() else { return Ok(Value::Null) };
    if text == "Incorrect memory path" {
        return Ok(Value::Null);
    }
    let Some(b64) = text.strip_prefix("gz:") else {
        return Err(Error::Api(if text.is_empty() { "empty answer".into() } else { text.to_string() }));
    };
    let gz = base64::engine::general_purpose::STANDARD.decode(b64).map_err(|e| Error::Api(format!("memory: {e}")))?;
    let mut json = String::new();
    flate2::read::GzDecoder::new(&gz[..]).read_to_string(&mut json).map_err(|e| Error::Api(format!("memory: {e}")))?;
    serde_json::from_str(&json).map_err(|e| Error::Api(format!("memory: {e}")))
}

fn shard_param(s: &Session) -> String {
    s.shard.as_deref().map(|sh| format!("&shard={}", encode(sh))).unwrap_or_default()
}

/// Memory at `path` (all of it for an empty path).
pub async fn read(s: &Session, path: &str) -> Result<Value> {
    let v = s.get(&format!("/api/user/memory?path={}{}", encode(path), shard_param(s))).await?;
    decode(&v["data"])
}

/// `value` wrapped in objects for `keys`: `["a", "b"]`, 1 → `{"a": {"b": 1}}`.
pub fn nest(keys: &[&str], value: &Value) -> Value {
    keys.iter().rev().fold(value.clone(), |v, k| json!({ *k: v }))
}

/// Sets `path` to `value`, or deletes it (`None`). Takes effect in the player's next tick.
///
/// The server runs `Memory['a']['b'] = value` in the player's tick, hidden; when `a` is missing that throws and
/// nothing is written, without an error for us. So for a new branch STILLSUIT writes at its first missing key the
/// rest nested (`Memory['a'] = {"b": value}`), which touches nothing that exists.
pub async fn write(s: &Session, path: &str, value: Option<&Value>) -> Result<()> {
    if !valid_path(path) {
        return Err(Error::Profile(format!("not a memory path STILLSUIT writes: {path:?}")));
    }
    let mut target = path.to_string();
    let mut body_value = value.cloned();
    if let Some(v) = value {
        if serde_json::to_string(v).map(|t| t.len()).unwrap_or(0) > 1024 * 1024 {
            return Err(Error::Profile("a value can have at most 1 MB".into()));
        }
        let keys: Vec<&str> = path.split('.').collect();
        for i in 1..keys.len() {
            let parent = keys[..i].join(".");
            match read(s, &parent).await? {
                Value::Null => {
                    target = parent;
                    body_value = Some(nest(&keys[i..], v));
                    break;
                }
                Value::Object(_) | Value::Array(_) => {}
                _ => return Err(Error::Profile(format!("{parent} is not an object, so it cannot hold {path}"))),
            }
        }
    }
    let mut body = json!({ "path": target });
    if let Some(v) = body_value {
        body["value"] = v;
    }
    if let Some(sh) = &s.shard {
        body["shard"] = json!(sh);
    }
    s.post("/api/user/memory", &body).await.map(|_| ())
}

pub async fn segment_read(s: &Session, segment: u8) -> Result<Option<String>> {
    if segment > 99 {
        return Err(Error::Profile("segments are 0 to 99".into()));
    }
    let v = s.get(&format!("/api/user/memory-segment?segment={segment}{}", shard_param(s))).await?;
    Ok(v["data"].as_str().map(String::from))
}

pub async fn segment_write(s: &Session, segment: u8, data: &str) -> Result<()> {
    if segment > 99 {
        return Err(Error::Profile("segments are 0 to 99".into()));
    }
    if data.len() > SEGMENT_MAX {
        return Err(Error::Profile(format!("a segment holds at most {} KB", SEGMENT_MAX / 1024)));
    }
    let mut body = json!({ "segment": segment, "data": data });
    if let Some(sh) = &s.shard {
        body["shard"] = json!(sh);
    }
    s.post("/api/user/memory-segment", &body).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn decodes_the_api_answer() {
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(br#"{"creeps":{"a":{"role":"harvester"}}}"#).unwrap();
        let data = format!("gz:{}", base64::engine::general_purpose::STANDARD.encode(gz.finish().unwrap()));
        assert_eq!(decode(&json!(data)).unwrap()["creeps"]["a"]["role"], "harvester");
        assert_eq!(decode(&Value::Null).unwrap(), Value::Null, "missing path");
        assert_eq!(decode(&json!("Incorrect memory path")).unwrap(), Value::Null, "a key on the way is missing");
        assert!(decode(&json!("something else")).unwrap_err().to_string().contains("something else"));
    }

    #[test]
    fn nests_the_rest_of_a_new_branch() {
        assert_eq!(nest(&["b", "c"], &json!(1)), json!({"b": {"c": 1}}));
        assert_eq!(nest(&[], &json!([1])), json!([1]));
    }

    #[test]
    fn paths() {
        assert!(valid_path("creeps.Harvester1"));
        assert!(!valid_path(""), "no path would replace all of Memory");
        assert!(!valid_path("a..b"));
        assert_eq!(encode("a b/ü"), "a%20b%2F%C3%BC");
    }
}
