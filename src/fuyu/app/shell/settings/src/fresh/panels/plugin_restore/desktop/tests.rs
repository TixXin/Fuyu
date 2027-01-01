use std::{collections::{BTreeMap, BTreeSet}, path::PathBuf, sync::{Arc, Mutex}};

use app_kernel::{Preferences, Status};
use app_shell_core::{
    desktop::{frame::Frame, settings::Saved},
    settings::{IslandSettings, Language, LookSettings},
    tray::TraySettings,
};
use fuyu_api::{PluginRuntime, SettingKind};
use gpui::{Role, TestAppContext, VisualTestContext};
use serde_json::{Value, json};

use crate::{
    Act, AtLogin, Desk, DesktopSave, Doing, Facts, FreshFacts, GeneralSave, Offer, PluginPatchError,
    PluginSnapshot, Proxy, Reopen, Reporting, SaveIssues, SaveOutcome, Searching, Source, Step,
    Target, Tell, Watching,
    tests::{
        entry, lock, setting,
        screen::{changes, has, open_on, press, press_starting, wait},
        source::{Said, Told, card, offer},
    },
};

const OWNER: &str = "demo/sample";

#[derive(Clone, Copy, Default)]
enum Action {
    #[default]
    Save,
    Reject,
    UnlockFirst,
}

struct Mixed {
    plugins: Told,
    desk: Desk,
    action: Mutex<Action>,
    locks: Mutex<Vec<(bool, bool)>>,
    _folder: tempfile::TempDir,
}

impl Mixed {
    fn new(runtime: PluginRuntime) -> Arc<Self> {
        let plugins = Told::default();
        let mut plugin = card(OWNER, Status::Running);
        plugin.runtime = runtime;
        let mut field = entry(OWNER, vec![setting("sound", SettingKind::Toggle, json!(false))]);
        field.values.insert("sound".into(), json!(true));
        *lock(&plugins.plugins) = Some(["sound".to_owned()].into());
        *lock(&plugins.facts) = Facts {
            cards: vec![plugin],
            entries: vec![field],
            widgets: vec![offer("demo/work#clock")],
            at_login: Some(AtLogin::Off),
            ..Facts::default()
        };
        let folder = tempfile::tempdir().unwrap();
        let kept = Preferences::open(folder.path().join("settings.json")).0;
        let mut desktop = Saved::default();
        desktop.settings.locked = true;
        for left in [96., 488.] {
            desktop.cards.add("demo/work", "clock", Default::default(), Frame::new(left, 120., 240., 160.)).unwrap();
        }
        kept.set("desktop", &desktop).unwrap();
        kept.set("island_off", &true).unwrap();
        kept.set("language", &Language::Chinese).unwrap();
        Arc::new(Self {
            plugins, desk: Desk::new(kept), action: Mutex::default(), locks: Mutex::default(), _folder: folder,
        })
    }

    fn restore<'a>(self: &Arc<Self>, cx: &'a mut TestAppContext) -> &'a mut VisualTestContext {
        let (_, cx) = open_on(cx, self.clone(), Target::Page(crate::GENERAL), 1080.);
        changes(cx);
        press_starting(cx, Role::Button, "Restore 4 items");
        wait(cx);
        press_starting(cx, Role::Button, "Confirm restoring 4 items");
        wait(cx);
        cx
    }

    fn check(&self, restored: bool, locked: bool, original: &Saved) {
        let mut expected = original.clone();
        expected.settings.locked = locked;
        assert_eq!(self.desktop().0, expected);
        assert_eq!(self.island_off(), !restored);
        assert_eq!(self.language().0, if restored { Language::System } else { Language::Chinese });
        assert_eq!(self.facts().entries[0].values.get("sound"), Some(&json!(!restored)));
        let saves = self.save_issues().unwrap().view();
        assert_eq!(saves.entries.len(), 2);
        assert_eq!(saves.entries.last().unwrap().id.number(), if restored { 2 } else { 4 });
        assert!(saves.entries.iter().all(|save| save.outcome == Some(SaveOutcome::Saved)));
    }
}

