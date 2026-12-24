use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, PoisonError},
};

use app_system_base::Error;
use fuyu_system_input::hotkey::Unregister;

use super::Hotkeys;

pub type OnShortcut = Arc<dyn Fn(&str, &str) + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcut {
    pub plugin: String,
    pub command: String,
    pub key: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Unheld {
    pub shortcut: Shortcut,
    pub error: Error,
}

type Command = (String, String);

pub struct Shortcuts {
    hotkeys: Arc<Hotkeys>,
    pressed: OnShortcut,
    bound: Mutex<BTreeMap<Command, String>>,
}

impl Shortcuts {
    pub fn new(hotkeys: Arc<Hotkeys>, pressed: OnShortcut) -> Self {
        Self {
            hotkeys,
            pressed,
            bound: Mutex::default(),
        }
    }

    pub fn sync(&self, wanted: &[Shortcut]) -> Vec<Unheld> {
        let mut bound = self.bound.lock().unwrap_or_else(PoisonError::into_inner);
        bound.retain(|(plugin, command), key| {
            let kept = wanted.iter().any(|shortcut| {
                shortcut.plugin == *plugin && shortcut.command == *command && shortcut.key == *key
            });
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
                    bound.insert(command, shortcut.key.clone());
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
        let pressed = Arc::clone(&self.pressed);
        let (plugin, command) = (shortcut.plugin.clone(), shortcut.command.clone());
        let owner = owner(&shortcut.plugin);
        self.hotkeys
            .bind(&owner, &shortcut.command, &shortcut.key, move || {
                pressed(&plugin, &command);
            })
    }
}

fn owner(plugin: &str) -> String {
    format!("command {plugin}")
}
