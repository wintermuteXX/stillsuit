//! Helpers for setting up profiles from the app: check a login before storing it, and create a player
//! account on a private server with screepsmod-auth.

use serde_json::json;

use crate::{
    api::Api,
    profile::{Auth, Profile},
    secrets::{self, SecretStore},
    Error, Result,
};

/// Checks a password or token against the server; returns the username it belongs to.
pub async fn verify_login(p: &Profile, secret: &str) -> Result<String> {
    let api = Api::new(&p.url);
    match p.auth {
        Auth::Password => {
            let user = p.username.clone().ok_or_else(|| Error::Profile("password login needs a username".into()))?;
            api.signin(&user, secret).await?;
            Ok(user)
        }
        Auth::Token => api.whoami(secret).await,
        Auth::None => Err(Error::Profile("this profile has no login".into())),
    }
}

/// Verifies, then stores the secret in the keychain (removing a stale one of the other kind).
pub async fn login(name: &str, p: &Profile, secret: &str, secrets: &dyn SecretStore) -> Result<String> {
    let user = verify_login(p, secret).await?;
    let (keep, drop) = match p.auth {
        Auth::Token => ("token", "password"),
        _ => ("password", "token"),
    };
    secrets.set(&secrets::profile_key(name, keep), secret)?;
    secrets.delete(&secrets::profile_key(name, drop))?;
    Ok(user)
}

pub fn logout(name: &str, secrets: &dyn SecretStore) -> Result<()> {
    for what in ["password", "token"] {
        secrets.delete(&secrets::profile_key(name, what))?;
    }
    Ok(())
}

/// Whether a secret is stored for the profile.
pub fn has_login(name: &str, p: &Profile, secrets: &dyn SecretStore) -> bool {
    let what = match p.auth {
        Auth::Token => "token",
        Auth::Password => "password",
        Auth::None => return false,
    };
    secrets.get(&secrets::profile_key(name, what)).ok().flatten().is_some()
}

pub fn valid_username(u: &str) -> bool {
    (3..=20).contains(&u.len()) && u.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Creates a player account on a private server that runs screepsmod-auth.
pub async fn register_account(url: &str, username: &str, password: &str) -> Result<()> {
    if !valid_username(username) {
        return Err(Error::Profile("username: 3–20 letters, digits, - or _".into()));
    }
    if password.len() < 8 {
        return Err(Error::Profile("password: at least 8 characters".into()));
    }
    let api = Api::new(url);
    let v = api.version().await?;
    if !v.features.iter().any(|f| f == "screepsmod-auth") {
        return Err(Error::Api("this server has no screepsmod-auth; accounts come from Steam there".into()));
    }
    // No e-mail: a local test account needs none.
    api.post_public("/api/register/submit", &json!({ "username": username, "password": password })).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::MemoryStore;

    #[test]
    fn usernames() {
        assert!(valid_username("stillsuit-test"));
        assert!(!valid_username("ab"));
        assert!(!valid_username("with space"));
    }

    #[test]
    fn logout_and_has_login() {
        let s = MemoryStore::default();
        let mut p = Profile::local_default();
        p.auth = Auth::Password;
        p.username = Some("u".into());
        assert!(!has_login("x", &p, &s));
        s.set(&secrets::profile_key("x", "password"), "pw").unwrap();
        assert!(has_login("x", &p, &s));
        logout("x", &s).unwrap();
        assert!(!has_login("x", &p, &s));
    }

    #[tokio::test]
    async fn register_checks_input_first() {
        assert!(register_account("http://127.0.0.1:1", "a", "longenough").await.unwrap_err().to_string().contains("username"));
        assert!(register_account("http://127.0.0.1:1", "valid_name", "short").await.unwrap_err().to_string().contains("password"));
    }
}
