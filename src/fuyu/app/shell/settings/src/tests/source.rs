use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::PathBuf,
    sync::{Arc, Mutex},
};

use app_kernel::Status;
use app_shell_core::{
    settings::{IslandSettings, Language, LookSettings},
    desktop::settings::Saved,
    tray::TraySettings,
    wing::WingSettings,
};
use fuyu_api::{SettingKind, Words};
use serde_json::{Value, json};

use super::{entry, lock, setting, words};
use crate::{
    Act, Answer, Card, Command, Doing, Facts, MacSettings, Offer, Proxy, Reopen, Reporting,
    Searching, Source, Step, Tell, Trouble, Watching,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    Island(Box<IslandSettings>),
    Look(LookSettings),
    Desktop(Saved),
    Tray(TraySettings),
    Mac(MacSettings),
    Proxy(Proxy),
    ProxyPassword(Option<String>),
    AtLogin(bool),
    Permission(String),
    Set(String, String, Option<Value>),
    Key(String, String, Option<String>),
    Act(String, Act),
    Deputy(Option<String>),
    Hooks(String, String),
    Language(Language),
    Search(Step),
    Reopen(Reopen),
    Copied(String),
    Check,
    ByItself(bool),
    Betas(String, bool),
    Phone(String, bool),
}

#[derive(Default)]
pub struct Told {
    pub saves_no_language: std::sync::atomic::AtomicBool,
    pub facts: Mutex<Facts>,
    pub island: Mutex<IslandSettings>,
    pub island_raw: Mutex<Option<Value>>,
    pub look: Mutex<LookSettings>,
    pub language: Mutex<Language>,
    pub desktop: Mutex<Saved>,
    pub tray: Mutex<TraySettings>,
    pub wings: Mutex<WingSettings>,
    pub tray_cards: Mutex<Vec<Offer>>,
    pub mac: Mutex<MacSettings>,
    pub proxy: Mutex<Proxy>,
    pub said: Mutex<Vec<Said>>,
    pub refuses: Mutex<bool>,
    pub aside: Mutex<Option<PathBuf>>,
    pub listener: Arc<Mutex<Option<Tell>>>,
    pub answers: Mutex<VecDeque<Answer>>,
    pub copies: Mutex<bool>,
    pub plugins: Mutex<Option<BTreeSet<String>>>,
    pub secrets: Mutex<BTreeMap<String, String>>,
    pub locked: Mutex<Option<crate::SecretError>>,
    pub installed: Mutex<Option<Arc<crate::Desk>>>,
}

struct Listening(Arc<Mutex<Option<Tell>>>);

impl Drop for Listening {
    fn drop(&mut self) {
        *lock(&self.0) = None;
    }
}

impl Told {
    fn raw_island(&self, settings: &IslandSettings) -> Value {
        lock(&self.island_raw).as_ref().filter(|raw| {
            serde_json::from_value::<IslandSettings>((*raw).clone()).as_ref().ok() == Some(settings)
        }).cloned().unwrap_or_else(|| json!(settings))
    }

    pub fn take(&self) -> Vec<Said> {
        std::mem::take(&mut lock(&self.said))
    }

    fn note(&self, said: Said) -> Result<(), String> {
        if *lock(&self.refuses) {
            return Err("disk full".into());
        }
        lock(&self.said).push(said);
        Ok(())
    }
}

pub fn offer(key: &str) -> Offer {
    Offer {
        key: key.into(),
        title: words(&format!("中{key}"), key),
        from: words("", ""),
    }
}

pub fn card(plugin: &str, status: Status) -> Card {
    Card {
        runtime: fuyu_api::PluginRuntime::Rust,
        plugin: plugin.into(),
        title: words(&format!("中{plugin}"), plugin),
        summary: words("简介", "About it"),
        version: "1.0.0".into(),
        icon: None,
        categories: Vec::new(),
        status,
        part_of: None,
        head_off: false,
        own_look: None,
        web_page: None,
        native_page: None,
        web_window: false,
        has_native_page: false,
        official: true,
        slowed: false,
        settings: true,
        services: Vec::new(),
        traces: Vec::new(),
    }
}

