//! What is kept secret: an agent's variable marked secret, a token for a
//! forge, a server's private key, a webhook secret or the MCP key. Each is
//! stored in `~/.u0/secrets.json` (mode `0600`, written atomically). A value
//! may instead be a 1Password reference (`op://vault/item/field`), which the
//! `op` CLI reads each time it is used. Tests keep secrets in memory
//! (`memory`), so no test touches your home folder.

use std::{collections::BTreeMap, path::Path};

/// Account name for a project secret environment variable `name`.
pub fn ref_account(name: &str) -> String {
    format!("ref/{name}")
}

/// Where an agent's variable `name` is kept.
pub fn env_account(agent: &str, name: &str) -> String {
    format!("env/{agent}/{name}")
}

/// The secret kept as `account`; none where nothing is.
pub fn get(account: &str) -> Result<Option<String>, String> {
    store::get(account)
}

/// The accounts something is kept as.
pub fn kept() -> Vec<String> {
    store::accounts()
}

/// Keep `value` as `account`, or, with none, keep nothing there.
pub fn set(account: &str, value: Option<&str>) -> Result<(), String> {
    match value {
        Some(v) => store::set(account, v),
        None => store::remove(account),
    }
}

/// `value` as it is used: a 1Password reference read, anything else as it
/// is.
pub fn resolve(value: String) -> Result<String, String> {
    if !value.starts_with("op://") {
        return Ok(value);
    }
    let op = which::which("op").map_err(|_| "1Password's op CLI is not installed")?;
    crate::git::yours(Path::new("/"), &op.to_string_lossy(), &["read", &value])
}

/// The variables an agent starts with, by name: those written in the
/// settings as they are (`Some`), those kept secret (`None`) read from
/// `secrets.json`.
pub fn env(
    agent: &str,
    vars: &BTreeMap<String, Option<String>>,
) -> Result<Vec<(String, String)>, String> {
    vars.iter()
        .map(|(name, value)| {
            let value = match value {
                Some(v) => v.clone(),
                None => get(&env_account(agent, name))?
                    .ok_or_else(|| format!("{name} is not saved: set it again"))?,
            };
            Ok((name.clone(), resolve(value)?))
        })
        .collect()
}

