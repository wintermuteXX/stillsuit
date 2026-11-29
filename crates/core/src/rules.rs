//! Voice rules: which events are spoken and how. One TOML file per profile (or a shared one):
//!
//! ```toml
//! quiet_hours = "23:00-07:00"      # optional; only `urgent` rules speak then
//!
//! [voice]
//! backend = "auto"                 # auto | speech-dispatcher | espeak | say | windows | none
//! voice = "de"                     # language or voice name, backend-specific
//!
//! [[rule]]
//! name = "attack"
//! event = "attack"                 # match the event kind, and/or
//! pattern = 'regex with (?P<named>groups)'   # match the event text (console line)
//! say = "Attack in {room} by {owner}"
//! say_many = "{count} attacks in {room}"     # used when repeats were merged
//! priority = 8                     # 0..10, higher is spoken first
//! merge = 10                       # seconds: same rule and room within this window become one message
//! cooldown = 60                    # seconds: after speaking, stay silent for this rule and room
//! urgent = true                    # speaks during quiet hours
//! ```

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::{events::Event, paths, Error, Result};

pub const DEFAULT_RULES: &str = include_str!("../../../rules/default.toml");

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoiceConfig {
    #[serde(default)]
    pub backend: Backend,
    #[serde(default)]
    pub voice: Option<String>,
    /// Speed, backend-specific (spd-say: -100..100, espeak: words per minute, say: words per minute).
    #[serde(default)]
    pub rate: Option<i32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Backend {
    #[default]
    Auto,
    SpeechDispatcher,
    Espeak,
    Say,
    Windows,
    None,
}

fn default_priority() -> u8 {
    5
}
fn default_merge() -> u64 {
    5
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub name: String,
    #[serde(default)]
    pub event: Option<String>,
    #[serde(default)]
    pub pattern: Option<String>,
    pub say: String,
    #[serde(default)]
    pub say_many: Option<String>,
    #[serde(default = "default_priority")]
    pub priority: u8,
    #[serde(default = "default_merge")]
    pub merge: u64,
    #[serde(default)]
    pub cooldown: u64,
    #[serde(default)]
    pub urgent: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleFile {
    #[serde(default)]
    pub quiet_hours: Option<String>,
    #[serde(default)]
    pub voice: VoiceConfig,
    #[serde(default, rename = "rule")]
    pub rules: Vec<Rule>,
}

impl RuleFile {
    pub fn parse(text: &str, origin: &Path) -> Result<Self> {
        toml::from_str(text).map_err(|e| Error::Config { path: origin.into(), message: e.to_string() })
    }
}

/// `rules/<profile>.toml` in the config folder, else `rules.toml`, else `None` (built-in defaults).
pub fn rules_path(profile: &str) -> Option<PathBuf> {
    let dir = paths::config_dir();
    [dir.join("rules").join(format!("{profile}.toml")), dir.join("rules.toml")].into_iter().find(|p| p.exists())
}

/// Loads the profile's rules, or the built-in defaults. Returns where they came from.
pub fn load(profile: &str) -> Result<(RuleFile, String)> {
    match rules_path(profile) {
        Some(p) => {
            let text = std::fs::read_to_string(&p).map_err(|e| Error::io(&p, e))?;
            Ok((RuleFile::parse(&text, &p)?, p.display().to_string()))
        }
        None => Ok((RuleFile::parse(DEFAULT_RULES, Path::new("rules/default.toml"))?, "built-in defaults".into())),
    }
}

/// "23:00-07:00" -> minutes after midnight (start, end).
pub fn parse_quiet_hours(s: &str) -> Option<(u16, u16)> {
    let (a, b) = s.split_once('-')?;
    let m = |t: &str| -> Option<u16> {
        let (h, m) = t.trim().split_once(':')?;
        let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);
        (h < 24 && m < 60).then_some(h * 60 + m)
    };
    Some((m(a)?, m(b)?))
}

fn in_quiet(quiet: (u16, u16), minute: u16) -> bool {
    let (start, end) = quiet;
    if start <= end {
        minute >= start && minute < end
    } else {
        minute >= start || minute < end // over midnight
    }
}

/// Replaces `{name}` with fields; unknown placeholders stay as they are.
pub fn render(template: &str, fields: &HashMap<String, String>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('}') {
            Some(end) if fields.contains_key(&after[..end]) => {
                out.push_str(&fields[&after[..end]]);
                rest = &after[end + 1..];
            }
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

struct Compiled {
    rule: Rule,
    pattern: Option<Regex>,
}

struct Pending {
    first: Instant,
    count: u32,
    fields: HashMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Utterance {
    pub rule: String,
    pub text: String,
    pub priority: u8,
    /// `None` when spoken, else why not (cooldown, quiet hours).
    pub suppressed: Option<String>,
}

pub struct Engine {
    rules: Vec<Compiled>,
    quiet: Option<(u16, u16)>,
    pending: HashMap<(usize, String), Pending>,
    last_spoken: HashMap<(usize, String), Instant>,
}

impl Engine {
    pub fn new(file: &RuleFile) -> Result<Self> {
        let quiet = match &file.quiet_hours {
            Some(q) => Some(parse_quiet_hours(q).ok_or_else(|| Error::Profile(format!("quiet_hours {q:?}: use \"HH:MM-HH:MM\"")))?),
            None => None,
        };
        let mut rules = Vec::new();
        for r in &file.rules {
            if r.event.is_none() && r.pattern.is_none() {
                return Err(Error::Profile(format!("rule {:?} needs `event` or `pattern`", r.name)));
            }
            let pattern = match &r.pattern {
                Some(p) => Some(Regex::new(p).map_err(|e| Error::Profile(format!("rule {:?}: {e}", r.name)))?),
                None => None,
            };
            rules.push(Compiled { rule: r.clone(), pattern });
        }
        Ok(Engine { rules, quiet, pending: HashMap::new(), last_spoken: HashMap::new() })
    }

    /// Records which rules an event matches. Every matching rule counts (one event can trigger several).
    pub fn feed(&mut self, ev: &Event, now: Instant) -> usize {
        let mut matched = 0;
        for (i, c) in self.rules.iter().enumerate() {
            if let Some(kind) = &c.rule.event {
                if kind != &ev.kind {
                    continue;
                }
            }
            let mut fields: HashMap<String, String> = ev.fields.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            fields.entry("text".into()).or_insert_with(|| ev.text.clone());
            if let Some(re) = &c.pattern {
                let Some(caps) = re.captures(&ev.text) else { continue };
                for name in re.capture_names().flatten() {
                    if let Some(m) = caps.name(name) {
                        fields.insert(name.to_string(), m.as_str().to_string());
                    }
                }
            }
            matched += 1;
            let key = (i, ev.room.clone().unwrap_or_default());
            let p = self.pending.entry(key).or_insert(Pending { first: now, count: 0, fields: HashMap::new() });
            p.count += 1;
            p.fields = fields;
        }
        matched
    }

    /// Messages whose merge window is over, highest priority first. `minute` is local minutes after midnight.
    pub fn due(&mut self, now: Instant, minute: u16) -> Vec<Utterance> {
        let ready: Vec<(usize, String)> = self
            .pending
            .iter()
            .filter(|((i, _), p)| now.duration_since(p.first) >= Duration::from_secs(self.rules[*i].rule.merge))
            .map(|(k, _)| k.clone())
            .collect();
        let mut out = Vec::new();
        for key in ready {
            let p = self.pending.remove(&key).expect("present");
            let rule = &self.rules[key.0].rule;
            let mut fields = p.fields;
            fields.insert("count".into(), p.count.to_string());
            let template = match (&rule.say_many, p.count) {
                (Some(many), n) if n > 1 => many.clone(),
                (None, n) if n > 1 => format!("{n} times: {}", rule.say),
                _ => rule.say.clone(),
            };
            let text = render(&template, &fields);
            let suppressed = if let Some(t) = self.last_spoken.get(&key).filter(|t| now.duration_since(**t) < Duration::from_secs(rule.cooldown)) {
                Some(format!("cooldown, {} s left", rule.cooldown.saturating_sub(now.duration_since(*t).as_secs())))
            } else if self.quiet.is_some_and(|q| in_quiet(q, minute)) && !rule.urgent {
                Some("quiet hours".into())
            } else {
                None
            };
            if suppressed.is_none() {
                self.last_spoken.insert(key, now);
            }
            out.push(Utterance { rule: rule.name.clone(), text, priority: rule.priority, suppressed });
        }
        out.sort_by_key(|u| std::cmp::Reverse(u.priority));
        out
    }
}

/// Local minutes after midnight, for quiet hours.
pub fn local_minute() -> u16 {
    use chrono::Timelike;
    let t = chrono::Local::now();
    (t.hour() * 60 + t.minute()) as u16
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{from_console_line, Event, Source};

    fn engine(toml: &str) -> Engine {
        Engine::new(&RuleFile::parse(toml, Path::new("t")).unwrap()).unwrap()
    }

    #[test]
    fn default_rules_load() {
        let f = RuleFile::parse(DEFAULT_RULES, Path::new("default")).unwrap();
        assert!(f.rules.len() >= 5);
        Engine::new(&f).unwrap();
    }

    #[test]
    fn merge_repeats() {
        let mut e = engine(
            r#"[[rule]]
name = "attack"
event = "attack"
say = "Attack in {room} by {owner}"
say_many = "{count} attacks in {room}"
merge = 10"#,
        );
        let t0 = Instant::now();
        let ev = Event::new(Source::Game, "attack", Some("W7N7"), "x").with("owner", "Invader");
        for s in 0..3 {
            assert_eq!(e.feed(&ev, t0 + Duration::from_secs(s)), 1);
        }
        assert!(e.due(t0 + Duration::from_secs(5), 600).is_empty(), "window still open");
        let out = e.due(t0 + Duration::from_secs(10), 600);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].text, "3 attacks in W7N7");
        // a single one uses `say`
        e.feed(&ev, t0 + Duration::from_secs(20));
        assert_eq!(e.due(t0 + Duration::from_secs(30), 600)[0].text, "Attack in W7N7 by Invader");
    }

    #[test]
    fn rooms_are_separate() {
        let mut e = engine("[[rule]]\nname='a'\nevent='attack'\nsay='{room}'\nmerge=0");
        let t0 = Instant::now();
        e.feed(&Event::new(Source::Game, "attack", Some("W1N1"), ""), t0);
        e.feed(&Event::new(Source::Game, "attack", Some("W2N2"), ""), t0);
        let mut texts: Vec<_> = e.due(t0, 0).into_iter().map(|u| u.text).collect();
        texts.sort();
        assert_eq!(texts, vec!["W1N1", "W2N2"]);
    }

    #[test]
    fn cooldown_and_quiet_hours() {
        let mut e = engine(
            r#"quiet_hours = "23:00-07:00"
[[rule]]
name = "err"
event = "error"
say = "error"
merge = 0
cooldown = 60
[[rule]]
name = "nuke"
event = "nuke"
say = "nuke"
merge = 0
urgent = true
priority = 10"#,
        );
        let t0 = Instant::now();
        let err = Event::new(Source::Console, "error", None, "boom");
        e.feed(&err, t0);
        assert_eq!(e.due(t0, 12 * 60)[0].suppressed, None);
        e.feed(&err, t0 + Duration::from_secs(30));
        assert!(e.due(t0 + Duration::from_secs(30), 12 * 60)[0].suppressed.as_deref().unwrap().starts_with("cooldown"));
        e.feed(&err, t0 + Duration::from_secs(120));
        e.feed(&Event::new(Source::Game, "nuke", Some("W1N1"), ""), t0 + Duration::from_secs(120));
        let out = e.due(t0 + Duration::from_secs(120), 2 * 60); // 02:00
        assert_eq!(out[0].rule, "nuke", "priority first");
        assert_eq!(out[0].suppressed, None, "urgent speaks at night");
        assert_eq!(out[1].suppressed.as_deref(), Some("quiet hours"));
    }

    #[test]
    fn regex_captures() {
        let mut e = engine(
            r#"[[rule]]
name = "spawned"
pattern = 'spawned (?P<role>\w+) in (?P<room>W\d+N\d+)'
say = "new {role} in {room}"
merge = 0"#,
        );
        let t0 = Instant::now();
        assert_eq!(e.feed(&from_console_line("log", "tick 5: spawned hauler in W3N3"), t0), 1);
        assert_eq!(e.feed(&from_console_line("log", "nothing here"), t0), 0);
        assert_eq!(e.due(t0, 0)[0].text, "new hauler in W3N3");
    }

    #[test]
    fn bad_rules_are_errors() {
        let f = RuleFile::parse("[[rule]]\nname='x'\nsay='y'", Path::new("t")).unwrap();
        assert!(Engine::new(&f).is_err(), "no event and no pattern");
        let f = RuleFile::parse("[[rule]]\nname='x'\npattern='('\nsay='y'", Path::new("t")).unwrap();
        assert!(Engine::new(&f).is_err(), "bad regex");
        assert!(RuleFile::parse("[[rule]]\nname='x'\nsay='y'\ntypo=1", Path::new("t")).is_err());
        let f = RuleFile { quiet_hours: Some("late".into()), ..Default::default() };
        assert!(Engine::new(&f).is_err());
    }

    #[test]
    fn quiet_hours_parse() {
        assert_eq!(parse_quiet_hours("23:00-07:30"), Some((1380, 450)));
        assert!(in_quiet((1380, 450), 0));
        assert!(!in_quiet((1380, 450), 12 * 60));
        assert!(in_quiet((60, 120), 90));
        assert_eq!(parse_quiet_hours("25:00-01:00"), None);
    }

    #[test]
    fn render_placeholders() {
        let f: HashMap<String, String> = [("room".to_string(), "W1N1".to_string())].into();
        assert_eq!(render("in {room} {unknown} {", &f), "in W1N1 {unknown} {");
    }
}
