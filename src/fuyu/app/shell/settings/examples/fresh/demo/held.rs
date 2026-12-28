use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Mutex, PoisonError},
};

use app_shell_core::{
    desktop::settings::Saved,
    settings::{IslandSettings, Language},
    tray::TraySettings,
    wing::WingSettings,
};
use app_shell_settings::{AtLogin, Command, MacSettings, Proxy};

pub struct Stored<T>(Mutex<Option<T>>);

impl<T> Default for Stored<T> {
    fn default() -> Self {
        Self(Mutex::new(None))
    }
}

impl<T: Clone> Stored<T> {
    pub fn read(&self, usual: impl FnOnce() -> T) -> (T, Option<String>) {
        (self.0.lock().unwrap_or_else(PoisonError::into_inner).clone().unwrap_or_else(usual), None)
    }

    pub fn write(&self, value: &T) -> Result<Option<PathBuf>, String> {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(value.clone());
        Ok(None)
    }
}

#[derive(Default)]
pub struct Held {
    pub hidden: Stored<bool>,
    pub island: Stored<IslandSettings>,
    pub desktop: Stored<Saved>,
    pub tray: Stored<TraySettings>,
    pub wings: Stored<WingSettings>,
    pub mac: Stored<MacSettings>,
    pub language: Stored<Language>,
    pub proxy: Stored<Proxy>,
    pub at_login: Stored<AtLogin>,
    pub deputy: Stored<Option<String>>,
    pub keys: Stored<HashMap<String, Option<String>>>,
}

impl Held {
    pub fn commands(&self, mut all: Vec<Command>) -> Vec<Command> {
        let keys = self.keys.read(HashMap::default).0;
        for command in &mut all {
            if let Some(key) = keys.get(&format!("{} {}", command.plugin, command.id)) {
                command.key = key.clone().unwrap_or_else(|| command.usual.clone());
            }
        }
        all
    }
}
