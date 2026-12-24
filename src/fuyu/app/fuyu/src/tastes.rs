use std::path::PathBuf;

use app_kernel::Preferences;
use app_shell_core::settings::IslandSettings;
use futures::channel::mpsc::UnboundedSender;

use crate::app::Event;

const ISLAND: &str = "island";

pub struct Tastes(Preferences);

impl Tastes {
    pub fn open(path: PathBuf, events: UnboundedSender<Event>) -> Self {
        let (kept, trouble) = Preferences::open(path);
        if let Some(trouble) = trouble {
            log::warn!("{trouble}");
        }
        kept.on_change(move |part| {
            if part == ISLAND {
                drop(events.unbounded_send(Event::Tastes));
            }
        });
        Self(kept)
    }

    pub fn kept(&self) -> Preferences {
        self.0.clone()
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
    fn what_was_chosen_is_there_the_next_time_and_tells_the_island() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        let (events, mut inbox) = unbounded();
        let tastes = Tastes::open(path.clone(), events.clone());
        assert_eq!(tastes.island(), IslandSettings::default());
        let chosen = IslandSettings { arrows: !IslandSettings::default().arrows, ..IslandSettings::default() };
        tastes.0.set(ISLAND, &chosen).unwrap();
        assert!(matches!(inbox.try_recv(), Ok(Event::Tastes)));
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
