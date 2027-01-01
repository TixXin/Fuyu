use std::{collections::BTreeMap, path::PathBuf, pin::Pin};

use app_kernel::{Status, Trace};
use app_kit::{Lang, icon::IconSource};
use app_shell_core::{
    arbiter::{form::Preset, notices::{Demotions, Notices}},
    bar::items::{Offered, Placement},
    settings::{IslandSettings, Language, LookSettings},
    desktop::settings::Saved,
    tray::TraySettings,
    wing::WingSettings,
};
use fuyu_api::{PluginRuntime, Words};
use fuyu_system_desktop::permission::State;
use gpui::SharedString;
use serde_json::Value;

use crate::desk::theme_edit::{ThemeError, ThemeReceipt, ThemeRequest, ThemeSnapshot};
use crate::{
    AtLogin, Deputy, Entry, Hook, MacSettings, News, Phone, Reopen, Reporting, Searching, Step, Tell, Trouble,
    Watching, commands::Command, proxy::Proxy, shop::Shop, spec::said,
};

mod notice;
mod roster;

pub use notice::{NoticeEdit, NoticeSave, NoticeSaveError, NoticeSourceEdit, NoticeSwitchEdit};
pub use roster::Roster;

#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub key: String,
    pub title: Words,
    pub from: Words,
}

impl Offer {
    pub fn name(&self, lang: Lang) -> SharedString {
        let (title, from) = (said(&self.title, lang), said(&self.from, lang));
        if title == from || from.is_empty() {
            title
        } else if title.is_empty() {
            from
        } else {
            format!("{from} · {title}").into()
        }
    }

    pub fn plugin(&self) -> &str {
        self.key.split_once('#').map_or(&self.key, |(plugin, _)| plugin)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub runtime: PluginRuntime,
    pub plugin: String,
    pub title: Words,
    pub summary: Words,
    pub version: String,
    pub icon: Option<IconSource>,
    pub categories: Vec<String>,
    pub status: Status,
    pub slowed: bool,
    pub official: bool,
    pub settings: bool,
    pub part_of: Option<String>,
    pub head_off: bool,
    pub own_look: Option<bool>,
    pub web_page: Option<bool>,
    pub native_page: Option<bool>,
    pub web_window: bool,
    pub has_native_page: bool,
    pub services: Vec<app_kernel::Service>,
    pub traces: Vec<Trace>,
}

pub type Standing = (&'static str, Option<State>);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub entries: Vec<Entry>,
    pub deputy: Deputy,
    pub hooks: Vec<Hook>,
    pub phones: Vec<Phone>,
    pub cards: Vec<Card>,
    pub commands: Vec<Command>,
    pub pages: Vec<Offer>,
    pub bar: Vec<Offer>,
    pub widgets: Vec<Offer>,
    pub waiting_cards: usize,
    pub fonts: Vec<String>,
    pub proxy_password: Option<bool>,
    pub at_login: Option<AtLogin>,
    pub permissions: Vec<Standing>,
    pub trouble: Trouble,
    pub shop: Option<Shop>,
    pub updates: Option<News>,
    pub roster: Roster,
    pub developing: crate::developer::Developing,
}

impl Card {
    pub fn author(&self, lang: Lang) -> SharedString {
        if self.official {
            return crate::Word::ShopOfficial.shared(lang);
        }
        self.plugin.split_once('/').map_or(self.plugin.as_str(), |(author, _)| author).to_owned().into()
    }
}

impl Facts {
    pub fn maker_of(&self, card: &Card) -> crate::Word {
        match (self.developing.has(&card.plugin), card.official) {
            (true, _) => crate::Word::InDevelopment,
            (false, true) => crate::Word::ShopOfficial,
            (false, false) => crate::Word::ShownCommunity,
        }
    }

    pub fn head_of(&self, card: &Card) -> Option<&Card> {
        self.card(card.part_of.as_deref()?).filter(|head| head.part_of.is_none())
    }

    pub fn parts_of(&self, head: &str) -> impl Iterator<Item = &Card> {
        self.cards.iter().filter(move |card| card.part_of.as_deref() == Some(head))
    }

