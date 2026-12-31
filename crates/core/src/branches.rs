//! The player's code branches: which there are, which one the world runs, and switching it. The same calls as the
//! official client's. A branch counts for all shards.
//! - `GET /api/user/branches` lists them; private servers send all their code along, which is dropped here.
//! - `POST /api/user/set-active-branch {activeName: "activeWorld", branch}` switches (at most 240 a day on the MMO).

use serde::Serialize;
use serde_json::{json, Value};

use crate::{session::Session, Error, Result};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CodeBranch {
    pub name: String,
    /// The world runs this one.
    pub active: bool,
}

/// The branches in an answer of `/api/user/branches`, by name.
fn parse(v: &Value) -> Result<Vec<CodeBranch>> {
    let list = v["list"].as_array().ok_or_else(|| Error::Api("unexpected /api/user/branches answer".into()))?;
    let mut all: Vec<CodeBranch> = list
        .iter()
        .filter_map(|b| Some(CodeBranch { name: b["branch"].as_str()?.to_string(), active: b["activeWorld"].as_bool().unwrap_or(false) }))
        .collect();
    all.sort_by_key(|b| b.name.to_lowercase());
    Ok(all)
}

pub async fn list(s: &Session) -> Result<Vec<CodeBranch>> {
    parse(&s.get("/api/user/branches").await?)
}

/// Lets the world run `branch` from the next tick on. An unknown branch is refused by the server.
pub async fn set_active(s: &Session, branch: &str) -> Result<()> {
    s.post("/api/user/set-active-branch", &json!({ "activeName": "activeWorld", "branch": branch })).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_list() {
        let v = json!({ "ok": 1, "list": [
            { "_id": "1", "branch": "main", "activeWorld": true, "activeSim": true, "modules": { "main": "x" } },
            { "_id": "2", "branch": "Dev", "activeWorld": false },
            { "_id": "3", "branch": "default", "modules": { "main": "" } },
            { "_id": "4" },
        ] });
        let b = |name: &str, active| CodeBranch { name: name.into(), active };
        assert_eq!(parse(&v).unwrap(), [b("default", false), b("Dev", false), b("main", true)]);
        assert!(parse(&json!({ "ok": 1 })).is_err());
    }
}