pub fn command(id: &str, key: &str) -> Command {
    Command {
        plugin: "first".into(),
        plugin_title: words("中first", "first"),
        id: id.into(),
        title: words(&format!("中{id}"), id),
        hint: Words::default(),
        key: key.into(),
        usual: key.into(),
        held_by: None,
        not_free: None,
    }
}

pub fn facts() -> Facts {
    Facts {
        entries: vec![entry(
            "first",
            vec![setting("sound", SettingKind::Toggle, json!(true))],
        )],
        cards: vec![
            card("first", Status::Running),
            card("second", Status::Off { why: None }),
        ],
        commands: vec![command("open", "Ctrl+Shift+W")],
        pages: vec![offer("first#a"), offer("first#b"), offer("second#c")],
        bar: vec![offer("first#bar")],
        proxy_password: Some(false),
        trouble: Trouble {
            is_running: true,
            ..Trouble::default()
        },
        ..Facts::default()
    }
}

impl Source for Told {
    fn island(&self) -> (IslandSettings, Option<String>) {
        (lock(&self.island).clone(), None)
    }

    fn set_island(&self, settings: &IslandSettings) -> Result<Option<PathBuf>, String> {
        self.note(Said::Island(Box::new(settings.clone())))?;
        *lock(&self.island) = settings.clone();
        Ok(lock(&self.aside).clone())
    }

    fn island_snapshot(&self) -> crate::IslandSnapshot {
        let shown = lock(&self.island).clone();
        crate::IslandSnapshot { raw: Ok(self.raw_island(&shown)), shown, trouble: None }
    }

    fn edit_island(&self, edit: &crate::IslandEdit) -> Result<Option<PathBuf>, crate::IslandError> {
        let mut current = lock(&self.island);
        let mut raw = self.raw_island(&current);
        edit.apply(&mut raw)?;
        let next = serde_json::from_value::<IslandSettings>(raw.clone()).map_err(|_| crate::IslandError::Invalid)?;
        self.note(Said::Island(Box::new(next.clone()))).map_err(crate::IslandError::Other)?;
        *lock(&self.island_raw) = Some(raw);
        *current = next;
        Ok(lock(&self.aside).clone())
    }

    fn look(&self) -> (LookSettings, Option<String>) {
        (lock(&self.look).clone(), None)
    }

    fn set_look(&self, settings: &LookSettings) -> Result<Option<PathBuf>, String> {
        self.note(Said::Look(settings.clone()))?;
        *lock(&self.look) = settings.clone();
        Ok(None)
    }

    fn desktop(&self) -> (Saved, Option<String>) {
        (lock(&self.desktop).clone(), None)
    }

    fn set_desktop(&self, settings: &Saved) -> Result<Option<PathBuf>, String> {
        self.note(Said::Desktop(settings.clone()))?;
        *lock(&self.desktop) = settings.clone();
        Ok(None)
    }

    fn set_desktop_from(&self, original: &Saved, proposed: &Saved) -> Result<crate::DesktopSave, String> {
        if lock(&self.facts).widgets.is_empty() {
            return Err("desktop editing unavailable".into());
        }
        let mut current = lock(&self.desktop);
        let merged = app_shell_core::desktop::edit::merge(original, &current, proposed)?;
        let changed = *current != merged.desktop;
        if changed {
            self.note(Said::Desktop(merged.desktop.clone()))?;
            *current = merged.desktop;
        }
        Ok(if merged.conflict {
            crate::DesktopSave::Conflict
        } else if changed {
            crate::DesktopSave::Saved
        } else {
            crate::DesktopSave::Unchanged
        })
    }

    fn tray(&self) -> (TraySettings, Option<String>) {
        (lock(&self.tray).clone(), None)
    }

    fn set_tray(&self, settings: &TraySettings) -> Result<Option<PathBuf>, String> {
        self.note(Said::Tray(settings.clone()))?;
        *lock(&self.tray) = settings.clone();
        Ok(None)
    }

    fn wings(&self) -> (WingSettings, Option<String>) {
        (lock(&self.wings).clone(), None)
    }

    fn set_wings(&self, settings: &WingSettings) -> Result<Option<PathBuf>, String> {
        *lock(&self.wings) = settings.clone();
        Ok(None)
    }