    pub fn has_plugin(&self, id: &str) -> bool {
        self.card(id).is_some() || self.entries.iter().any(|entry| entry.plugin == id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    TurnOn,
    TurnOff,
    Uninstall { keep_data: bool },
    Put { also_moved: bool },
    ClearTrail,
}

pub type Doing = Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;
pub type DesktopMoveGuard<'a> = &'a dyn Fn(&app_kernel::Kernel, &str, &mut dyn FnMut() -> bool) -> bool;

#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarItemsSave {
    Saved,
    Unchanged,
    Conflict,
}

#[must_use]
pub enum BarMoveSave {
    Saved(crate::BarMoveReceipt),
    Unchanged,
    Conflict,
}

#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeneralSave<T> {
    Saved,
    Changed(T),
    Unread,
    Failed(Option<T>),
}

pub(crate) fn unsaved_language((now, error): (Language, Option<String>)) -> GeneralSave<Language> {
    if error.is_some() { GeneralSave::Unread } else { GeneralSave::Failed(Some(now)) }
}

pub trait Source: Send + Sync + 'static {
    fn restoration(&self) -> Option<app_shell_ui::restoration::Subscription> {
        None
    }

    fn save_issues(&self) -> Option<crate::SaveIssues> {
        None
    }

    fn review_desk(&self) -> Option<&crate::Desk> {
        None
    }

    fn developer(&self) -> Option<crate::developer::Developer> {
        None
    }

    fn backups(&self) -> Option<crate::backups::Backups> {
        None
    }

    fn widget_targets(&self) -> Option<&crate::widget_target::Openings> {
        None
    }

    fn notices(&self) -> (Notices, Option<String>) {
        (Notices::default(), None)
    }

    fn set_own_look(&self, _plugin: &str, _on: bool) -> Result<(), String> {
        Err("plugin looks unavailable".to_owned())
    }

    fn set_web_page(&self, _plugin: &str, _on: bool) -> Result<(), String> {
        Err("plugin pages unavailable".to_owned())
    }

    fn set_notices(&self, _notices: &Notices) -> Result<Option<PathBuf>, String> {
        Err("notice settings unavailable".to_owned())
    }

    fn wear_preset(&self, _preset: Preset) -> Result<(), String> {
        Err("notice settings unavailable".to_owned())
    }

    fn edit_notices(
        &self,
        _original: &Notices,
        _edit: &NoticeEdit,
    ) -> Result<NoticeSave, NoticeSaveError> {
        Err(NoticeSaveError::Unavailable)
    }

    fn notice_sources(&self) -> Vec<Offer> {
        Vec::new()
    }

    fn notice_snapshot(&self) -> Option<crate::NoticeSnapshot> {
        None
    }

    fn edit_notices_from(
        &self,
        _original: &crate::NoticeSnapshot,
        _edit: &NoticeEdit,
    ) -> Result<NoticeSave, NoticeSaveError> {
        Err(NoticeSaveError::Unavailable)
    }

    fn edit_notices_with_receipt(
        &self,
        original: &crate::NoticeSnapshot,
        edit: &NoticeEdit,
    ) -> crate::NoticeReceipt {
        self.edit_notices_from(original, edit).into()
    }

    fn notice_demotions(&self) -> Demotions {
        Demotions::default()
    }

    fn restore_notice(&self, _plugin: &str) -> Result<(), String> {
        Err("notice settings unavailable".to_owned())
    }

    fn island(&self) -> (IslandSettings, Option<String>);

    fn set_island(&self, settings: &IslandSettings) -> Result<Option<PathBuf>, String>;

    fn island_snapshot(&self) -> crate::IslandSnapshot {
        crate::IslandSnapshot::unavailable(self.island())
    }

    fn edit_island(&self, _edit: &crate::IslandEdit) -> Result<Option<PathBuf>, crate::IslandError> {
        Err(crate::IslandError::Unavailable)
    }

    fn edit_island_with_receipt(&self, edit: &crate::IslandEdit) -> crate::IslandReceipt {
        crate::IslandReceipt::Unknown(self.edit_island(edit).map(drop))
    }

    fn read_behavior(&self) -> Result<crate::BehaviorSnapshot, crate::BehaviorError> {
        Err(crate::BehaviorError::Unavailable)
    }

