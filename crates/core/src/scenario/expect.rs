//! What a check expects of a value (`>= 3`, `== "done"`).

use serde_json::Value;

use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq)]
pub enum Expect {
    Num(&'static str, f64),
    Text(bool, String),
}

pub fn parse_expect(s: &str) -> Result<Expect> {
    let s = s.trim();
    for op in ["==", "!=", ">=", "<=", ">", "<"] {
        if let Some(rest) = s.strip_prefix(op) {
            let rest = rest.trim();
            return Ok(match rest.parse::<f64>() {
                Ok(n) => Expect::Num(op, n),
                Err(_) if op == "==" || op == "!=" => Expect::Text(op == "==", rest.trim_matches('"').to_string()),
                Err(_) => return Err(Error::Profile(format!("expect {s:?}: {op} needs a number"))),
            });
        }
    }
    Err(Error::Profile(format!("expect {s:?}: start with ==, !=, >=, <=, > or <")))
}

/// What a value starts with that could not be read, followed by why.
pub(super) const UNREAD: &str = "could not be read: ";

pub(super) fn unread(value: &Value) -> bool {
    value.as_str().is_some_and(|s| s.starts_with(UNREAD))
}

/// Whether a value is as expected. One that could not be read never is, not even for `!=`: nothing is known of it.
pub fn holds(expect: &Expect, value: &Value) -> bool {
    if unread(value) {
        return false;
    }
    match expect {
        Expect::Num(op, n) => {
            let Some(v) = value.as_f64().or_else(|| value.as_str().and_then(|s| s.parse().ok())) else {
                return *op == "!=";
            };
            match *op {
                "==" => v == *n,
                "!=" => v != *n,
                ">=" => v >= *n,
                "<=" => v <= *n,
                ">" => v > *n,
                "<" => v < *n,
                _ => false,
            }
        }
        Expect::Text(eq, t) => {
            let v = match value {
                Value::String(s) => s.clone(),
                Value::Null => String::new(),
                other => other.to_string(),
            };
            (v == *t) == *eq
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn expectations() {
        let e = |s: &str, v: Value| holds(&parse_expect(s).unwrap(), &v);
        assert!(e("== 0", json!(0)));
        assert!(e(">= 3", json!(4)));
        assert!(!e("< 3", json!(3)));
        assert!(!e("!= 2", json!(format!("{UNREAD}timed out"))), "nothing is known");
        assert!(!e("!= lost", json!(format!("{UNREAD}timed out"))));
        assert!(e("!= 2", json!("error: x")), "non-numbers are not equal to a number");
        assert!(!e(">= 1", json!(null)));
        assert!(e("== W5N8", json!("W5N8")));
        assert!(e("!= done", json!("running")));
        assert!(e("== 5", json!("5")), "numeric strings compare as numbers");
        assert!(parse_expect("> abc").is_err());
    }
}
