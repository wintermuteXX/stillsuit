//! Signed-in sessions, kept per profile so the server does not see a login every poll, and when they are out of date.

use std::{collections::HashMap, sync::Arc};

use stillsuit_core::{
    profile::{Auth, Kind, Profile, Profiles},
    secrets::{self, SecretStore},
    session::Session,
};
use tokio::sync::Mutex;

use crate::{err, CmdResult};

/// What a login rests on: the server, the player and the stored secret. When any of it changes, sessions and
/// connections made before are the old player's, or on the old server.
#[derive(Clone, PartialEq, Debug)]
pub struct LoginOf {
    kind: Kind,
    url: String,
    shard: Option<String>,
    auth: Auth,
    username: Option<String>,
    secret: u64,
}

impl LoginOf {
    pub fn new(name: &str, p: &Profile) -> Self {
        LoginOf { kind: p.kind, url: p.url.clone(), shard: p.shard.clone(), auth: p.auth, username: p.username.clone(), secret: secrets::changes(name) }
    }
}

/// What became of a profile something runs for.
#[derive(Debug, PartialEq)]
pub enum Since {
    Same,
    Changed,
    Gone,
}

/// Whether the profile `name` still is what it was when `then` was made. Unreadable profiles count as unchanged.
pub fn since(name: &str, then: &LoginOf) -> Since {
    let Ok(all) = Profiles::load() else { return Since::Same };
    match all.profiles.get(name) {
        None => Since::Gone,
        Some(p) if LoginOf::new(name, p) == *then => Since::Same,
        Some(_) => Since::Changed,
    }
}

#[derive(Default)]
pub struct Sessions(Mutex<HashMap<String, (LoginOf, Arc<Session>)>>);

impl Sessions {
    /// The profile's session: the one kept, unless the profile or its login changed since or `fresh` asks for a new one.
    pub async fn get(&self, name: &str, p: &Profile, fresh: bool, secrets: &dyn SecretStore) -> CmdResult<Arc<Session>> {
        let mut kept = self.0.lock().await;
        // Before signing in: a login changed meanwhile makes this one out of date.
        let login = LoginOf::new(name, p);
        if !fresh {
            if let Some((_, s)) = kept.get(name).filter(|(l, _)| *l == login) {
                return Ok(s.clone());
            }
        }
        kept.remove(name);
        let s = Arc::new(Session::open(name, p, secrets).await.map_err(err)?);
        kept.insert(name.to_string(), (login, s.clone()));
        Ok(s)
    }

    pub async fn forget(&self, name: &str) {
        self.0.lock().await.remove(name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stillsuit_core::secrets::{profile_key, MemoryStore};

    fn mmo(url: &str) -> Profile {
        Profile { kind: Kind::Mmo, url: url.into(), shard: Some("shard3".into()), auth: Auth::Token, ..Profile::local_default() }
    }

    #[tokio::test]
    async fn a_changed_profile_gets_a_new_session() {
        let (all, store) = (Sessions::default(), MemoryStore::default());
        store.set(&profile_key("p", "token"), "t1").unwrap();
        let p = mmo("https://one.example");
        let first = all.get("p", &p, false, &store).await.unwrap();
        assert!(Arc::ptr_eq(&first, &all.get("p", &p, false, &store).await.unwrap()), "kept");
        // Colours are no part of a login.
        let coloured = Profile { shard_colors: [("shard3".to_string(), "#5aa9e6".to_string())].into(), ..p.clone() };
        assert!(Arc::ptr_eq(&first, &all.get("p", &coloured, false, &store).await.unwrap()));

        let moved = mmo("https://two.example");
        let second = all.get("p", &moved, false, &store).await.unwrap();
        assert_eq!(second.api.base(), "https://two.example");
        let shard = Profile { shard: Some("shard1".into()), ..moved.clone() };
        assert_eq!(all.get("p", &shard, false, &store).await.unwrap().shard.as_deref(), Some("shard1"));

        // Logged out: no going on with the session of before.
        store.delete(&profile_key("p", "token")).unwrap();
        assert!(all.get("p", &moved, false, &store).await.is_err());
        assert!(all.get("p", &shard, false, &store).await.is_err(), "the older one is not kept either");
    }
}