    fn edit_behavior(
        &self,
        _original: &crate::BehaviorSnapshot,
        _key: &str,
        _value: &app_kit::form::Value,
    ) -> crate::BehaviorReceipt {
        crate::BehaviorReceipt::unavailable()
    }

    fn reset_behavior(&self, _original: &crate::BehaviorSnapshot, _key: &str) -> crate::BehaviorReceipt {
        crate::BehaviorReceipt::unavailable()
    }

    fn set_bar_items(
        &self,
        _original: &[Placement],
        _proposed: &[Placement],
    ) -> Result<BarItemsSave, String> {
        Err("bar item settings unavailable".to_owned())
    }

    fn reset_bar_item(&self, _original: &[Placement], _id: &str) -> Result<BarItemsSave, String> {
        Err("bar item settings unavailable".to_owned())
    }

    fn reset_all_bar_items(&self, _original: &[Placement]) -> Result<BarItemsSave, String> {
        Err("bar item settings unavailable".to_owned())
    }

    fn undo_bar_item_move(
        &self,
        _saved: &[Placement],
        _before: &[Placement],
        _id: &str,
    ) -> Result<BarItemsSave, String> {
        Err("bar item settings unavailable".to_owned())
    }

    fn arrange_bar(&self, _original: &[Placement], _proposed: &[Placement]) -> Result<BarMoveSave, String> {
        Err("bar item settings unavailable".to_owned())
    }

    fn clear_bar_items(&self, _original: &[Placement], _ids: &[String]) -> Result<BarMoveSave, String> {
        Err("bar item settings unavailable".to_owned())
    }

    fn save_bar_move(
        &self,
        _plan: &crate::BarMove,
        _offered: &[Offered],
    ) -> Result<BarMoveSave, String> {
        Err("bar item settings unavailable".to_owned())
    }

    fn look(&self) -> (LookSettings, Option<String>);

    fn set_look(&self, settings: &LookSettings) -> Result<Option<PathBuf>, String>;

    fn change_look(&self, before: &LookSettings, after: &LookSettings) -> Result<(), String> {
        let (now, problem) = self.look();
        if let Some(why) = problem { return Err(why) }
        if &now != before { return Err("conflict".into()) }
        self.set_look(after).map(drop)
    }

    fn theme_desk(&self) -> Option<&crate::Desk> {
        None
    }

    fn read_theme(&self) -> Result<ThemeSnapshot, ThemeError> {
        self.theme_desk().ok_or(ThemeError::Unavailable)?.read_theme()
    }

    fn edit_theme(&self, request: ThemeRequest) -> ThemeReceipt {
        match self.theme_desk() {
            Some(desk) => desk.edit_theme(request),
            None => ThemeReceipt::unavailable(),
        }
    }

    fn read_look(&self) -> Result<crate::LookSnapshot, crate::LookError> {
        Err(crate::LookError::Unavailable)
    }

    fn edit_look(
        &self,
        _original: &crate::LookSnapshot,
        _key: &str,
        _value: &app_kit::form::Value,
    ) -> crate::LookReceipt {
        crate::LookReceipt::unavailable()
    }

    fn reset_look(&self, _original: &crate::LookSnapshot, _key: &str) -> crate::LookReceipt {
        crate::LookReceipt::unavailable()
    }

    fn desktop(&self) -> (Saved, Option<String>);

    fn set_desktop(&self, settings: &Saved) -> Result<Option<PathBuf>, String>;

    fn set_desktop_from(&self, _original: &Saved, _proposed: &Saved) -> Result<crate::DesktopSave, String> {
        Err("desktop editing unavailable".to_owned())
    }

    fn set_desktop_moves_checked(
        &self,
        original: &Saved,
        proposed: &Saved,
        guard: DesktopMoveGuard<'_>,
    ) -> Result<(crate::DesktopSave, std::collections::BTreeSet<String>), String> {
        let desk = self.review_desk().ok_or("checked desktop moves unavailable")?;
        desk.save_desktop_moves_checked(original, proposed, guard)
    }

    fn desktop_before_cleanup(&self) -> (Saved, Option<String>) {
        self.desktop()
    }

