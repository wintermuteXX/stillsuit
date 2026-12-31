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

pub(crate) fn encode(s: &str) -> String {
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

// ---- where an object's memory is ----

/// Object kinds that can have memory, in the order Settings shows them.
pub const KINDS: [&str; 6] = ["creep", "powerCreep", "spawn", "flag", "room", "structure"];

/// Where the game itself keeps an object's memory (`creep.memory` is `Memory.creeps[name]`, …). Other structures
/// have none of their own.
pub fn game_path(kind: &str) -> Option<&'static str> {
    match kind {
        "creep" => Some("creeps.{name}"),
        "powerCreep" => Some("powerCreeps.{name}"),
        "spawn" => Some("spawns.{name}"),
        "flag" => Some("flags.{name}"),
        "room" => Some("rooms.{room}"),
        _ => None,
    }
}

/// The memory kind of a room object's type.
pub fn kind_of(object_type: &str) -> &'static str {
    match object_type {
        "creep" => "creep",
        "powerCreep" => "powerCreep",
        "spawn" => "spawn",
        "flag" => "flag",
        _ => "structure",
    }
}

/// A template like `creeps.{name}`: dot-separated keys, placeholders `{name}`, `{id}`, `{room}`, `{type}`.
pub fn valid_template(t: &str) -> bool {
    let t = t.trim();
    !t.is_empty()
        && t.len() <= 200
        && t.split('.').all(|k| !k.is_empty())
        && t.chars().all(|c| !c.is_control() && c != ' ')
        && t.matches('{').count() == t.matches('}').count()
}

/// The path templates for a kind and where they come from: the profile's setting (several separated by commas;
/// "-" for none), else what the bot declared, else the game's place.
pub fn templates(kind: &str, setting: Option<&str>, bot: Option<&str>) -> (Vec<String>, &'static str) {
    let split = |s: &str| s.split(',').map(str::trim).filter(|t| valid_template(t)).map(String::from).collect::<Vec<_>>();
    match (setting.map(str::trim).filter(|s| !s.is_empty()), bot.map(str::trim).filter(|s| !s.is_empty())) {
        (Some("-"), _) => (vec![], "setting"),
        (Some(s), _) => (split(s), "setting"),
        (None, Some(b)) => (split(b), "bot"),
        (None, None) => (game_path(kind).map(|p| vec![p.to_string()]).unwrap_or_default(), "game"),
    }
}

/// A template filled in; none when a placeholder has no value or a value would split the path (a dot).
pub fn fill(template: &str, vars: &std::collections::BTreeMap<String, String>) -> Option<String> {
    let mut out = String::new();
    let mut rest = template;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let j = rest[i..].find('}')? + i;
        let v = vars.get(&rest[i + 1..j]).filter(|v| !v.is_empty() && !v.contains('.'))?;
        out.push_str(v);
        rest = &rest[j + 1..];
    }
    out.push_str(rest);
    valid_path(&out).then_some(out)
}

/// Paths a bot declares with `@stillsuit {"type": "memory", "creep": "c.{name}", …}` (kind → templates).
pub fn declared_paths(ev: &crate::events::Event) -> std::collections::BTreeMap<String, String> {
    if ev.kind != "memory" {
        return Default::default();
    }
    KINDS
        .iter()
        .filter_map(|k| ev.fields.get(*k).filter(|v| v.split(',').all(|t| valid_template(t.trim()))).map(|v| (k.to_string(), v.clone())))
        .collect()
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

    #[test]
    fn object_paths() {
        let vars: std::collections::BTreeMap<String, String> =
            [("name", "Harvester1"), ("id", "5f3a"), ("room", "W1N1"), ("type", "creep")].map(|(k, v)| (k.to_string(), v.to_string())).into();
        assert_eq!(templates("creep", None, None), (vec!["creeps.{name}".to_string()], "game"));
        assert_eq!(templates("structure", None, None).0, Vec::<String>::new());
        assert_eq!(templates("creep", None, Some("c.{name}")), (vec!["c.{name}".to_string()], "bot"));
        assert_eq!(templates("creep", Some("creeps.{name}, roles.{id}"), Some("c.{name}")).0, ["creeps.{name}", "roles.{id}"]);
        assert_eq!(templates("creep", Some("-"), None), (vec![], "setting"));
        assert_eq!(fill("creeps.{name}", &vars).as_deref(), Some("creeps.Harvester1"));
        assert_eq!(fill("rooms.{room}.structures.{id}", &vars).as_deref(), Some("rooms.W1N1.structures.5f3a"));
        assert_eq!(fill("creeps.{nope}", &vars), None);
        let mut dotted = vars.clone();
        dotted.insert("name".into(), "a.b".into());
        assert_eq!(fill("creeps.{name}", &dotted), None, "a dot would split the path");
        assert!(!valid_template("creeps..{name}") && !valid_template("a {b}") && !valid_template("x.{y"));
        assert_eq!(kind_of("tower"), "structure");

        let ev = crate::events::Event {
            source: crate::events::Source::Bot,
            kind: "memory".into(),
            room: None,
            text: String::new(),
            fields: [("creep", "c.{name}"), ("structure", "s.{id}"), ("flag", "bad path")].map(|(k, v)| (k.to_string(), v.to_string())).into(),
        };
        let d = declared_paths(&ev);
        assert_eq!(d.get("creep").map(String::as_str), Some("c.{name}"));
        assert!(!d.contains_key("flag"));
    }
}
