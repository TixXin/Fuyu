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
mod tests {
    use std::fs;

    use futures::channel::mpsc::unbounded;

    use super::*;

    #[test]
    fn the_last_page_is_there_the_next_time() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        let last = Tastes::open(path.clone(), unbounded().0).last_page();
        assert_eq!(last.read(), None);
        last.save();
        last.note("one".into());
        last.clone().note("two".into());
        last.save();
        assert_eq!(Tastes::open(path, unbounded().0).last_page().read().as_deref(), Some("two"));
    }

    #[test]
    fn a_position_is_kept_and_can_be_forgotten() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        let place = Position { x: 40, y: 90, edge: None, along: None, taskbar: false, screen: None };
        let position = Tastes::open(path.clone(), unbounded().0).position();
        position.note(Some(place));
        position.save();
        assert_eq!(Tastes::open(path.clone(), unbounded().0).position().read().flatten(), Some(place));
        position.note(None);
        position.save();
        assert_eq!(Tastes::open(path, unbounded().0).position().read().flatten(), None);
    }

    #[test]
    fn dismissed_taskbar_strips_persist_across_restarts() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        let dismissed = Tastes::open(path.clone(), unbounded().0).taskbar_dismissed();
        assert_eq!(dismissed.read(), None);
        dismissed.note(["@a/one#strip".into()].into());
        dismissed.save();
        assert_eq!(
            Tastes::open(path, unbounded().0).taskbar_dismissed().read(),
            Some(["@a/one#strip".into()].into())
        );
    }

    #[test]
    fn what_was_chosen_is_there_the_next_time_and_tells_the_island() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        let (events, mut inbox) = unbounded();
        let tastes = Tastes::open(path.clone(), events.clone());
        assert_eq!(tastes.island(), IslandSettings::default());
        let chosen = IslandSettings { arrows: !IslandSettings::default().arrows, ..IslandSettings::default() };
        tastes.0.set(ISLAND, &chosen).unwrap();
        assert!(matches!(inbox.try_recv(), Ok(Event::Tastes)));
        tastes.0.set(LOOK, &LookSettings { accent: Some(1), ..LookSettings::default() }).unwrap();
        assert!(matches!(inbox.try_recv(), Ok(Event::Look)));
        assert_eq!(tastes.look().accent, Some(1));
        tastes.0.set("other", &1).unwrap();
        assert!(inbox.try_recv().is_err());
        assert_eq!(Tastes::open(path, events).island(), chosen);
    }

    #[test]
    fn what_the_settings_window_writes_reaches_the_island() {
        let folder = tempfile::tempdir().unwrap();
        let (events, mut inbox) = unbounded();
        let tastes = Tastes::open(folder.path().join("settings.json"), events);
        let chosen = IslandSettings { arrows: !IslandSettings::default().arrows, ..IslandSettings::default() };
        app_shell_settings::Source::set_island(&app_shell_settings::Desk::new(tastes.kept()), &chosen).unwrap();
        assert!(matches!(inbox.try_recv(), Ok(Event::Tastes)));
        assert_eq!(tastes.island(), chosen);
    }

    #[test]
    fn the_language_is_known_before_anything_else_is_open() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        assert_eq!(language_in(&path), Language::System);
        let (events, mut inbox) = unbounded();
        let tastes = Tastes::open(path.clone(), events);
        app_shell_settings::Source::set_language(&app_shell_settings::Desk::new(tastes.kept()), Language::English).unwrap();
        assert!(matches!(inbox.try_recv(), Ok(Event::Language)));
        assert_eq!((tastes.language(), language_in(&path)), (Language::English, Language::English));
        for odd in [r#"{"language":"klingon"}"#, r#"{"language":5}"#, "{", "[]"] {
            fs::write(&path, odd).unwrap();
            assert_eq!(language_in(&path), Language::System, "{odd}");
        }
    }

    #[test]
    fn a_part_that_makes_no_sense_is_left_alone() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        let odd = r#"{"island":{"arrows":"perhaps"}}"#;
        fs::write(&path, odd).unwrap();
        assert_eq!(Tastes::open(path.clone(), unbounded().0).island(), IslandSettings::default());
        assert_eq!(fs::read_to_string(&path).unwrap(), odd);
    }

    #[test]
    fn tray_settings_persist_clean_up_and_notify_on_change() {
        use app_shell_core::tray::TrayStyle;

        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        let (events, mut inbox) = unbounded();
        let tastes = Tastes::open(path.clone(), events);
        assert_eq!(tastes.tray(), TraySettings::default());

        let chosen = TraySettings {
            visible: false,
            style: TrayStyle::Compact,
            cards: vec!["one".into(), " ".into(), "one".into(), "two".into()],
        };
        app_shell_settings::Source::set_tray(&app_shell_settings::Desk::new(tastes.kept()), &chosen).unwrap();
        assert!(matches!(inbox.try_recv(), Ok(Event::TraySettings)));
        let expected = TraySettings { visible: false, style: TrayStyle::Compact, cards: vec!["one".into(), "two".into()] };
        assert_eq!(tastes.tray(), expected);
        assert_eq!(Tastes::open(path, unbounded().0).tray(), expected);

        let odd_path = folder.path().join("odd.json");
        let odd = r#"{"tray":"broken"}"#;
        fs::write(&odd_path, odd).unwrap();
        assert_eq!(Tastes::open(odd_path.clone(), unbounded().0).tray(), TraySettings::default());
        assert_eq!(fs::read_to_string(&odd_path).unwrap(), odd);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn mac_settings_saved_by_the_settings_window_reach_the_island() {
        use app_shell_core::open::haptic::Strength;
        let folder = tempfile::tempdir().unwrap();
        let (events, mut inbox) = unbounded();
        let tastes = Tastes::open(folder.path().join("settings.json"), events);
        assert_eq!(tastes.mac(), app_shell_settings::MacSettings::default());
        let chosen = app_shell_settings::MacSettings {
            hover_haptic: true,
            hover_haptic_strength: Strength::Strong,
            space_sweep: false,
            space_number: false,
        };
        app_shell_settings::Source::set_mac(&app_shell_settings::Desk::new(tastes.kept()), &chosen).unwrap();
        assert!(matches!(inbox.try_recv(), Ok(Event::Mac)));
        assert_eq!(tastes.mac(), chosen);
    }
}
