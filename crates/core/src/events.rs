//! The event bus format: everything that can be spoken or shown comes in as an [`Event`].
//!
//! Sources: console lines (any bot), optional structured events (bots that opt in print
//! `@stillsuit {"type": "...", ...}`), game events from the room watcher, and server reachability.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;

/// Prefix of a structured event line in the console.
pub const STRUCTURED_PREFIX: &str = "@stillsuit ";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Console,
    Bot,
    Game,
    Server,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Event {
    pub source: Source,
    /// `log`, `error`, `result` for console lines; `attack`, `nuke`, `rcl`, `room-lost`, `room-gained` from the
    /// game; `server-down`, `server-up`; any `type` a bot sends.
    pub kind: String,
    pub room: Option<String>,
    /// The line or a short human summary; regex rules match against it.
    pub text: String,
    /// Values for `{placeholders}` in rules.
    pub fields: BTreeMap<String, String>,
}

impl Event {
    pub fn new(source: Source, kind: &str, room: Option<&str>, text: impl Into<String>) -> Self {
        let mut fields = BTreeMap::new();
        if let Some(r) = room {
            fields.insert("room".into(), r.to_string());
        }
        Event { source, kind: kind.into(), room: room.map(String::from), text: text.into(), fields }
    }

    pub fn with(mut self, key: &str, value: impl ToString) -> Self {
        self.fields.insert(key.into(), value.to_string());
        self
    }
}

fn value_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// A console line, or the structured event it carries.
pub fn from_console_line(kind: &str, line: &str) -> Event {
    if let Some(json) = line.trim_start().strip_prefix(STRUCTURED_PREFIX) {
        if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(json) {
            if let Some(t) = map.get("type").and_then(Value::as_str) {
                let room = map.get("room").and_then(Value::as_str);
                let mut ev = Event::new(Source::Bot, t, room, json.to_string());
                for (k, v) in &map {
                    ev.fields.insert(k.clone(), value_text(v));
                }
                return ev;
            }
        }
    }
    Event::new(Source::Console, kind, None, line.to_string()).with("line", line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_line() {
        let e = from_console_line("log", "spawned harvester");
        assert_eq!(e.source, Source::Console);
        assert_eq!(e.kind, "log");
        assert_eq!(e.fields["line"], "spawned harvester");
    }

    #[test]
    fn structured_line() {
        let e = from_console_line("log", r#"@stillsuit {"type":"attack","room":"W7N7","hostiles":3,"owner":"Invader"}"#);
        assert_eq!(e.source, Source::Bot);
        assert_eq!(e.kind, "attack");
        assert_eq!(e.room.as_deref(), Some("W7N7"));
        assert_eq!(e.fields["hostiles"], "3");
        assert_eq!(e.fields["owner"], "Invader");
    }

    #[test]
    fn broken_structured_line_stays_a_log_line() {
        let e = from_console_line("log", "@stillsuit {not json");
        assert_eq!(e.source, Source::Console);
        let e = from_console_line("log", r#"@stillsuit {"no_type":1}"#);
        assert_eq!(e.kind, "log");
    }
}
