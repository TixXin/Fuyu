mod bar_items;
mod behavior_edit;
pub(crate) mod card_origin;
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
pub(crate) mod preset;
pub(crate) mod save_issues;
mod secrets;
mod source;
mod updates;
mod wing_edit;
#[path = "fresh/themes/edit.rs"]
pub(crate) mod theme_edit;

pub use bar_items::{BarMove, BarMoveReceipt};
pub use behavior_edit::{BehaviorError, BehaviorReceipt, BehaviorRetry, BehaviorSave, BehaviorSnapshot, BehaviorUndo};
pub use desktop_edit::DesktopSave;
pub use login_edit::{LoginOutcome, LoginReceipt, LoginRequest, LoginSaves};
pub use look_edit::{LookError, LookReceipt, LookSave, LookSnapshot, LookUndo};
pub(crate) use look_edit::side as side_edit;
pub(crate) use look_edit::reset_all;
pub use notice_edit::{NoticeReceipt, NoticeSeconds, NoticeSnapshot, NoticeSourceState};
pub use secrets::{PluginSecrets, SecretError};

use std::{collections::{BTreeSet, HashSet}, sync::{Arc, Mutex, PoisonError}};

use app_kernel::{Kernel, Plugin, Preferences, Status};
use app_shell_core::arbiter::{attention::Demotion, notices::{DEMOTIONS, NOTICES}};
use app_shell_ui::restoration::Subscription;
use fuyu_api::Words;
use fuyu_system_desktop::permission::State;
use serde::Deserialize;
use serde_json::{Map, Value};

use offers::{home, offers, pages};

use crate::{
    Card, Grants, Helper, LoginItem, Phones, Seller, Updater,
    art::Art,
    commands::NotFree,
    proxy::ProxyPassword,
};

pub const PLAIN_PLUGINS: &str = "plain_plugins";
pub const PAGE_PLUGINS: &str = "page_plugins";
const ISLAND: &str = "island";
const ISLAND_DEMOTIONS: &str = "island_demotions";
const LOOK: &str = "look";
const LANGUAGE: &str = "language";
const DESKTOP: &str = "desktop";
const TRAY: &str = "tray";
const WINGS: &str = "wings";
const NO_MARKET: &str = "this copy has no market";
const NOT_READY: &str = "the plugins are not running";

struct RegisteredSeller {
    seller: Arc<dyn Seller>,
    reader: Option<crate::ShopReader>,
}

pub struct Desk {
    pub(crate) kept: Preferences,
    restoration: std::sync::OnceLock<Box<dyn Fn() -> Option<Subscription> + Send + Sync>>,
    save_issues: crate::SaveIssues,
    widget_targets: crate::widget_target::Openings,
    kernel: Mutex<Option<Arc<Kernel>>>,
    desktop_instances: card_origin::Registration,
    password: Mutex<Option<Arc<dyn ProxyPassword>>>,
    secrets: Mutex<Option<Arc<dyn PluginSecrets>>>,
    phones: Mutex<Option<Arc<dyn Phones>>>,
    not_free: Mutex<Vec<NotFree>>,
    login: std::sync::OnceLock<LoginSaves>,
    grants: Mutex<Option<Arc<dyn Grants>>>,
    granted_seen: Mutex<Option<Vec<(&'static str, State)>>>,
    helper: Mutex<Option<Arc<dyn Helper>>>,
    seller: Mutex<Option<RegisteredSeller>>,
    updates: updates::UpdateSlot,
    art: Art,
    notes: crate::developer::Notes,
    page_program: std::sync::OnceLock<Arc<dyn crate::PageProgram>>,
}

impl Desk {
    pub fn new(kept: Preferences) -> Self {
        Self {
            kept,
            restoration: Default::default(),
            save_issues: Default::default(),
            widget_targets: Default::default(),
            kernel: Mutex::new(None),
            desktop_instances: Default::default(),
            password: Mutex::new(None),
            secrets: Mutex::new(None),
            phones: Mutex::new(None),
            not_free: Mutex::default(),
            login: Default::default(),
            grants: Mutex::new(None),
            granted_seen: Mutex::new(None),
            helper: Mutex::new(None),
            seller: Mutex::new(None),
            updates: Default::default(),
            art: Default::default(),
            notes: Default::default(),
            page_program: Default::default(),
        }
    }