    fn tray_cards(&self) -> Vec<Offer> {
        lock(&self.tray_cards).clone()
    }

    fn language(&self) -> (Language, Option<String>) {
        (*lock(&self.language), None)
    }

    fn mac(&self) -> (MacSettings, Option<String>) {
        (*lock(&self.mac), None)
    }

    fn set_mac(&self, settings: &MacSettings) -> Result<Option<PathBuf>, String> {
        self.note(Said::Mac(*settings))?;
        *lock(&self.mac) = *settings;
        Ok(None)
    }

    fn set_language(&self, language: Language) -> Result<Option<PathBuf>, String> {
        self.note(Said::Language(language))?;
        *lock(&self.language) = language;
        Ok(None)
    }

    fn set_language_from(&self, original: Language, proposed: Language) -> crate::GeneralSave<Language> {
        if self.saves_no_language.load(std::sync::atomic::Ordering::Relaxed) {
            return crate::source::unsaved_language(self.language());
        }
        let mut current = lock(&self.language);
        if *current != original || *current == proposed {
            return crate::GeneralSave::Changed(*current);
        }
        if self.note(Said::Language(proposed)).is_err() {
            return crate::GeneralSave::Failed(Some(*current));
        }
        *current = proposed;
        crate::GeneralSave::Saved
    }

    fn proxy(&self) -> (Proxy, Option<String>) {
        (lock(&self.proxy).clone(), None)
    }

    fn set_proxy(&self, settings: &Proxy) -> Result<Option<PathBuf>, String> {
        self.note(Said::Proxy(settings.clone()))?;
        *lock(&self.proxy) = settings.clone();
        Ok(None)
    }

    fn set_proxy_password(&self, password: Option<&str>) -> Result<(), String> {
        self.note(Said::ProxyPassword(password.map(str::to_owned)))
    }

    fn set_at_login(&self, on: bool) -> Result<(), String> {
        self.note(Said::AtLogin(on))
    }

    fn open_permission(&self, name: &str) -> Result<(), String> {
        self.note(Said::Permission(name.to_owned()))
    }

    fn watch_permissions(&self, tell: Tell) -> Option<Watching> {
        assert!(lock(&self.listener).replace(tell).is_none());
        Some(Box::new(Listening(Arc::clone(&self.listener))))
    }

    fn facts(&self) -> Facts {
        lock(&self.facts).clone()
    }

    fn fresh_facts_with_switches(&self) -> (crate::FreshFacts, crate::PluginSwitches) {
        let desk = lock(&self.installed).clone();
        let switches = desk.map(|desk| desk.fresh_facts_with_switches().1).unwrap_or_default();
        (self.fresh_facts(), switches)
    }

    fn apply_plugin_switch(
        &self, expected: &app_kernel::SwitchSnapshot, action: app_kernel::SwitchAction,
    ) -> crate::SwitchTask {
        match lock(&self.installed).clone() {
            Some(desk) => desk.apply_plugin_switch(expected, action),
            None => Box::pin(async { Err(app_kernel::SwitchError::Unavailable) }),
        }
    }

    fn uninstall_checked(&self, expected: &app_kernel::SwitchSnapshot, keep_data: bool) -> crate::UninstallTask {
        match lock(&self.installed).clone() {
            Some(desk) => {
                let mut facts = lock(&self.facts);
                facts.cards.retain(|card| card.plugin != expected.id());
                facts.entries.retain(|entry| entry.plugin != expected.id());
                desk.uninstall_checked(expected, keep_data)
            }
            None => Box::pin(async { Err(app_kernel::SwitchError::Unavailable) }),
        }
    }

    fn fresh_facts(&self) -> crate::FreshFacts {
        let facts = self.facts();
        let Some(written) = lock(&self.plugins).clone() else { return crate::FreshFacts::read_only(facts) };
        let snapshots = facts.entries.iter()
            .map(|entry| (entry.plugin.clone(), crate::PluginSnapshot::demo(entry, written.clone()))).collect();
        crate::FreshFacts { facts, snapshots }
    }