impl Source for Mixed {
    fn save_issues(&self) -> Option<SaveIssues> { self.desk.save_issues() }
    fn review_desk(&self) -> Option<&Desk> { Some(&self.desk) }
    fn facts(&self) -> Facts { self.plugins.facts() }
    fn fresh_facts(&self) -> FreshFacts { self.plugins.fresh_facts() }
    fn patch_plugin(
        &self, plugin: &str, expected: &PluginSnapshot, values: BTreeMap<String, Value>, clear: BTreeSet<String>,
    ) -> Result<PluginSnapshot, PluginPatchError> {
        self.plugins.patch_plugin(plugin, expected, values, clear)
    }
    fn desktop(&self) -> (Saved, Option<String>) { self.desk.desktop() }
    fn set_desktop_from(&self, original: &Saved, proposed: &Saved) -> Result<DesktopSave, String> {
        lock(&self.locks).push((original.settings.locked, proposed.settings.locked));
        match *lock(&self.action) {
            Action::Reject => return Err("write failed".into()),
            Action::UnlockFirst => {
                let mut other = original.clone();
                other.settings.locked = false;
                assert_eq!(self.desk.set_desktop_from(original, &other)?, DesktopSave::Saved);
            }
            Action::Save => {}
        }
        self.desk.set_desktop_from(original, proposed)
    }
    fn language(&self) -> (Language, Option<String>) { self.desk.language() }
    fn set_language_from(&self, from: Language, to: Language) -> GeneralSave<Language> {
        self.desk.set_language_from(from, to)
    }
    fn island_off(&self) -> bool { self.desk.island_off() }
    fn set_island_shown_from(&self, from: bool, to: bool) -> GeneralSave<bool> {
        self.desk.set_island_shown_from(from, to)
    }
    fn island(&self) -> (IslandSettings, Option<String>) { Default::default() }
    fn look(&self) -> (LookSettings, Option<String>) { Default::default() }
    fn tray(&self) -> (TraySettings, Option<String>) { Default::default() }
    fn tray_cards(&self) -> Vec<Offer> { Vec::new() }
    fn proxy(&self) -> (Proxy, Option<String>) { Default::default() }
    fn set_island(&self, _: &IslandSettings) -> Result<Option<PathBuf>, String> { unreachable!() }
    fn set_look(&self, _: &LookSettings) -> Result<Option<PathBuf>, String> { unreachable!() }
    fn set_desktop(&self, _: &Saved) -> Result<Option<PathBuf>, String> { unreachable!() }
    fn set_language(&self, _: Language) -> Result<Option<PathBuf>, String> { unreachable!() }
    fn set_tray(&self, _: &TraySettings) -> Result<Option<PathBuf>, String> { unreachable!() }
    fn set_proxy(&self, _: &Proxy) -> Result<Option<PathBuf>, String> { unreachable!() }
    fn set_proxy_password(&self, _: Option<&str>) -> Result<(), String> { unreachable!() }
    fn set_at_login(&self, _: bool) -> Result<(), String> { unreachable!() }
    fn open_permission(&self, _: &str) -> Result<(), String> { unreachable!() }
    fn watch_permissions(&self, _: Tell) -> Option<Watching> { None }
    fn set(&self, _: &str, _: &str, _: Option<Value>) -> Result<(), String> { unreachable!() }
    fn choose_deputy(&self, _: Option<&str>) -> Result<(), String> { unreachable!() }
    fn choose_hooks(&self, _: &str, _: &str) -> Result<(), String> { unreachable!() }
    fn set_key(&self, _: &str, _: &str, _: Option<&str>) -> Result<(), String> { unreachable!() }
    fn act(&self, _: &str, _: Act) -> Doing { unreachable!() }
    fn search(&self, step: Step) -> Searching { self.plugins.search(step) }
    fn report(&self, touched: bool) -> Reporting { self.plugins.report(touched) }
    fn copy_unrecorded(&self, _: &str) -> bool { false }
    fn reopen(&self, _: Reopen) -> Result<(), String> { unreachable!() }
}

fn undo(cx: &mut VisualTestContext) {
    press(cx, Role::Button, "Undo · General · 2 to undo");
    wait(cx);
    press_starting(cx, Role::Button, "Undo · ");
    wait(cx);
}

fn round_trip(cx: &mut TestAppContext, runtime: PluginRuntime) {
    let source = Mixed::new(runtime);
    let initial = source.desktop().0;
    let cx = source.restore(cx);
    source.check(true, false, &initial);
    assert!(has(cx, "Undo · 2 to undo"));
    undo(cx);
    source.check(false, true, &initial);
    assert_eq!(*lock(&source.locks), [(true, false), (false, true)]);
    let writes = source.plugins.take().into_iter().filter(|s| matches!(s, Said::Set(..))).collect::<Vec<_>>();
    assert_eq!(writes, [
        Said::Set(OWNER.into(), "sound".into(), None),
        Said::Set(OWNER.into(), "sound".into(), Some(json!(true))),
    ]);
}

#[gpui::test]
fn rust_restore_and_undo_preserve_both_clocks(cx: &mut TestAppContext) {
    round_trip(cx, PluginRuntime::Rust);
}

#[gpui::test]
fn node_restore_and_undo_preserve_both_clocks(cx: &mut TestAppContext) {
    round_trip(cx, PluginRuntime::Node);
}

fn not_written(cx: &mut TestAppContext, action: Action, locked: bool) {
    let source = Mixed::new(PluginRuntime::Node);
    let initial = source.desktop().0;
    *lock(&source.action) = action;
    let cx = source.restore(cx);
    source.check(true, locked, &initial);
    assert!(!has(cx, "Undo · 2 to undo"));
    *lock(&source.action) = Action::Save;
    undo(cx);
    source.check(false, locked, &initial);
    assert_eq!(*lock(&source.locks), [(true, false)]);
}

#[gpui::test]
fn another_window_unlocked_first(cx: &mut TestAppContext) {
    not_written(cx, Action::UnlockFirst, false);
}

#[gpui::test]
fn a_refusal_does_not_discard_other_receipts(cx: &mut TestAppContext) {
    not_written(cx, Action::Reject, true);
}

#[gpui::test]
fn failed_undo_does_not_claim_to_have_relocked(cx: &mut TestAppContext) {
    let source = Mixed::new(PluginRuntime::Rust);
    let initial = source.desktop().0;
    let cx = source.restore(cx);
    *lock(&source.action) = Action::Reject;
    undo(cx);
    source.check(false, false, &initial);
    assert!(has(cx, "1 undone · 1 skipped"));
}
