use std::{sync::Arc, thread};

use fuyu_system_desktop::apps::App;
use fuyu_system_input::selection::Selection;
use serde_json::Value;

use super::shortcuts::Shortcut;

pub type OnShortcut = Arc<dyn Fn(&str, &str, Option<Value>) + Send + Sync>;
pub type Front = Arc<dyn Fn() -> Option<App> + Send + Sync>;
pub type Select = Arc<dyn Fn() -> Selection + Send + Sync>;

pub struct Press {
    pub front: Front,
    pub select: Select,
    pub then: OnShortcut,
}

impl Press {
    pub fn down(&self, shortcut: &Shortcut) {
        let limited = !shortcut.only_in.is_empty();
        if limited && !(self.front)().is_some_and(|app| app.is_one_of(&shortcut.only_in)) {
            return;
        }
        if !shortcut.takes_selection {
            (self.then)(&shortcut.plugin, &shortcut.command, None);
            return;
        }
        let (select, then) = (Arc::clone(&self.select), Arc::clone(&self.then));
        let (plugin, command) = (shortcut.plugin.clone(), shortcut.command.clone());
        let taken = thread::Builder::new()
            .name("selection-press".into())
            .spawn(move || {
                let got = select();
                if got != Selection::Busy {
                    then(&plugin, &command, serde_json::to_value(got).ok());
                }
            });
        if let Err(error) = taken {
            eprintln!("failed to take the selection for a shortcut: {error}");
        }
    }
}
