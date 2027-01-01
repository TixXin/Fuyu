use std::{
    path::{Path, PathBuf},
    sync::{Arc, PoisonError},
};

use app_kernel::{About, Kernel, Verdict, Why};
use app_shell_core::{
    arbiter::form::Preset,
    arbiter::notices::{DEMOTIONS, Demotions, NOTICES, Notices},
    bar::items::{Offered, Placement},
    settings::{IslandSettings, Language, LookSettings},
    desktop::settings::Saved,
    tray::TraySettings,
    wing::WingSettings,
};
use app_shell_ui::restoration::Subscription;
use fuyu_api::Point;
use fuyu_system_desktop::permission::State;
use serde_json::Value;

use super::{
    BarMove, BehaviorError, BehaviorReceipt, BehaviorSnapshot, DESKTOP, Desk, DesktopSave, ISLAND, ISLAND_DEMOTIONS,
    LANGUAGE, LOOK, LoginSaves, LookError, LookReceipt, LookSnapshot, NoticeReceipt, NoticeSnapshot, SecretError,
    TRAY, WINGS, available, bar_items, behavior_edit, command_edit, demotion_records, desktop_edit, general_edit,
    island_edit, look_edit, notice_edit,
    offers::{offers, tray_offers},
    plugin_patch, plugin_switch, theme_edit, wing_edit,
};
use crate::{
    Act, Answer, BarItemsSave, BarMoveSave, Doing, Facts, MacSettings, Offer, Reopen, Reporting, Searching, Source,
    Step, Store, Tell, Watching, proxy::Proxy,
};

const MAC: &str = "mac";
const PROXY: &str = "proxy";
const NO_LOGIN_ITEM: &str = "this copy cannot open at login";
const NO_HELPER: &str = "this copy cannot reopen itself";
const NO_PASSWORDS: &str = "there is nowhere to keep a password";
const NO_PHONES: &str = "there is nowhere to keep which phones may allow";
const NO_GRANTS: &str = "this copy cannot open the system settings";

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

    fn developer(&self) -> Option<crate::developer::Developer> {
        Some(self.developer_tools())
    }

    fn backups(&self) -> Option<crate::backups::Backups> {
        Some(crate::backups::Backups::new(self.plugin_kernel()))
    }

    fn widget_targets(&self) -> Option<&crate::widget_target::Openings> {
        Some(&self.widget_targets)
    }

    fn set_own_look(&self, plugin: &str, on: bool) -> Result<(), String> {
        self.note_plugin(super::PLAIN_PLUGINS, plugin, !on)
    }

    fn set_web_page(&self, plugin: &str, on: bool) -> Result<(), String> {
        self.note_plugin(super::PAGE_PLUGINS, plugin, on)
    }

    fn notices(&self) -> (Notices, Option<String>) {
        notice_edit::notices(&self.kept)
    }

    fn set_notices(&self, notices: &Notices) -> Result<Option<PathBuf>, String> {
        self.kept.replace(NOTICES, &notices.clone().cleaned().stored())
    }

    fn wear_preset(&self, preset: Preset) -> Result<(), String> {
        super::preset::wear(&self.kept, preset)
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

    fn edit_island_with_receipt(&self, edit: &crate::IslandEdit) -> crate::IslandReceipt {
        Desk::edit_island_with_receipt(self, edit)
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

    fn set_bar_items(&self, original: &[Placement], proposed: &[Placement]) -> Result<BarItemsSave, String> {
        bar_items::save(&self.kept, original, proposed)
    }

    fn reset_bar_item(&self, original: &[Placement], id: &str) -> Result<BarItemsSave, String> {
        bar_items::reset_item(&self.kept, original, id)
    }

    fn reset_all_bar_items(&self, original: &[Placement]) -> Result<BarItemsSave, String> {
        bar_items::reset_all(&self.kept, original)
    }

    fn undo_bar_item_move(
        &self,
        saved: &[Placement],
        before: &[Placement],
        id: &str,
    ) -> Result<BarItemsSave, String> {
        bar_items::undo_move(&self.kept, saved, before, id)
    }

    fn save_bar_move(&self, plan: &BarMove, offered: &[Offered]) -> Result<BarMoveSave, String> {
        bar_items::confirm(&self.kept, plan, offered)
    }

    fn arrange_bar(&self, original: &[Placement], proposed: &[Placement]) -> Result<BarMoveSave, String> {
        bar_items::replace(&self.kept, original, proposed)
    }

    fn clear_bar_items(&self, original: &[Placement], ids: &[String]) -> Result<BarMoveSave, String> {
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
        wing_edit::save(&self.kept, settings)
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
        self.facts_with(|kernel, plugins| crate::store::read_entries(plugins, &self.art, |id| kernel.settings(id)))
    }

    fn news(&self) -> Option<crate::News> {
        self.updater().map(|updater| updater.news())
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

    fn fill_up(&self, plugin: &str) {
        if let Ok(seller) = self.seller() { seller.fill_up(plugin); }
    }

    fn cancel_put(&self, plugin: &str) {
        if let Ok(seller) = self.seller() { seller.cancel_put(plugin); }
    }

    fn picture(&self, plugin: &str, sha256: &str, longest: u32) -> crate::PictureTask {
        match self.seller() {
            Ok(seller) => seller.picture(plugin, sha256, longest),
            Err(_) => Box::pin(async { None }),
        }
    }

    fn shop_with_offers(&self) -> Option<crate::OfferedShop> {
        let reader = self.seller.lock().unwrap_or_else(PoisonError::into_inner).as_ref()?.reader.clone()?;
        Some(reader.read())
    }

    fn node_manager(&self) -> Option<Arc<dyn crate::NodeManager>> {
        self.seller().ok()?.node_manager()
    }

    fn page_program(&self) -> Option<Arc<dyn crate::PageProgram>> {
        self.page_program.get().cloned()
    }

    fn check_market(&self) -> Doing {
        let seller = self.seller();
        Box::pin(async move { seller?.check().await })
    }

    fn update_by_itself(&self, on: bool) -> Result<(), String> {
        self.seller()?.update_by_itself(on)
    }

    fn pick_update(&self, version: Option<String>) { self.updates.pick(version); }
    fn skip_update(&self, version: Option<String>) -> Result<(), String> { self.updates.skip(version) }
    fn snooze_update(&self, version: String) { self.updates.snooze(version); }
    fn open_update_dialog(&self) { self.updates.open_dialog(); }
    fn take_beta_updates(&self, on: bool) -> Result<(), String> { self.updates.take_betas(on) }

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

    fn arrange_glance(&self) -> bool {
        self.helper().is_some_and(|helper| helper.arrange_glance())
    }

    fn request_quit(&self) -> bool {
        self.helper().is_some_and(|helper| helper.request_quit())
    }

    fn reopen(&self, how: Reopen) -> Result<(), String> {
        self.helper().ok_or(NO_HELPER)?.reopen(how);
        Ok(())
    }
}
