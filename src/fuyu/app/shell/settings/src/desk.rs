mod bar_items;
mod behavior_edit;
pub(crate) mod command_edit;
mod desktop_edit;
mod general_edit;
mod granted;
pub(crate) mod island_edit;
mod login_edit;
mod look_edit;
mod notice_edit;
mod offers;
pub(crate) mod plugin_patch;
pub(crate) mod plugin_switch;
#[cfg(test)]
mod plugin_state;
pub(crate) mod save_issues;
mod secrets;
#[path = "fresh/themes/edit.rs"]
pub(crate) mod theme_edit;

pub use bar_items::{BarMove, BarMoveReceipt};
pub use behavior_edit::{BehaviorError, BehaviorReceipt, BehaviorRetry, BehaviorSave, BehaviorSnapshot, BehaviorUndo};
pub use desktop_edit::DesktopSave;
pub use login_edit::{LoginOutcome, LoginReceipt, LoginRequest, LoginSaves};
pub use look_edit::{LookError, LookReceipt, LookSave, LookSnapshot, LookUndo};
pub use notice_edit::{NoticeReceipt, NoticeSeconds, NoticeSnapshot, NoticeSourceState};
pub use secrets::{PluginSecrets, SecretError};

use std::{
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use app_kernel::{About, Kernel, Plugin, Preferences, Status, Verdict, Why};
use app_kit::{has_icon, icon::IconSource};
use app_shell_core::{
    arbiter::{attention::Demotion, notices::{DEMOTIONS, Demotions, NOTICES, Notices}},
    settings::{IslandSettings, Language, LookSettings},
    desktop::settings::Saved,
    tray::TraySettings,
    wing::{Side, WingEdge, WingSettings},
};
use app_shell_ui::restoration::Subscription;
use fuyu_api::{Manifest, Point, Words};
use fuyu_system_desktop::permission::State;
use serde_json::{Map, Value};

use offers::{home, offers, pages, tray_offers};

use crate::{
    Act, Answer, Card, Doing, Facts, Grants, Helper, LoginItem, MacSettings, Offer, Phones, Reopen,
    Reporting, Searching, Seller, Source, Step, Store, Tell, Updater, Watching,
    commands::NotFree,
    proxy::{Proxy, ProxyPassword},
};

const ISLAND: &str = "island";
const ISLAND_DEMOTIONS: &str = "island_demotions";
const LOOK: &str = "look";
const LANGUAGE: &str = "language";
const DESKTOP: &str = "desktop";
const TRAY: &str = "tray";
const WINGS: &str = "wings";
const MAC: &str = "mac";
const PROXY: &str = "proxy";
const BIGGEST_ICON: u64 = 1 << 20;
const NO_MARKET: &str = "this copy has no market";
const NOT_READY: &str = "the plugins are not running";
const NO_LOGIN_ITEM: &str = "this copy cannot open at login";
const NO_HELPER: &str = "this copy cannot reopen itself";
const NO_PASSWORDS: &str = "there is nowhere to keep a password";
const NO_PHONES: &str = "there is nowhere to keep which phones may allow";
const NO_GRANTS: &str = "this copy cannot open the system settings";

struct RegisteredSeller {
    seller: Arc<dyn Seller>,
    reader: Option<crate::ShopReader>,
}

pub struct Desk {
    kept: Preferences,
    restoration: std::sync::OnceLock<Box<dyn Fn() -> Option<Subscription> + Send + Sync>>,
    save_issues: crate::SaveIssues,
    widget_targets: crate::widget_target::Openings,
    kernel: Mutex<Option<Arc<Kernel>>>,
    password: Mutex<Option<Arc<dyn ProxyPassword>>>,
    secrets: Mutex<Option<Arc<dyn PluginSecrets>>>,
    phones: Mutex<Option<Arc<dyn Phones>>>,
    not_free: Mutex<Vec<NotFree>>,
    login: std::sync::OnceLock<LoginSaves>,
    grants: Mutex<Option<Arc<dyn Grants>>>,
    granted_seen: Mutex<Option<Vec<(&'static str, State)>>>,
    helper: Mutex<Option<Arc<dyn Helper>>>,
    seller: Mutex<Option<RegisteredSeller>>,
    updater: Mutex<Option<Arc<dyn Updater>>>,
}

impl Desk {
    pub fn new(kept: Preferences) -> Self {
        Self {
            kept,
            restoration: Default::default(),
            save_issues: Default::default(),
            widget_targets: Default::default(),
            kernel: Mutex::new(None),
            password: Mutex::new(None),
            secrets: Mutex::new(None),
            phones: Mutex::new(None),
            not_free: Mutex::default(),
            login: Default::default(),
            grants: Mutex::new(None),
            granted_seen: Mutex::new(None),
            helper: Mutex::new(None),
            seller: Mutex::new(None),
            updater: Mutex::new(None),
        }
    }

    pub fn restoration_ready(&self, subscribe: impl Fn() -> Option<Subscription> + Send + Sync + 'static) {
        self.restoration.get_or_init(|| Box::new(subscribe));
    }

    pub fn passwords_ready(&self, password: Arc<dyn ProxyPassword>) {
        *self.password.lock().unwrap_or_else(PoisonError::into_inner) = Some(password);
    }

    fn password(&self) -> Option<Arc<dyn ProxyPassword>> {
        let password = self.password.lock().unwrap_or_else(PoisonError::into_inner);
        password.clone()
    }

    pub fn phones_ready(&self, phones: Arc<dyn Phones>) {
        *self.phones.lock().unwrap_or_else(PoisonError::into_inner) = Some(phones);
    }

    fn phones(&self) -> Option<Arc<dyn Phones>> {
        let phones = self.phones.lock().unwrap_or_else(PoisonError::into_inner);
        phones.clone()
    }

    pub fn login_ready(&self, item: Arc<dyn LoginItem>) {
        self.login.get_or_init(|| LoginSaves::new(Arc::clone(&item))).install(item);
    }

    fn login(&self) -> Option<&LoginSaves> {
        self.login.get()
    }

    pub fn permissions_ready(&self, grants: Arc<dyn Grants>) {
        *self.grants.lock().unwrap_or_else(PoisonError::into_inner) = Some(grants);
    }

    fn grants(&self) -> Option<Arc<dyn Grants>> {
        let grants = self.grants.lock().unwrap_or_else(PoisonError::into_inner);
        grants.clone()
    }

    pub fn helper_ready(&self, helper: Arc<dyn Helper>) {
        *self.helper.lock().unwrap_or_else(PoisonError::into_inner) = Some(helper);
    }

    fn helper(&self) -> Option<Arc<dyn Helper>> {
        let helper = self.helper.lock().unwrap_or_else(PoisonError::into_inner);
        helper.clone()
    }

    pub fn updates_ready(&self, updater: Arc<dyn Updater>) {
        *self.updater.lock().unwrap_or_else(PoisonError::into_inner) = Some(updater);
    }

    fn updater(&self) -> Option<Arc<dyn Updater>> {
        self.updater.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn market_ready(&self, seller: Arc<dyn Seller>) {
        let reader = Arc::clone(&seller).shop_reader();
        *self.seller.lock().unwrap_or_else(PoisonError::into_inner) = Some(RegisteredSeller { seller, reader });
    }

    fn seller(&self) -> Result<Arc<dyn Seller>, String> {
        let seller = self.seller.lock().unwrap_or_else(PoisonError::into_inner);
        seller.as_ref().map(|entry| Arc::clone(&entry.seller)).ok_or_else(|| NO_MARKET.to_owned())
    }

    pub fn keys_not_free(&self, all: Vec<NotFree>) {
        *self.not_free.lock().unwrap_or_else(PoisonError::into_inner) = all;
    }

    pub fn ready(&self, kernel: Arc<Kernel>) {
        *self.kernel.lock().unwrap_or_else(PoisonError::into_inner) = Some(kernel);
    }

    pub fn plugin_kernel(&self) -> Option<Arc<Kernel>> {
        self.kernel().ok()
    }

    fn kernel(&self) -> Result<Arc<Kernel>, String> {
        let kernel = self.kernel.lock().unwrap_or_else(PoisonError::into_inner);
        kernel.clone().ok_or_else(|| NOT_READY.to_owned())
    }
}

fn named(id: &str) -> Words {
    Words::new(id.to_owned(), id.to_owned())
}

fn icon(folder: &Path, manifest: &Manifest) -> Option<IconSource> {
    if has_icon(&manifest.icon) {
        return Some(IconSource::Name(manifest.icon.clone().into()));
    }
    let relative = Path::new(&manifest.icon);
    let inside = relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    let file = folder.join(relative);
    let small =
        std::fs::metadata(&file).is_ok_and(|meta| meta.is_file() && meta.len() <= BIGGEST_ICON);
    let is_svg = relative
        .extension()
        .is_some_and(|ending| ending.eq_ignore_ascii_case("svg"));
    (inside && small && is_svg)
        .then(|| std::fs::read(file).ok())
        .flatten()
        .map(|bytes| IconSource::Svg(bytes.into()))
}

fn card(kernel: &Kernel, plugin: Plugin, settings: bool) -> Card {
    let manifest = plugin.manifest.as_deref();
    Card {
        runtime: plugin.runtime,
        title: manifest.map_or_else(|| named(&plugin.id), |manifest| manifest.title.clone()),
        summary: manifest.map_or_else(Words::default, |manifest| manifest.summary.clone()),
        icon: manifest.and_then(|manifest| icon(&plugin.folder, manifest)),
        categories: manifest.map_or_else(Vec::new, |manifest| manifest.categories.clone()),
        settings,
        services: manifest.map_or_else(Vec::new, |m| kernel.resolve_services(&m.uses)),
        traces: kernel.traces(&plugin.id),
        plugin: plugin.id.to_string(),
        version: plugin.version,
        status: plugin.status,
        slowed: plugin.slowed,
        official: plugin.official,
    }
}

pub(crate) fn available(plugin: &Plugin) -> bool {
    app_kernel::supports_runtime(plugin.runtime) && !matches!(plugin.status, Status::Off { .. })
}

fn demotion_records(parts: &mut Map<String, Value>) -> Result<&mut Map<String, Value>, String> {
    if !parts.contains_key(DEMOTIONS) {
        let saved = parts.get(ISLAND_DEMOTIONS).cloned().unwrap_or_else(|| Value::Object(Map::new()));
        parts.insert(DEMOTIONS.to_owned(), saved);
    }
    parts.get_mut(DEMOTIONS).and_then(Value::as_object_mut).ok_or_else(|| "invalid notice demotions".to_owned())
}

impl Desk {
    pub fn remember_demotion(&self, plugin: &str, demotion: Demotion) -> Result<(), String> {
        self.kept.edit(|parts| {
            let records = demotion_records(parts)?;
            records.insert(plugin.to_owned(), serde_json::to_value(demotion).map_err(|e| e.to_string())?);
            Ok(())
        })
    }

    pub fn toggle_notices(&self) -> Result<(), String> {
        self.kept.edit(|parts| {
            let settings = parts.entry(NOTICES).or_insert_with(|| Value::Object(Default::default()));
            let settings = settings.as_object_mut().ok_or("invalid notice settings")?;
            let paused = match settings.get("paused") {
                Some(value) => value.as_bool().ok_or("invalid notice pause")?,
                None => false,
            };
            settings.insert("paused".to_owned(), Value::Bool(!paused));
            Ok(())
        })
    }
}

impl Source for Desk {
    fn open_apps(&self) -> Vec<app_shell_native::OpenApp> {
        app_shell_native::open_apps()
    }

    fn restoration(&self) -> Option<Subscription> {
        let subscribe = self.restoration.get()?;
        subscribe()
    }

    fn save_issues(&self) -> Option<crate::SaveIssues> {
        Some(self.save_issues.clone())
    }

    fn review_desk(&self) -> Option<&Desk> { Some(self) }

    fn backups(&self) -> Option<crate::backups::Backups> {
        Some(crate::backups::Backups::new(self.plugin_kernel()))
    }

    fn widget_targets(&self) -> Option<&crate::widget_target::Openings> {
        Some(&self.widget_targets)
    }

    fn notices(&self) -> (Notices, Option<String>) {
        notice_edit::notices(&self.kept)
    }

    fn set_notices(&self, notices: &Notices) -> Result<Option<PathBuf>, String> {
        self.kept.replace(NOTICES, &notices.clone().cleaned())
    }

    fn edit_notices(
        &self,
        original: &Notices,
        edit: &crate::NoticeEdit,
    ) -> Result<crate::NoticeSave, crate::NoticeSaveError> {
        notice_edit::legacy(self, original, edit)
    }

    fn notice_snapshot(&self) -> Option<NoticeSnapshot> {
        notice_edit::snapshot(self)
    }

    fn edit_notices_from(
        &self,
        original: &NoticeSnapshot,
        edit: &crate::NoticeEdit,
    ) -> Result<crate::NoticeSave, crate::NoticeSaveError> {
        notice_edit::guarded(self, original, edit)
    }

    fn edit_notices_with_receipt(
        &self,
        original: &NoticeSnapshot,
        edit: &crate::NoticeEdit,
    ) -> NoticeReceipt {
        Desk::edit_notices_with_receipt(self, original, edit)
    }

    fn notice_sources(&self) -> Vec<Offer> {
        self.kernel().map(|kernel| offers(&kernel.plugins(), Point::Banner)).unwrap_or_default()
    }

    fn notice_demotions(&self) -> Demotions {
        match self.kept.get::<Demotions>(DEMOTIONS) {
            Ok(Some(records)) => records,
            Ok(None) => self.kept.read::<Demotions>(ISLAND_DEMOTIONS).0,
            Err(_) => self.kept.read::<Demotions>(DEMOTIONS).0,
        }
    }

    fn restore_notice(&self, plugin: &str) -> Result<(), String> {
        self.kept.edit(|parts| {
            demotion_records(parts)?.remove(plugin);
            Ok(())
        })
    }

    fn island_off(&self) -> bool {
        self.kept.get("island_off").ok().flatten().unwrap_or(false)
    }

    fn set_island_off(&self, off: bool) -> Result<(), String> {
        self.kept.set("island_off", &off)
    }

    fn set_island_shown_from(&self, original: bool, proposed: bool) -> crate::GeneralSave<bool> {
        general_edit::visibility(&self.kept, original, proposed)
    }

    fn hover_plugins(&self) -> Vec<Offer> {
        let Ok(kernel) = self.kernel() else { return Vec::new() };
        kernel.plugins().iter().filter(|plugin| available(plugin)).filter_map(|plugin| {
            let manifest = plugin.manifest.as_ref()?;
            manifest.points.iter().any(|entry| entry.kind == Point::Hover).then(|| Offer {
                key: plugin.id.to_string(),
                title: manifest.title.clone(),
                from: manifest.title.clone(),
            })
        }).collect()
    }

    fn island(&self) -> (IslandSettings, Option<String>) {
        let (kept, trouble) = self.kept.read::<IslandSettings>(ISLAND);
        (kept.cleaned(), trouble)
    }

    fn set_island(&self, settings: &IslandSettings) -> Result<Option<PathBuf>, String> {
        self.kept.replace(ISLAND, settings)
    }

    fn island_snapshot(&self) -> crate::IslandSnapshot {
        island_edit::read(self)
    }

    fn edit_island(&self, edit: &crate::IslandEdit) -> Result<Option<PathBuf>, crate::IslandError> {
        island_edit::save(self, edit)
    }

    fn read_behavior(&self) -> Result<BehaviorSnapshot, BehaviorError> {
        behavior_edit::read(&self.kept)
    }

    fn edit_behavior(
        &self,
        original: &BehaviorSnapshot,
        key: &str,
        value: &app_kit::form::Value,
    ) -> BehaviorReceipt {
        behavior_edit::save(&self.kept, original, key, Some(value))
    }

    fn reset_behavior(&self, original: &BehaviorSnapshot, key: &str) -> BehaviorReceipt {
        behavior_edit::save(&self.kept, original, key, None)
    }

    fn set_bar_items(
        &self,
        original: &[app_shell_core::bar::items::Placement],
        proposed: &[app_shell_core::bar::items::Placement],
    ) -> Result<crate::BarItemsSave, String> {
        bar_items::save(&self.kept, original, proposed)
    }

    fn reset_bar_item(
        &self,
        original: &[app_shell_core::bar::items::Placement],
        id: &str,
    ) -> Result<crate::BarItemsSave, String> {
        bar_items::reset_item(&self.kept, original, id)
    }

    fn reset_all_bar_items(
        &self,
        original: &[app_shell_core::bar::items::Placement],
    ) -> Result<crate::BarItemsSave, String> {
        bar_items::reset_all(&self.kept, original)
    }

    fn undo_bar_item_move(
        &self,
        saved: &[app_shell_core::bar::items::Placement],
        before: &[app_shell_core::bar::items::Placement],
        id: &str,
    ) -> Result<crate::BarItemsSave, String> {
        bar_items::undo_move(&self.kept, saved, before, id)
    }

    fn save_bar_move(
        &self,
        plan: &BarMove,
        offered: &[app_shell_core::bar::items::Offered],
    ) -> Result<crate::BarMoveSave, String> {
        bar_items::confirm(&self.kept, plan, offered)
    }

    fn arrange_bar(&self, original: &[app_shell_core::bar::items::Placement], proposed: &[app_shell_core::bar::items::Placement]) -> Result<crate::BarMoveSave, String> {
        bar_items::replace(&self.kept, original, proposed)
    }

    fn clear_bar_items(&self, original: &[app_shell_core::bar::items::Placement], ids: &[String]) -> Result<crate::BarMoveSave, String> {
        bar_items::clear(&self.kept, original, ids)
    }

    fn look(&self) -> (LookSettings, Option<String>) {
        let (kept, trouble) = self.kept.read::<LookSettings>(LOOK);
        (kept.cleaned(), trouble)
    }

    fn set_look(&self, settings: &LookSettings) -> Result<Option<PathBuf>, String> {
        self.kept.replace(LOOK, settings)
    }

    fn change_look(&self, before: &LookSettings, after: &LookSettings) -> Result<(), String> {
        look_edit::change(&self.kept, before, after)
    }

    fn read_look(&self) -> Result<LookSnapshot, LookError> {
        look_edit::read(&self.kept)
    }

    fn read_theme(&self) -> Result<theme_edit::ThemeSnapshot, theme_edit::ThemeError> { Desk::read_theme(self) }

    fn edit_theme(&self, request: theme_edit::ThemeRequest) -> theme_edit::ThemeReceipt { Desk::edit_theme(self, request) }

    fn edit_look(
        &self,
        original: &LookSnapshot,
        key: &str,
        value: &app_kit::form::Value,
    ) -> LookReceipt {
        look_edit::save(&self.kept, original, key, Some(value))
    }

    fn reset_look(&self, original: &LookSnapshot, key: &str) -> LookReceipt {
        look_edit::save(&self.kept, original, key, None)
    }

    fn desktop(&self) -> (Saved, Option<String>) {
        let (kept, trouble) = self.kept.read::<Saved>(DESKTOP);
        (kept.cleaned(), trouble)
    }

    fn set_desktop(&self, settings: &Saved) -> Result<Option<PathBuf>, String> {
        self.kept.replace(DESKTOP, settings)
    }

    fn set_desktop_from(&self, original: &Saved, proposed: &Saved) -> Result<DesktopSave, String> {
        desktop_edit::save(&self.kept, original, proposed)
    }

    fn desktop_before_cleanup(&self) -> (Saved, Option<String>) {
        self.kept.read(DESKTOP)
    }

    fn set_desktop_widget_from(
        &self,
        original: &Saved,
        proposed: &Saved,
        expected: Option<&app_kernel::PluginState>,
    ) -> Result<DesktopSave, String> {
        let Some(kernel) = self.plugin_kernel() else { return Ok(DesktopSave::Conflict) };
        desktop_edit::save_widget(&self.kept, &kernel, original, proposed, expected)
    }

    fn undo_desktop_widget_from(&self, original: &Saved, proposed: &Saved, expected: &app_kernel::PluginState) -> Result<DesktopSave, String> {
        desktop_edit::save_undo(self, original, proposed, expected)
    }
    fn set_desktop_card_from(&self, original: &Saved, proposed: &Saved, id: &str, expected: &app_kernel::PluginStates) -> Result<DesktopSave, String> {
        desktop_edit::save_card(self, original, proposed, id, expected)
    }
    fn tray(&self) -> (TraySettings, Option<String>) {
        let (kept, trouble) = self.kept.read::<TraySettings>(TRAY);
        (kept.cleaned(), trouble)
    }

    fn set_tray(&self, settings: &TraySettings) -> Result<Option<PathBuf>, String> {
        self.kept.replace(TRAY, settings)
    }

    fn wings(&self) -> (WingSettings, Option<String>) {
        let (kept, trouble) = self.kept.read::<WingSettings>(WINGS);
        (kept.cleaned(), trouble)
    }

    fn set_wings(&self, settings: &WingSettings) -> Result<Option<PathBuf>, String> {
        let (kept, _) = self.wings();
        let mut settings = settings.clone();
        for edge in WingEdge::BOTH {
            let on = settings.side(edge).on;
            *settings.side_mut(edge) = Side {
                on,
                ..kept.side(edge).clone()
            };
        }
        self.kept.replace(WINGS, &settings)
    }

    fn tray_cards(&self) -> Vec<Offer> {
        let Ok(kernel) = self.kernel() else {
            return Vec::new();
        };
        tray_offers(&kernel.plugins())
    }

    fn language(&self) -> (Language, Option<String>) {
        self.kept.read(LANGUAGE)
    }

    fn mac(&self) -> (MacSettings, Option<String>) {
        self.kept.read(MAC)
    }

    fn set_mac(&self, settings: &MacSettings) -> Result<Option<PathBuf>, String> {
        self.kept.replace(MAC, settings)
    }

    fn set_language(&self, language: Language) -> Result<Option<PathBuf>, String> {
        self.kept.replace(LANGUAGE, &language)
    }

    fn set_language_from(&self, original: Language, proposed: Language) -> crate::GeneralSave<Language> {
        general_edit::language(&self.kept, original, proposed)
    }

    fn proxy(&self) -> (Proxy, Option<String>) {
        self.kept.read(PROXY)
    }

    fn set_proxy(&self, settings: &Proxy) -> Result<Option<PathBuf>, String> {
        self.kept.replace(PROXY, settings)
    }

    fn set_proxy_password(&self, password: Option<&str>) -> Result<(), String> {
        self.password().ok_or(NO_PASSWORDS)?.keep(password)
    }

    fn set_at_login(&self, on: bool) -> Result<(), String> {
        self.login().ok_or(NO_LOGIN_ITEM)?.set(on)
    }

    fn login_saves(&self) -> Option<&LoginSaves> {
        self.login()
    }

    fn open_permission(&self, name: &str) -> Result<(), String> {
        self.grants().ok_or(NO_GRANTS)?.open(name)
    }

    fn watch_permissions(&self, tell: Tell) -> Option<Watching> {
        Some(self.grants()?.watch(tell))
    }

    fn slow_permissions(&self) -> Option<Vec<(&'static str, State)>> {
        self.granted_again()
    }

    fn plugin_states(&self) -> Option<app_kernel::PluginStates> {
        self.kernel().ok().map(|kernel| kernel.plugin_states())
    }

    fn facts(&self) -> Facts {
        self.facts_with(|kernel, plugins| crate::store::read_entries(plugins, |id| kernel.settings(id)))
    }

    fn fresh_facts(&self) -> crate::FreshFacts {
        plugin_patch::read(self)
    }

    fn fresh_facts_with_switches(&self) -> (crate::FreshFacts, crate::PluginSwitches) {
        plugin_switch::read(self)
    }

    fn fresh_facts_with_commands(&self) -> (crate::FreshFacts, crate::PluginSwitches, crate::CommandKeys) {
        command_edit::read(self)
    }

    fn apply_plugin_switch(
        &self,
        expected: &app_kernel::SwitchSnapshot,
        action: app_kernel::SwitchAction,
    ) -> crate::SwitchTask {
        plugin_switch::apply(self, expected, action)
    }

    fn uninstall_checked(
        &self,
        expected: &app_kernel::SwitchSnapshot,
        keep_data: bool,
    ) -> crate::UninstallTask {
        plugin_switch::uninstall_checked(self, expected, keep_data)
    }

    fn patch_plugin(
        &self,
        plugin: &str,
        expected: &crate::PluginSnapshot,
        values: std::collections::BTreeMap<String, Value>,
        clear: std::collections::BTreeSet<String>,
    ) -> Result<crate::PluginSnapshot, crate::PluginPatchError> {
        plugin_patch::save(self, plugin, expected, values, clear)
    }

    fn is_secret_kept(&self, expected: &crate::PluginSnapshot, key: &str) -> Result<bool, SecretError> {
        self.holds_secret(expected, key)
    }

    fn keep_secret(&self, expected: &crate::PluginSnapshot, key: &str, secret: Option<&str>) -> Result<(), SecretError> {
        self.store_secret(expected, key, secret)
    }

    fn set(&self, plugin: &str, key: &str, value: Option<Value>) -> Result<(), String> {
        Store::write(&*self.kernel()?, plugin, key, value)
    }

    fn choose_deputy(&self, plugin: Option<&str>) -> Result<(), String> {
        Kernel::choose_deputy(&*self.kernel()?, plugin)
    }

    fn choose_hooks(&self, agent: &str, plugin: &str) -> Result<(), String> {
        Store::choose_hooks(&*self.kernel()?, agent, plugin)
    }

    fn let_phone_allow(&self, public: &str, may: bool) -> Result<(), String> {
        self.phones().ok_or(NO_PHONES)?.let_allow(public, may)
    }

    fn set_key(&self, plugin: &str, command: &str, key: Option<&str>) -> Result<(), String> {
        self.kernel()?.set_key(plugin, command, key)
    }

    fn set_command_key(
        &self,
        original: &crate::CommandKey,
        key: Option<&str>,
    ) -> Result<app_kernel::KeyOutcome, app_kernel::KeyError> {
        let kernel = self.plugin_kernel().ok_or(app_kernel::KeyError::Unavailable)?;
        kernel.set_key_if(original.snapshot()?, key)
    }

    fn act(&self, plugin: &str, act: Act) -> Doing {
        let (kernel, seller, plugin) = (self.kernel(), self.seller(), plugin.to_owned());
        Box::pin(async move {
            let kernel = kernel?;
            match act {
                Act::Put { also_moved } => seller?.put(&plugin, also_moved).await,
                Act::ClearTrail => {
                    kernel.trail().clear(&plugin);
                    Ok(())
                }
                Act::TurnOn => {
                    kernel.turn_on(&plugin).await?;
                    if let Ok(seller) = seller {
                        seller.turned_on();
                    }
                    Ok(())
                }
                Act::TurnOff => kernel.turn_off(&plugin, Why::User).await,
                Act::Uninstall { keep_data } => kernel.uninstall(&plugin, keep_data).await,
            }
        })
    }

    fn shop_with_offers(&self) -> Option<crate::OfferedShop> {
        let reader = self.seller.lock().unwrap_or_else(PoisonError::into_inner).as_ref()?.reader.clone()?;
        Some(reader.read())
    }

    fn node_manager(&self) -> Option<Arc<dyn crate::NodeManager>> {
        self.seller().ok()?.node_manager()
    }

    fn check_market(&self) -> Doing {
        let seller = self.seller();
        Box::pin(async move { seller?.check().await })
    }

    fn update_by_itself(&self, on: bool) -> Result<(), String> {
        self.seller()?.update_by_itself(on)
    }

    fn pick_update(&self, version: Option<String>) {
        if let Some(updater) = self.updater() {
            updater.pick(version);
        }
    }

    fn take_beta_updates(&self, on: bool) -> Result<(), String> {
        self.updater().map_or(Ok(()), |updater| updater.take_betas(on))
    }

    fn take_betas(&self, plugin: &str, on: bool) -> Result<(), String> {
        self.seller()?.take_betas(plugin, on)
    }

    fn search(&self, step: Step) -> Searching {
        let kernel = self.kernel();
        Box::pin(async move {
            let kernel = kernel?;
            let verdict = match step {
                Step::Begin => return kernel.begin_hunt().await.map(|_| Answer::Looking),
                Step::Stop => return kernel.end_hunt().await.map(|()| Answer::Stopped),
                Step::StillThere => kernel.answer_hunt(true).await?,
                Step::Gone => kernel.answer_hunt(false).await?,
            };
            Ok(match verdict {
                Verdict::Again(_) => Answer::Looking,
                Verdict::Found(plugin) => Answer::Found(plugin),
                Verdict::NoPlugin => Answer::NoPlugin,
            })
        })
    }

    fn report(&self, touched: bool) -> Reporting {
        let (kernel, helper) = (self.kernel().ok(), self.helper());
        Box::pin(async move {
            let version = helper.as_ref().map(|helper| helper.version());
            let log = helper.map(|helper| helper.log());
            let logs: Vec<&Path> = log.iter().map(PathBuf::as_path).collect();
            let about = About {
                version: version.as_deref().unwrap_or_default(),
                logs: &logs,
                touched,
            };
            match kernel {
                Some(kernel) => kernel.diagnostics(about).await,
                None => about.without_plugins(),
            }
        })
    }

    fn copy_unrecorded(&self, text: &str) -> bool {
        self.helper()
            .is_some_and(|helper| helper.copy_unrecorded(text))
    }

    fn request_quit(&self) -> bool {
        self.helper().is_some_and(|helper| helper.request_quit())
    }

    fn reopen(&self, how: Reopen) -> Result<(), String> {
        self.helper().ok_or(NO_HELPER)?.reopen(how);
        Ok(())
    }
}