    fn set_desktop_widget_from(
        &self,
        _original: &Saved,
        _proposed: &Saved,
        _expected: Option<&app_kernel::PluginState>,
    ) -> Result<crate::DesktopSave, String> {
        Ok(crate::DesktopSave::Conflict)
    }

    fn undo_desktop_widget_from(
        &self,
        _original: &Saved,
        _proposed: &Saved,
        _expected: &app_kernel::PluginState,
    ) -> Result<crate::DesktopSave, String> {
        Ok(crate::DesktopSave::Conflict)
    }

    fn set_desktop_card_from(
        &self,
        _original: &Saved,
        _proposed: &Saved,
        _id: &str,
        _expected: &app_kernel::PluginStates,
    ) -> Result<crate::DesktopSave, String> {
        Err("desktop card editing unavailable".to_owned())
    }

    fn set_desktop_card_checked(
        &self,
        original: &Saved,
        proposed: &Saved,
        id: &str,
        expected: &app_kernel::PluginStates,
        kernel: &std::sync::Weak<app_kernel::Kernel>,
        instance: &std::sync::Weak<()>,
    ) -> Result<crate::DesktopSave, String> {
        let Some(desk) = self.review_desk() else { return Ok(crate::DesktopSave::Conflict) };
        desk.save_desktop_card_checked(original, proposed, id, expected, kernel, instance)
    }

    fn tray(&self) -> (TraySettings, Option<String>);

    fn set_tray(&self, settings: &TraySettings) -> Result<Option<PathBuf>, String>;

    fn wings(&self) -> (WingSettings, Option<String>) {
        (WingSettings::default(), None)
    }

    fn set_wings(&self, _settings: &WingSettings) -> Result<Option<PathBuf>, String> {
        Ok(None)
    }

    fn open_apps(&self) -> Vec<app_shell_native::OpenApp> {
        Vec::new()
    }

    fn island_off(&self) -> bool {
        false
    }

    fn set_island_off(&self, _off: bool) -> Result<(), String> {
        Err("island switch unavailable".to_owned())
    }

    fn set_island_shown_from(&self, _original: bool, _proposed: bool) -> GeneralSave<bool> {
        GeneralSave::Failed(Some(!self.island_off()))
    }

    fn hover_plugins(&self) -> Vec<Offer> {
        Vec::new()
    }

    fn tray_cards(&self) -> Vec<Offer>;

    fn mac(&self) -> (MacSettings, Option<String>) {
        (MacSettings::default(), None)
    }

    fn set_mac(&self, _settings: &MacSettings) -> Result<Option<PathBuf>, String> {
        Ok(None)
    }

    fn language(&self) -> (Language, Option<String>);

    fn set_language(&self, language: Language) -> Result<Option<PathBuf>, String>;

    fn set_language_from(&self, _original: Language, _proposed: Language) -> GeneralSave<Language> {
        unsaved_language(self.language())
    }

    fn proxy(&self) -> (Proxy, Option<String>);

    fn set_proxy(&self, settings: &Proxy) -> Result<Option<PathBuf>, String>;

    fn set_proxy_password(&self, password: Option<&str>) -> Result<(), String>;

    fn set_at_login(&self, on: bool) -> Result<(), String>;

    fn login_saves(&self) -> Option<&crate::LoginSaves> {
        None
    }

    fn open_permission(&self, name: &str) -> Result<(), String>;

    fn watch_permissions(&self, tell: Tell) -> Option<Watching>;

    fn slow_permissions(&self) -> Option<Vec<(&'static str, State)>> {
        None
    }

    fn facts(&self) -> Facts;

    fn news(&self) -> Option<News> {
        self.facts().updates
    }

    fn fresh_facts(&self) -> crate::FreshFacts {
        crate::FreshFacts::read_only(self.facts())
    }

    fn fresh_facts_with_switches(&self) -> (crate::FreshFacts, crate::PluginSwitches) {
        (self.fresh_facts(), crate::PluginSwitches::default())
    }

    fn fresh_facts_with_commands(&self) -> (crate::FreshFacts, crate::PluginSwitches, crate::CommandKeys) {
        let (fresh, switches) = self.fresh_facts_with_switches();
        let keys = crate::CommandKeys::read_only(&fresh.facts.commands);
        (fresh, switches, keys)
    }