    pub fn native_pages_ready(&self, program: Arc<dyn crate::PageProgram>) {
        self.page_program.get_or_init(|| program);
    }

    pub fn update_dialog_ready(&self, open: impl Fn() + Send + Sync + 'static) { self.updates.set_dialog(open); }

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

    pub fn updates_ready(&self, updater: Arc<dyn Updater>) { self.updates.set_updater(updater); }
    fn updater(&self) -> Option<Arc<dyn Updater>> { self.updates.updater() }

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
        let mut current = self.kernel.lock().unwrap_or_else(PoisonError::into_inner);
        if current.as_ref().is_some_and(|old| !Arc::ptr_eq(old, &kernel)) {
            self.desktop_instances.clear();
        }
        *current = Some(kernel);
    }

    pub fn developer_notes(&self) -> crate::developer::Notes {
        self.notes.clone()
    }

    fn developer_tools(&self) -> crate::developer::Developer {
        crate::developer::Developer::new(self.plugin_kernel(), self.kept.clone(), self.notes.clone())
    }

    pub fn plugin_kernel(&self) -> Option<Arc<Kernel>> {
        self.kernel().ok()
    }

    pub(crate) fn save_desktop_card_checked(
        &self,
        original: &app_shell_core::desktop::settings::Saved,
        proposed: &app_shell_core::desktop::settings::Saved,
        id: &str,
        expected: &app_kernel::PluginStates,
        kernel: &std::sync::Weak<Kernel>,
        instance: &std::sync::Weak<()>,
    ) -> Result<DesktopSave, String> {
        desktop_edit::save_card_checked(self, original, proposed, id, expected, kernel, instance)
    }

    fn kernel(&self) -> Result<Arc<Kernel>, String> {
        let kernel = self.kernel.lock().unwrap_or_else(PoisonError::into_inner);
        kernel.clone().ok_or_else(|| NOT_READY.to_owned())
    }
}

fn named(id: &str) -> Words {
    Words::new(id.to_owned(), id.to_owned())
}

struct Picks {
    plain: BTreeSet<String>,
    paged: BTreeSet<String>,
    page_program: Option<Arc<dyn crate::PageProgram>>,
}

fn card(kernel: &Kernel, art: &Art, plugin: Plugin, settings: bool, on: &HashSet<Arc<str>>, picks: &Picks) -> Card {
    let manifest = plugin.manifest.as_deref();
    let part_of = manifest.and_then(|manifest| manifest.part_of()).map(str::to_owned);
    let page = manifest.and_then(|manifest| manifest.native_page_window())
        .filter(|page| page.native_page_fits().is_ok() && picks.page_program.as_ref().is_some_and(|program| program.lets(&plugin)));
    Card {
        runtime: plugin.runtime,
        title: manifest.map_or_else(|| named(&plugin.id), |manifest| manifest.title.clone()),
        summary: manifest.map_or_else(Words::default, |manifest| manifest.summary.clone()),
        icon: manifest.and_then(|manifest| art.icon(&plugin, manifest)),
        categories: manifest.map_or_else(Vec::new, |manifest| manifest.categories.clone()),
        settings,
        head_off: part_of.as_deref().is_some_and(|head| !on.contains(head)),
        part_of,
        web_window: manifest.is_some_and(|manifest| manifest.has_web_window()),
        has_native_page: page.is_some(),
        own_look: manifest.filter(|manifest| manifest.has_own_look()).map(|_| !picks.plain.contains(plugin.id.as_ref())),
        web_page: manifest.filter(|manifest| manifest.has_page_choice()).map(|_| picks.paged.contains(plugin.id.as_ref())),
        native_page: page.filter(|page| page.page_by_choice()).map(|_| picks.paged.contains(plugin.id.as_ref())),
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
    fn note_plugin(&self, part: &str, plugin: &str, is_in: bool) -> Result<(), String> {
        self.kept.edit(|parts| {
            let mut listed = match parts.get(part) {
                Some(saved) => BTreeSet::<String>::deserialize(saved).map_err(|error| error.to_string())?,
                None => BTreeSet::new(),
            };
            if is_in { listed.insert(plugin.to_owned()) } else { listed.remove(plugin) };
            parts.insert(part.to_owned(), serde_json::json!(listed));
            Ok(())
        })
    }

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
