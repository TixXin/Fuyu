use app_shell_settings::{Proxy, ProxyPassword, ProxyRoute};
use app_system_base::Code;
use app_system_machine::secrets::Secrets;
use app_system_net::ProxySettings;
use futures::channel::mpsc::UnboundedSender;

use crate::app::Event;

pub const OWNER: &str = "fuyu";
pub const NAME: &str = "proxy";

pub struct Password {
    pub secrets: Secrets,
    pub events: UnboundedSender<Event>,
}

fn password(secrets: &Secrets) -> Option<String> {
    secrets
        .get(OWNER, None, NAME)
        .inspect_err(|error| {
            if error.code != Code::NotFound {
                log::warn!("the password of the proxy was not read: {}", error.message);
            }
        })
        .ok()
}

impl ProxyPassword for Password {
    fn is_kept(&self) -> bool {
        match self.secrets.list(OWNER, None) {
            Ok(names) => names.iter().any(|name| name == NAME),
            Err(error) => {
                log::warn!(
                    "whether the proxy has a password is not known: {}",
                    error.message
                );
                false
            }
        }
    }

    fn keep(&self, password: Option<&str>) -> Result<(), String> {
        let kept = match password {
            Some(password) => self.secrets.set(OWNER, NAME, password),
            None => self.secrets.remove(OWNER, NAME),
        };
        kept.map_err(|error| error.message)?;
        drop(self.events.unbounded_send(Event::Proxy));
        Ok(())
    }
}

pub fn route(proxy: &Proxy, secrets: Option<&Secrets>) -> ProxySettings {
    let password = if proxy.username.is_empty() { None } else { secrets.and_then(password) };
    match proxy.route(password.as_deref()) {
        ProxyRoute::System => ProxySettings::System,
        ProxyRoute::Direct => ProxySettings::Direct,
        ProxyRoute::Manual { url, bypass } => ProxySettings::Manual { url, bypass },
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use app_shell_settings::ProxyMode;
    use app_system_machine::secrets::{MemoryVault, Vault};
    use futures::channel::mpsc::unbounded;

    use super::*;

    fn address(settings: ProxySettings) -> String {
        match settings {
            ProxySettings::Manual { url, .. } => url,
            ProxySettings::System => "system".into(),
            ProxySettings::Direct => "direct".into(),
        }
    }

    struct Shut(MemoryVault);

    impl Vault for Shut {
        fn room(&self) -> usize {
            self.0.room()
        }

        fn read(&self, _: &str, _: &str) -> app_system_base::Result<Option<String>> {
            panic!("the value was read")
        }

        fn write(&self, service: &str, account: &str, value: &str) -> app_system_base::Result<()> {
            self.0.write(service, account, value)
        }

        fn delete(&self, service: &str, account: &str) -> app_system_base::Result<()> {
            self.0.delete(service, account)
        }

        fn accounts(&self, service: &str) -> app_system_base::Result<Option<Vec<String>>> {
            self.0.accounts(service)
        }
    }

    #[test]
    fn whether_there_is_a_password_is_told_without_reading_it() {
        let folder = tempfile::tempdir().unwrap();
        let vault = Arc::new(Shut(MemoryVault::new(100, true)));
        let secrets = Secrets::new(vault.clone(), folder.path(), "test.", Arc::new(|_| {}));
        let safe = Password {
            secrets,
            events: unbounded().0,
        };
        assert!(!safe.is_kept());
        vault.write("test.plugin.fuyu", NAME, "made up").unwrap();
        assert!(safe.is_kept());
    }

    #[test]
    fn the_password_goes_from_the_safe_into_the_address() {
        let folder = tempfile::tempdir().unwrap();
        let secrets = Secrets::new(Arc::new(MemoryVault::new(10, true)), folder.path(), "test.", Arc::new(|_| {}));
        let (events, mut inbox) = unbounded();
        let safe = Password { secrets: secrets.clone(), events };
        let proxy = Proxy { mode: ProxyMode::Manual, host: "127.0.0.1".into(), port: Some(8080), username: "me".into(), ..Proxy::default() };
        assert_eq!(address(route(&Proxy::default(), Some(&secrets))), "system");
        assert_eq!(address(route(&proxy, Some(&secrets))), "http://me@127.0.0.1:8080");
        safe.keep(Some("p:w")).unwrap();
        assert!(safe.is_kept() && matches!(inbox.try_recv(), Ok(Event::Proxy)));
        assert_eq!(address(route(&proxy, Some(&secrets))), "http://me:p%3Aw@127.0.0.1:8080");
        assert_eq!(address(route(&Proxy { username: String::new(), ..proxy }, Some(&secrets))), "http://127.0.0.1:8080");
        safe.keep(None).unwrap();
        assert!(!safe.is_kept());
    }
}