/// Resolve environment variables for `dir` from `prefs_of(dir).env`.
pub fn project_env(
    settings: &crate::settings::Settings,
    dir: Option<&Path>,
) -> Vec<(String, String)> {
    let mut out = BTreeMap::new();
    if let Some(d) = dir
        && let Some(prefs) = settings.prefs_of(d)
    {
        for (k, v) in &prefs.env {
            if let Some(sec_name) = v.strip_prefix("secret:") {
                if let Ok(Some(val)) = get(&ref_account(sec_name)) {
                    out.insert(k.clone(), val);
                }
            } else if v.starts_with("op://") {
                if let Ok(val) = resolve(v.clone()) {
                    out.insert(k.clone(), val);
                }
            } else {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    out.into_iter().collect()
}

// A test, this crate's or the desk's (the feature `test`), keeps secrets in
// memory so tests never touch `~/.u0/secrets.json`.
#[cfg(not(any(test, feature = "test")))]
use file as store;
#[cfg(any(test, feature = "test"))]
use memory as store;

/// What a test keeps in place of `secrets.json`.
#[cfg(any(test, feature = "test"))]
mod memory {
    use std::{collections::BTreeMap, sync::Mutex};

    static KEPT: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

    fn kept() -> std::sync::MutexGuard<'static, BTreeMap<String, String>> {
        KEPT.lock().expect("secrets")
    }

    #[expect(clippy::unnecessary_wraps, reason = "matches file store signature")]
    pub fn get(account: &str) -> Result<Option<String>, String> {
        Ok(kept().get(account).cloned())
    }

    #[expect(clippy::unnecessary_wraps, reason = "matches file store signature")]
    pub fn set(account: &str, value: &str) -> Result<(), String> {
        kept().insert(account.into(), value.into());
        Ok(())
    }

    #[expect(clippy::unnecessary_wraps, reason = "matches file store signature")]
    pub fn remove(account: &str) -> Result<(), String> {
        kept().remove(account);
        Ok(())
    }

    pub fn accounts() -> Vec<String> {
        kept().keys().cloned().collect()
    }
}

/// Secrets kept in `<home>/secrets.json` (mode `0600`, written atomically).
#[cfg(any(test, not(feature = "test")))]
mod file {
    use std::{collections::BTreeMap, path::Path, sync::Mutex};

    static LOCK: Mutex<()> = Mutex::new(());

    #[cfg(not(any(test, feature = "test")))]
    fn path() -> std::path::PathBuf {
        crate::settings::home().join("secrets.json")
    }

    pub(super) fn get_at(path: &Path, account: &str) -> Result<Option<String>, String> {
        let _guard = LOCK.lock().expect("secrets");
        let mut map = crate::whole::read_json::<BTreeMap<String, String>>(path)?;
        Ok(map.remove(account))
    }

    pub(super) fn set_at(path: &Path, account: &str, value: &str) -> Result<(), String> {
        let _guard = LOCK.lock().expect("secrets");
        let mut map = crate::whole::read_json::<BTreeMap<String, String>>(path)?;
        map.insert(account.to_owned(), value.to_owned());
        crate::whole::write_json_pretty(path, &map).map_err(|e| e.to_string())
    }

    pub(super) fn remove_at(path: &Path, account: &str) -> Result<(), String> {
        let _guard = LOCK.lock().expect("secrets");
        let mut map = crate::whole::read_json::<BTreeMap<String, String>>(path)?;
        if map.remove(account).is_some() {
            crate::whole::write_json_pretty(path, &map).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub(super) fn accounts_at(path: &Path) -> Vec<String> {
        let _guard = LOCK.lock().expect("secrets");
        crate::whole::read_json::<BTreeMap<String, String>>(path)
            .unwrap_or_default()
            .into_keys()
            .collect()
    }

    #[cfg(not(any(test, feature = "test")))]
    pub fn get(account: &str) -> Result<Option<String>, String> {
        get_at(&path(), account)
    }

    #[cfg(not(any(test, feature = "test")))]
    pub fn set(account: &str, value: &str) -> Result<(), String> {
        set_at(&path(), account, value)
    }

    #[cfg(not(any(test, feature = "test")))]
    pub fn remove(account: &str) -> Result<(), String> {
        remove_at(&path(), account)
    }

    #[cfg(not(any(test, feature = "test")))]
    pub fn accounts() -> Vec<String> {
        accounts_at(&path())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_variable_is_used_as_written_and_a_secret_one_must_be_kept() {
        let mut vars = BTreeMap::new();
        vars.insert("PLAIN".to_owned(), Some("yes".to_owned()));
        assert_eq!(
            env("a", &vars).unwrap(),
            [("PLAIN".to_owned(), "yes".to_owned())]
        );
        assert_eq!(env_account("claude-acp", "KEY"), "env/claude-acp/KEY");
        assert_eq!(resolve("op".into()).unwrap(), "op");
    }

    #[test]
    fn secrets_file_keeps_reads_lists_and_removes_entries_mode_0600() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("secrets.json");

        assert_eq!(file::get_at(&path, "env/a/KEY").unwrap(), None);
        file::set_at(&path, "env/a/KEY", "s3cret").unwrap();
        assert_eq!(
            file::get_at(&path, "env/a/KEY").unwrap().as_deref(),
            Some("s3cret")
        );
        assert_eq!(file::accounts_at(&path), ["env/a/KEY"]);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        file::remove_at(&path, "env/a/KEY").unwrap();
        assert_eq!(file::get_at(&path, "env/a/KEY").unwrap(), None);
        assert!(file::accounts_at(&path).is_empty());
    }

    #[test]
    fn project_env_resolves_secret_and_plain_variables() {
        set(&ref_account("STRIPE_TEST_KEY"), Some("sk_test_12345")).unwrap();
        let mut settings = crate::settings::Settings::default();
        let mut prefs = crate::settings::Prefs::default();
        prefs
            .env
            .insert("STRIPE_KEY".into(), "secret:STRIPE_TEST_KEY".into());
        prefs.env.insert("MODE".into(), "dev".into());
        settings.prefs.insert("/p/api-server".into(), prefs);

        assert_eq!(
            project_env(&settings, Some(Path::new("/p/api-server"))),
            vec![
                ("MODE".to_owned(), "dev".to_owned()),
                ("STRIPE_KEY".to_owned(), "sk_test_12345".to_owned()),
            ]
        );
        set(&ref_account("STRIPE_TEST_KEY"), None).unwrap();
    }
}
