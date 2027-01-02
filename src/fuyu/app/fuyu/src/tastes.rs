use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use app_kernel::Preferences;
use app_shell_core::{
    place::Position,
    settings::{IslandSettings, Language, LookSettings},
    desktop::settings::Saved,
    tray::TraySettings,
    wing::WingSettings,
};
use app_shell_settings::Proxy;
use futures::channel::mpsc::UnboundedSender;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::{app::Event, plugins::popups::Put};

pub const ISLAND: &str = "island";
pub const LOOK: &str = "look";
pub const LANGUAGE: &str = "language";
#[cfg(target_os = "macos")]
pub const MAC: &str = "mac";
const TRAY: &str = "tray";
pub const DESKTOP: &str = "desktop";
pub const PROXY: &str = "proxy";
pub const WINGS: &str = "wings";
pub const PLAIN_PLUGINS: &str = app_shell_settings::PLAIN_PLUGINS;
pub const PAGE_PLUGINS: &str = app_shell_settings::PAGE_PLUGINS;
const LAST_PAGE: &str = "last_page";
const POSITION: &str = "position";
const WINDOWS: &str = "windows";
const TASKBAR_DISMISSED: &str = "taskbar_dismissed";

pub struct Tastes(Preferences);

#[derive(Clone)]
pub struct Noted<T> {
    kept: Preferences,
    part: &'static str,
    latest: Arc<Mutex<Option<T>>>,
}

impl<T: Clone + Serialize + DeserializeOwned> Noted<T> {
    pub fn read(&self) -> Option<T> {
        self.kept.get(self.part).ok().flatten()
    }

    pub fn note(&self, latest: T) {
        *self.latest.lock().unwrap_or_else(PoisonError::into_inner) = Some(latest);
    }

    pub fn save(&self) {
        let latest = self.latest.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(Err(error)) = latest.as_ref().map(|latest| self.kept.set(self.part, latest)) {
            log::warn!("{} was not kept: {error}", self.part);
        }
    }
}

pub fn language_in(file: &Path) -> Language {
    let kept = std::fs::read(file).ok().and_then(|text| serde_json::from_slice::<Value>(&text).ok());
    kept.and_then(|kept| Language::deserialize(kept.get(LANGUAGE)?).ok()).unwrap_or_default()
}

impl Tastes {
    pub fn open(path: PathBuf, events: UnboundedSender<Event>) -> Self {
        let (kept, trouble) = Preferences::open(path);
        if let Some(trouble) = trouble {
            log::warn!("{trouble}");
        }
        kept.on_change(move |part| {
            let event = match part {
                app_shell_core::arbiter::notices::NOTICES | app_shell_core::arbiter::notices::DEMOTIONS => Event::Notices,
                ISLAND => Event::Tastes,
                "island_off" => Event::IslandPreference,
                LOOK => Event::Look,
                PLAIN_PLUGINS => Event::PlainPlugins,
                PAGE_PLUGINS => Event::PagePlugins,
                LANGUAGE => Event::Language,
                TRAY => Event::TraySettings,
                WINGS => Event::Wings,
                DESKTOP => Event::Desktop,
                #[cfg(target_os = "macos")]
                MAC => Event::Mac,
                PROXY => Event::Proxy,
                _ => return,
            };
            drop(events.unbounded_send(event));
        });
        Self(kept)
    }

    pub fn kept(&self) -> Preferences {
        self.0.clone()
    }

    fn noted<T>(&self, part: &'static str) -> Noted<T> {
        Noted { kept: self.kept(), part, latest: Arc::default() }
    }

    pub fn plain_plugins(&self) -> std::collections::BTreeSet<String> {
        self.0.read(PLAIN_PLUGINS).0
    }

    pub fn page_plugins(&self) -> std::collections::BTreeSet<String> {
        self.0.read(PAGE_PLUGINS).0
    }

    pub fn demotions(&self) -> Noted<std::collections::BTreeMap<String, app_shell_core::arbiter::attention::Demotion>> {
        self.noted("island_demotions")
    }

    pub fn last_page(&self) -> Noted<String> {
        self.noted(LAST_PAGE)
    }

    pub fn position(&self) -> Noted<Option<Position>> {
        self.noted(POSITION)
    }

    pub fn windows(&self) -> Noted<Put> {
        self.noted(WINDOWS)
    }

    pub fn taskbar_dismissed(&self) -> Noted<std::collections::BTreeSet<String>> {
        self.noted(TASKBAR_DISMISSED)
    }

    fn known<T: Default + Serialize + DeserializeOwned>(&self, part: &str) -> T {
        let (settings, trouble) = self.0.read(part);
        if let Some(trouble) = trouble {
            log::warn!("some settings are not understood, so their defaults are used: {trouble}");
        }
        settings
    }

    pub fn proxy(&self) -> Proxy {
        self.known(PROXY)
    }

    pub fn language(&self) -> Language {
        self.known(LANGUAGE)
    }

    pub fn look(&self) -> LookSettings {
        self.known(LOOK)
    }

    pub fn desktop(&self) -> Saved {
        self.known::<Saved>(DESKTOP).cleaned()
    }

    pub fn tray(&self) -> TraySettings {
        self.known::<TraySettings>(TRAY).cleaned()
    }

    #[cfg(target_os = "macos")]
    pub fn mac(&self) -> app_shell_settings::MacSettings {
        self.known(MAC)
    }

    pub fn wings(&self) -> WingSettings {
        self.known::<WingSettings>(WINGS).cleaned()
    }

    pub fn island(&self) -> IslandSettings {
        self.known::<IslandSettings>(ISLAND).cleaned()
    }
}

#[cfg(test)]
mod tests;