    fn apply_plugin_switch(
        &self,
        _expected: &app_kernel::SwitchSnapshot,
        _action: app_kernel::SwitchAction,
    ) -> crate::SwitchTask {
        Box::pin(async { Err(app_kernel::SwitchError::Unavailable) })
    }

    fn uninstall_checked(
        &self,
        _expected: &app_kernel::SwitchSnapshot,
        _keep_data: bool,
    ) -> crate::UninstallTask {
        Box::pin(async { Err(app_kernel::SwitchError::Unavailable) })
    }

    fn patch_plugin(
        &self,
        _plugin: &str,
        _expected: &crate::PluginSnapshot,
        _values: BTreeMap<String, Value>,
        _clear: std::collections::BTreeSet<String>,
    ) -> Result<crate::PluginSnapshot, crate::PluginPatchError> {
        Err(crate::PluginPatchError::Unavailable)
    }

    fn is_secret_kept(&self, _expected: &crate::PluginSnapshot, _key: &str) -> Result<bool, crate::SecretError> {
        Err(crate::SecretError::Unavailable)
    }

    fn keep_secret(&self, _expected: &crate::PluginSnapshot, _key: &str, _secret: Option<&str>) -> Result<(), crate::SecretError> {
        Err(crate::SecretError::Unavailable)
    }

    fn plugin_states(&self) -> Option<app_kernel::PluginStates> {
        None
    }

    fn set(&self, plugin: &str, key: &str, value: Option<Value>) -> Result<(), String>;

    fn choose_deputy(&self, plugin: Option<&str>) -> Result<(), String>;

    fn choose_hooks(&self, agent: &str, plugin: &str) -> Result<(), String>;

    fn let_phone_allow(&self, _public: &str, _may: bool) -> Result<(), String> {
        Ok(())
    }

    fn set_key(&self, plugin: &str, command: &str, key: Option<&str>) -> Result<(), String>;

    fn set_command_key(
        &self,
        _original: &crate::CommandKey,
        _key: Option<&str>,
    ) -> Result<app_kernel::KeyOutcome, app_kernel::KeyError> {
        Err(app_kernel::KeyError::Unavailable)
    }

    fn set_command_key_with_receipt(
        &self,
        original: &crate::CommandKey,
        key: Option<&str>,
    ) -> Result<(app_kernel::KeyOutcome, Option<crate::CommandKey>), app_kernel::KeyError> {
        original.snapshot()?;
        if let Some(desk) = self.review_desk() {
            return desk.write_command_key(original, key);
        }
        self.set_command_key(original, key).map(|outcome| (outcome, None))
    }

    fn act(&self, plugin: &str, act: Act) -> Doing;

    fn cancel_put(&self, _plugin: &str) {}

    fn fill_up(&self, _plugin: &str) {}

    fn picture(&self, _plugin: &str, _sha256: &str, _longest: u32) -> crate::PictureTask {
        Box::pin(async { None })
    }

    fn shop_with_offers(&self) -> Option<crate::OfferedShop> {
        None
    }

    fn node_manager(&self) -> Option<std::sync::Arc<dyn crate::NodeManager>> {
        None
    }

    fn page_program(&self) -> Option<std::sync::Arc<dyn crate::PageProgram>> {
        None
    }

    fn check_market(&self) -> Doing {
        Box::pin(async { Ok(()) })
    }

    fn update_by_itself(&self, _on: bool) -> Result<(), String> {
        Ok(())
    }

    fn pick_update(&self, _version: Option<String>) {}

    fn skip_update(&self, _version: Option<String>) -> Result<(), String> {
        Ok(())
    }

    fn snooze_update(&self, _version: String) {}

    fn open_update_dialog(&self) {}

    fn take_beta_updates(&self, _on: bool) -> Result<(), String> {
        Ok(())
    }

    fn take_betas(&self, _plugin: &str, _on: bool) -> Result<(), String> {
        Ok(())
    }

    fn search(&self, step: Step) -> Searching;

    fn report(&self, touched: bool) -> Reporting;

    fn copy_unrecorded(&self, text: &str) -> bool;

    fn request_quit(&self) -> bool {
        false
    }

    fn arrange_glance(&self) -> bool {
        false
    }

    fn reopen(&self, how: Reopen) -> Result<(), String>;
}
