use std::path::PathBuf;

use app_kernel::{Kernel, Launched};
use app_system_base::Code;
use app_system_machine::secrets::Secrets;
use app_system_relay::{Kept, Phones, Roles, Shipped};

const OWNER: &str = "fuyu/phones/allowed";
const NAME: &str = "phones";

struct Room(Option<Secrets>);

impl Kept for Room {
    fn read(&self) -> Result<Option<String>, String> {
        let secrets = self.0.as_ref().ok_or("there is nowhere to keep it")?;
        match secrets.get(OWNER, None, NAME) {
            Ok(text) => Ok(Some(text)),
            Err(error) if error.code == Code::NotFound => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    fn write(&self, text: &str) -> Result<(), String> {
        let secrets = self.0.as_ref().ok_or("there is nowhere to keep it")?;
        secrets
            .set(OWNER, NAME, text)
            .map_err(|error| error.to_string())
    }
}

struct Bundle {
    folder: Option<PathBuf>,
    launched: Launched,
}

impl Shipped for Bundle {
    fn is_shipped(&self, plugin: &str) -> bool {
        if cfg!(debug_assertions) && let Some(folder) = &self.folder {
            return plugin.rsplit_once('/').is_some_and(|(_, name)| {
                self.launched.is_copy_of(plugin, &folder.join(name))
            });
        }
        self.launched.is_verified_market_copy(plugin)
    }
}

pub fn phones(
    kernel: &Kernel,
    secrets: Option<Secrets>,
    roles: Roles,
    folder: Option<PathBuf>,
) -> Phones {
    let launched = kernel.launched();
    let bundle = Bundle { folder, launched };
    Phones::new(roles, Box::new(Room(secrets)), Box::new(bundle))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use app_system_base::test_dir::TestDir;
    use app_system_machine::secrets::{MemoryVault, SecretsService};
    use fuyu_system_base::Caller;
    use fuyu_system_machine::secrets::{Get, List, Secrets as Contract};

    use super::*;

    #[test]
    fn no_plugin_reaches_the_list_of_phones_that_may_allow() {
        let dir = TestDir::new("system-all-phones");
        let vault = Arc::new(MemoryVault::default());
        let secrets = Secrets::new(vault, dir.path(), "test.", Arc::new(|_| {}));
        let room = Room(Some(secrets.clone()));
        assert_eq!(room.read(), Ok(None));
        room.write("[]").expect("kept");
        assert_eq!(room.read(), Ok(Some("[]".to_owned())));
        let runtime = tokio::runtime::Runtime::new().expect("a runtime");
        let service = SecretsService(secrets);
        for caller in ["@a/phone", "@a/b"] {
            let caller = Caller::of(&Arc::from(caller));
            let (name, plugin) = (NAME.to_owned(), Some(OWNER.to_owned()));
            let get = Get {
                name,
                plugin: plugin.clone(),
            };
            let got = runtime.block_on(service.get(caller.clone(), get));
            assert!(got.is_err(), "{caller:?}");
            let listed = runtime.block_on(service.list(caller, List { plugin }));
            assert!(listed.map_or(true, |found| found.names.is_empty()));
        }
        assert!(Room(None).read().is_err() && Room(None).write("[]").is_err());
    }
}
