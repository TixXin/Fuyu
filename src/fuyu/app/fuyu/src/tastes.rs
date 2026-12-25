use std::{
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
};

use app_kernel::Preferences;
use app_shell_core::{
    place::Position,
    settings::{IslandSettings, LookSettings},
};
use app_shell_settings::Proxy;
use futures::channel::mpsc::UnboundedSender;
use serde::{Serialize, de::DeserializeOwned};

use crate::app::Event;

pub const ISLAND: &str = "island";
const LOOK: &str = "look";
const PROXY: &str = "proxy";
const LAST_PAGE: &str = "last_page";
const POSITION: &str = "position";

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

impl Tastes {
    pub fn open(path: PathBuf, events: UnboundedSender<Event>) -> Self {
        let (kept, trouble) = Preferences::open(path);
        if let Some(trouble) = trouble {
            log::warn!("{trouble}");
        }
        kept.on_change(move |part| {
            let event = match part {
                ISLAND => Event::Tastes,
                LOOK => Event::Look,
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

    pub fn last_page(&self) -> Noted<String> {
        self.noted(LAST_PAGE)
    }

    pub fn position(&self) -> Noted<Option<Position>> {
        self.noted(POSITION)
    }

    pub fn proxy(&self) -> Proxy {
        self.0
            .get(PROXY)
            .unwrap_or_else(|error| {
                log::warn!("{error}, so the proxy of the system is used");
                None
            })
            .unwrap_or_default()
    }

    pub fn look(&self) -> LookSettings {
        self.0.get(LOOK).unwrap_or_else(|error| {
            log::warn!("{error}, so Fuyu looks as usual");
            None
        }).unwrap_or_default()
    }

    pub fn island(&self) -> IslandSettings {
        match self.0.get(ISLAND) {
            Ok(settings) => settings.unwrap_or_default(),
            Err(error) => {
                log::warn!("{error}, so the island uses its own");
                IslandSettings::default()
            }
        }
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
    fn a_part_that_makes_no_sense_is_left_alone() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        let odd = r#"{"island":{"arrows":"perhaps"}}"#;
        fs::write(&path, odd).unwrap();
        assert_eq!(Tastes::open(path.clone(), unbounded().0).island(), IslandSettings::default());
        assert_eq!(fs::read_to_string(&path).unwrap(), odd);
    }
}
