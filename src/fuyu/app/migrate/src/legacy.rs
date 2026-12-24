use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use app_kernel::{Did, Kernel, KernelRef, Trail};
use app_system_base::{Code, Error};
use app_system_machine::secrets::{Secrets, Vault};
use fuyu_system_base::{BoxFuture, Caller, Failure};
use fuyu_system_legacy::{Home, Legacy, LegacyV1, Settings, Wanted};
use fuyu_system_machine::secrets::name_fits;
use serde::Deserialize;
use serde_json::Value;

use crate::keys::kept_in_backup;
use crate::old::Install;
use crate::source::{self, Old, Trouble};
use crate::weblocal::storage::OLD_ORIGIN;
use crate::{scrub, settings, weblocal};

#[cfg(test)]
mod tests;

struct Adoptable {
    plugin: &'static str,
    service: &'static str,
    list: &'static str,
}

const ADOPTABLE: [Adoptable; 1] =
    [Adoptable { plugin: "@fuyu/calendar", service: "calendar", list: "calendar-sources.json" }];

pub struct Keys {
    pub old: Arc<dyn Vault>,
    pub new: Secrets,
    pub space: String,
}

impl Keys {
    #[cfg(any(windows, target_os = "macos"))]
    pub fn system(new: Secrets, space: &str) -> Keys {
        Keys { old: Arc::new(app_system_machine::secrets::System), new, space: space.to_owned() }
    }
}

struct Desk {
    install: Install,
    keys: Option<Keys>,
    trail: Trail,
    moving: Mutex<()>,
    kernel: KernelRef,
}

pub fn provide(kernel: &Kernel, install: Install, keys: Option<Keys>) -> Result<(), String> {
    weblocal::clear_leftovers();
    let desk = Arc::new(Desk {
        install,
        keys,
        trail: kernel.trail(),
        moving: Mutex::default(),
        kernel: kernel.downgrade(),
    });
    let service = Arc::new(Service(desk));
    kernel.system(
        "legacy",
        |_| {},
        move |ctx| {
            ctx.provide::<LegacyV1>(service);
            Ok(())
        },
    )
}

struct Service(Arc<Desk>);

impl Service {
    fn off<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Desk) -> Result<T, Failure> + Send + 'static,
    ) -> BoxFuture<'_, Result<T, Failure>> {
        let desk = Arc::clone(&self.0);
        Box::pin(async move {
            tokio::task::spawn_blocking(move || work(&desk))
                .await
                .unwrap_or_else(|_| Err(Error::failed("reading the old data stopped").into()))
        })
    }
}

impl Legacy for Service {
    fn home(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<Home, Failure>> {
        self.off(|desk| Ok(Home { path: desk.install.home().map(|home| written(&home)) }))
    }

    fn settings(&self, _: Caller, wanted: Wanted) -> BoxFuture<'_, Result<Settings, Failure>> {
        self.off(move |desk| Ok(desk.settings(&wanted.keys)))
    }

    fn adopt_secrets(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        self.off(move |desk| desk.adopt(caller.plugin().unwrap_or_default()))
    }

    fn adopt_settings(
        &self,
        caller: Caller,
        values: BTreeMap<String, Value>,
    ) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        self.off(move |desk| desk.carry(caller.plugin().unwrap_or_default(), values))
    }
}

fn written(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) { text.replace('\\', "/") } else { text.into_owned() }
}

impl Desk {
    fn settings(&self, wanted: &[String]) -> Settings {
        let nothing = Settings { values: BTreeMap::new(), complete: true };
        let home = self.install.home();
        if home.is_none() && self.install.self_contained() {
            return nothing;
        }
        let Some(base) = home.or_else(|| self.install.app_data.clone()) else { return nothing };
        let mut complete = true;
        let mut values = match source::read_old(&base, &self.install.stores(), OLD_ORIGIN, &self.install.version) {
            Ok(Old::Found { keys, .. }) => keys,
            Ok(Old::NeverRan) => BTreeMap::new(),
            Err(Trouble::EmptyButSynced) if !self.install.web_data.as_deref().is_some_and(Path::exists) => {
                BTreeMap::new()
            }
            Err(_) => {
                complete = false;
                BTreeMap::new()
            }
        };
        match settings::read(&base) {
            Ok(settings::State::Loaded(document)) => values.extend(document.keys()),
            Ok(_) => {}
            Err(_) => complete = false,
        }
        let values = values
            .into_iter()
            .filter(|(key, _)| kept_in_backup(key) && (wanted.is_empty() || wanted.contains(key)))
            .filter_map(|(key, value)| scrub::setting(&key, value).map(|value| (key, value)))
            .collect();
        Settings { values, complete }
    }

    fn carry(&self, plugin: &str, values: BTreeMap<String, Value>) -> Result<Vec<String>, Failure> {
        if plugin.is_empty() {
            return Ok(Vec::new());
        }
        let kernel = self.kernel.upgrade().ok_or_else(|| Error::failed("Fuyu is closing"))?;
        let mut written = Vec::new();
        for (key, value) in values {
            if kernel.adopt(plugin, &key, value).map_err(Error::failed)? {
                written.push(key);
            }
        }
        Ok(written)
    }

    fn adopt(&self, plugin: &str) -> Result<Vec<String>, Failure> {
        let Some(wanted) = ADOPTABLE.iter().find(|wanted| wanted.plugin == plugin) else { return Ok(Vec::new()) };
        let Some(home) = self.install.home() else { return Ok(Vec::new()) };
        let names = listed(&home.join(wanted.list))?;
        if names.is_empty() {
            return Ok(Vec::new());
        }
        let keys = self.keys.as_ref().ok_or_else(|| Error::failed("the credential store is not available"))?;
        let old = format!("{}{}", keys.space, wanted.service);
        let _turn = self.moving.lock().unwrap_or_else(PoisonError::into_inner);
        let mut moved = Vec::new();
        let mut failed = Vec::new();
        for name in names {
            match move_one(keys, plugin, &old, &name) {
                Ok(true) => {
                    self.trail.note(plugin, Did::OtherSecret, &format!("{old}/{name}"));
                    moved.push(name);
                }
                Ok(false) => {}
                Err(error) => failed.push(error.code),
            }
        }
        match failed.first() {
            None => Ok(moved),
            Some(&code) => {
                let message = format!("{} old secrets could not be moved", failed.len());
                Err(Error::new(code, message).into())
            }
        }
    }
}

fn move_one(keys: &Keys, plugin: &str, old: &str, name: &str) -> Result<bool, Error> {
    match keys.new.get(plugin, None, name) {
        Ok(_) => return Ok(false),
        Err(error) if error.code != Code::NotFound => return Err(error),
        Err(_) => {}
    }
    let Some(value) = keys.old.read(old, name)? else { return Ok(false) };
    keys.new.set(plugin, name, &value)?;
    Ok(true)
}

fn listed(file: &Path) -> Result<Vec<String>, Failure> {
    #[derive(Deserialize)]
    struct Entry {
        id: String,
    }
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(Error::failed(format!("the old list could not be read: {}", error.kind())).into()),
    };
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let entries: Vec<Entry> =
        serde_json::from_str(text).map_err(|_| Error::new(Code::Damaged, "the old list is damaged"))?;
    Ok(entries.into_iter().map(|entry| entry.id).filter(|id| name_fits(id)).collect())
}
