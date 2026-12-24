use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, PoisonError},
};

use app_system_base::Error;
use fuyu_system_input::hotkey::Unregister;

use super::{Hotkeys, press::Press};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcut {
    pub plugin: String,
    pub command: String,
    pub key: String,
    pub only_in: Vec<String>,
    pub takes_selection: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Unheld {
    pub shortcut: Shortcut,
    pub error: Error,
}

type Command = (String, String);

pub struct Shortcuts {
    hotkeys: Arc<Hotkeys>,
    press: Arc<Press>,
    bound: Mutex<BTreeMap<Command, Shortcut>>,
}

impl Shortcuts {
    pub fn new(hotkeys: Arc<Hotkeys>, press: Press) -> Self {
        Self {
            hotkeys,
            press: Arc::new(press),
            bound: Mutex::default(),
        }
    }

    pub fn hotkeys(&self) -> Arc<Hotkeys> {
        Arc::clone(&self.hotkeys)
    }

    pub fn sync(&self, wanted: &[Shortcut]) -> Vec<Unheld> {
        let mut bound = self.bound.lock().unwrap_or_else(PoisonError::into_inner);
        bound.retain(|(plugin, command), held| {
            let kept = wanted.contains(held);
            if !kept {
                let request = Unregister {
                    id: command.clone(),
                };
                let _ = self.hotkeys.unregister(&owner(plugin), request);
            }
            kept
        });
        let mut unheld = Vec::new();
        for shortcut in wanted {
            let command = (shortcut.plugin.clone(), shortcut.command.clone());
            if bound.contains_key(&command) {
                continue;
            }
            match self.bind(shortcut) {
                Ok(()) => {
                    bound.insert(command, shortcut.clone());
                }
                Err(error) => unheld.push(Unheld {
                    shortcut: shortcut.clone(),
                    error,
                }),
            }
        }
        unheld
    }

    fn bind(&self, shortcut: &Shortcut) -> Result<(), Error> {
        let press = Arc::clone(&self.press);
        let held = shortcut.clone();
        let owner = owner(&shortcut.plugin);
        self.hotkeys
            .bind(&owner, &shortcut.command, &shortcut.key, move || {
                press.down(&held);
            })
    }
}

fn owner(plugin: &str) -> String {
    format!("command {plugin}")
}
