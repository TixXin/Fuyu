use app_shell_settings::{PluginSecrets, SecretError};
use app_system_base::{Code, Error};
use app_system_machine::secrets::Secrets;

pub struct Keychain(pub Secrets);

fn reason(error: &Error) -> SecretError {
    match error.code {
        Code::OsPermission | Code::Protected => SecretError::Locked,
        Code::Busy => SecretError::Full,
        Code::Unsupported => SecretError::Unavailable,
        _ => SecretError::Failed,
    }
}

impl PluginSecrets for Keychain {
    fn is_kept(&self, plugin: &str, name: &str) -> Result<bool, SecretError> {
        let names = self.0.list(plugin, None).map_err(|error| reason(&error))?;
        Ok(names.iter().any(|kept| kept == name))
    }

    fn keep(&self, plugin: &str, name: &str, secret: Option<&str>) -> Result<(), SecretError> {
        let kept = match secret {
            Some(secret) => self.0.set(plugin, name, secret),
            None => self.0.remove(plugin, name),
        };
        kept.map_err(|error| reason(&error))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use app_system_machine::secrets::{MemoryVault, Vault};

    use super::*;

    struct Locked;

    impl Vault for Locked {
        fn room(&self) -> usize {
            100
        }

        fn read(&self, _: &str, _: &str) -> app_system_base::Result<Option<String>> {
            Ok(None)
        }

        fn write(&self, _: &str, _: &str, _: &str) -> app_system_base::Result<()> {
            Err(Error::os_permission("keychain", "locked"))
        }

        fn delete(&self, _: &str, _: &str) -> app_system_base::Result<()> {
            Err(Error::os_permission("keychain", "locked"))
        }

        fn accounts(&self, _: &str) -> app_system_base::Result<Option<Vec<String>>> {
            Ok(None)
        }
    }

    fn keychain(vault: Arc<dyn Vault>, folder: &std::path::Path) -> Keychain {
        Keychain(Secrets::new(vault, folder, "test.", Arc::new(|_| {})))
    }

    #[test]
    fn each_plugin_reaches_only_its_own_secret() {
        let folder = tempfile::tempdir().unwrap();
        let keys = keychain(Arc::new(MemoryVault::new(100, false)), folder.path());
        assert_eq!(keys.is_kept("@one/same", "token"), Ok(false));
        assert_eq!(keys.keep("@one/same", "token", Some("made-up")), Ok(()));
        assert_eq!(keys.is_kept("@one/same", "token"), Ok(true));
        assert_eq!(keys.is_kept("@two/same", "token"), Ok(false));
        assert_eq!(keys.keep("@one/same", "token", None), Ok(()));
        assert_eq!(keys.is_kept("@one/same", "token"), Ok(false));
    }

    #[test]
    fn a_locked_keychain_says_so_and_nothing_counts_as_filled_in() {
        let folder = tempfile::tempdir().unwrap();
        let keys = keychain(Arc::new(Locked), folder.path());
        assert_eq!(keys.keep("@one/same", "token", Some("made-up")), Err(SecretError::Locked));
        assert_eq!(keys.is_kept("@one/same", "token"), Ok(false));
        assert_eq!(keys.keep("@one/same", "token", None), Err(SecretError::Locked));
    }
}