    fn patch_plugin(
        &self, plugin: &str, expected: &crate::PluginSnapshot, values: BTreeMap<String, Value>, clear: BTreeSet<String>,
    ) -> Result<crate::PluginSnapshot, crate::PluginPatchError> {
        let (mut facts, mut written) = (lock(&self.facts), lock(&self.plugins));
        let written = written.as_mut().ok_or(crate::PluginPatchError::Unavailable)?;
        let entry = facts.entries.iter_mut().find(|entry| entry.plugin == plugin).ok_or(crate::PluginPatchError::NotInstalled)?;
        if crate::PluginSnapshot::demo(entry, written.clone())?.values() != expected.values() {
            return Err(crate::PluginPatchError::Conflict);
        }
        for key in clear {
            let default = entry.settings.iter().find(|field| field.key == key).unwrap().default.clone();
            written.remove(&key);
            entry.values.insert(key.clone(), default);
            self.note(Said::Set(plugin.to_owned(), key, None)).unwrap();
        }
        for (key, value) in values {
            written.insert(key.clone());
            entry.values.insert(key.clone(), value.clone());
            self.note(Said::Set(plugin.to_owned(), key, Some(value))).unwrap();
        }
        crate::PluginSnapshot::demo(entry, written.clone())
    }

    fn is_secret_kept(&self, expected: &crate::PluginSnapshot, key: &str) -> Result<bool, crate::SecretError> {
        Ok(lock(&self.secrets).contains_key(&format!("{} {key}", expected.plugin())))
    }

    fn keep_secret(&self, expected: &crate::PluginSnapshot, key: &str, secret: Option<&str>) -> Result<(), crate::SecretError> {
        if let Some(why) = *lock(&self.locked) {
            return Err(why);
        }
        let key = format!("{} {key}", expected.plugin());
        match secret {
            Some(secret) => lock(&self.secrets).insert(key, secret.to_owned()),
            None => lock(&self.secrets).remove(&key),
        };
        Ok(())
    }

    fn set(&self, plugin: &str, key: &str, value: Option<Value>) -> Result<(), String> {
        self.note(Said::Set(plugin.into(), key.into(), value))
    }

    fn choose_deputy(&self, plugin: Option<&str>) -> Result<(), String> {
        self.note(Said::Deputy(plugin.map(str::to_owned)))
    }

    fn choose_hooks(&self, agent: &str, plugin: &str) -> Result<(), String> {
        self.note(Said::Hooks(agent.into(), plugin.into()))
    }

    fn let_phone_allow(&self, public: &str, may: bool) -> Result<(), String> {
        self.note(Said::Phone(public.into(), may))
    }

    fn set_key(&self, plugin: &str, command: &str, key: Option<&str>) -> Result<(), String> {
        let key = key.map(str::to_owned);
        self.note(Said::Key(plugin.into(), command.into(), key))
    }

    fn act(&self, plugin: &str, act: Act) -> Doing {
        let done = self.note(Said::Act(plugin.into(), act));
        Box::pin(async move { done })
    }

    fn check_market(&self) -> Doing {
        let done = self.note(Said::Check);
        Box::pin(async move { done })
    }

    fn update_by_itself(&self, on: bool) -> Result<(), String> {
        self.note(Said::ByItself(on))
    }

    fn take_betas(&self, plugin: &str, on: bool) -> Result<(), String> {
        self.note(Said::Betas(plugin.into(), on))
    }

    fn search(&self, step: Step) -> Searching {
        let done = self.note(Said::Search(step)).map(|()| {
            let answer = lock(&self.answers).pop_front().unwrap_or(Answer::Looking);
            let shown = &mut lock(&self.facts).trouble.step;
            *shown = (answer == Answer::Looking).then(|| shown.unwrap_or_default() + 1);
            answer
        });
        Box::pin(async move { done })
    }

    fn report(&self, touched: bool) -> Reporting {
        let more = if touched { "\n@a/tea touched" } else { "" };
        let report = format!("- Fuyu 0.5.0{more}");
        Box::pin(async move { report })
    }

    fn copy_unrecorded(&self, text: &str) -> bool {
        *lock(&self.copies) && self.note(Said::Copied(text.into())).is_ok()
    }

    fn reopen(&self, how: Reopen) -> Result<(), String> {
        self.note(Said::Reopen(how))
    }
}
