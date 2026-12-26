use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use crate::desk::Desk;
use fuyu_plugin::api::{BoxFuture, Caller, UserAct};
use fuyu_plugin::view::Action;
use fuyu_plugin::{Failure, fake::Fake};
use fuyu_system_legacy::{FakeLegacy, Home, Legacy, LegacyV1, Settings, Wanted};
use serde_json::{Value, json};
use translation::{Act, Translation, surface};

const KEY: &str = "fuyu-translation-settings";
const HOME: &str = "C:/old-home";

fn turn(fake: &mut Fake<Translation>, act: &Act, to: &str) {
    let act = UserAct { action: Action::of(act), value: Some(to.into()), ..UserAct::default() };
    fake.act(&surface(), act);
}

#[test]
fn old_settings_and_direction_are_carried_over_once() {
    let desk = Desk::new();
    desk.legacy.set_home(HOME);
    desk.legacy.put(
        KEY,
        &json!({
            "direction": "en-ja",
            "pasteClipboardOnOpen": false,
            "autoTranslate": true,
            "keepOpenWithContent": true,
            "shortcut": "Alt+X",
            "selectionShortcut": "Ctrl+Alt+S",
            "provider": "deepseek",
            "models": { "deepseek": "deepseek-chat" }
        })
        .to_string(),
    );
    let mut fake = desk.start();
    fake.submit(&surface(), "source", "hello");
    assert_eq!(desk.asked(), [("en-ja".to_owned(), "hello".to_owned())]);
    assert_eq!(
        desk.legacy.carried(),
        BTreeMap::from([
            ("autoTranslate".to_owned(), json!(true)),
            ("keepOpenWithContent".to_owned(), json!(true)),
            ("pasteClipboardOnOpen".to_owned(), json!(false)),
        ])
    );
    assert_eq!(fake.stop(), json!({ "direction": "en-ja", "imported": true }));
}

#[test]
fn someone_who_used_the_old_window_keeps_it() {
    for (old, opens) in [("window", Some(json!("window"))), ("island", None)] {
        let desk = Desk::new();
        desk.legacy.set_home(HOME);
        desk.legacy.put("fuyu-settings", &json!({ "translationTarget": old }).to_string());
        let _fake = desk.start();
        assert_eq!(desk.legacy.carried().get("openIn").cloned(), opens, "{old}");
    }
}

#[test]
fn restart_never_reimports_or_overwrites_later_changes() {
    let desk = Desk::new();
    desk.legacy.set_home(HOME);
    desk.legacy.put(KEY, r#"{"direction":"en-ja","pasteClipboardOnOpen":false,"autoTranslate":true}"#);
    let mut first = desk.start();
    turn(&mut first, &Act::Source, "auto");
    turn(&mut first, &Act::Target, "auto");
    let saved = first.stop();
    assert_eq!(saved, json!({ "direction": "auto", "imported": true }));

    let again_desk = Desk::new();
    again_desk.legacy.set_home(HOME);
    again_desk.legacy.put(KEY, r#"{"direction":"en-ja","pasteClipboardOnOpen":false,"autoTranslate":true}"#);
    let mut again = again_desk.fake().state(saved).start();
    again.submit(&surface(), "source", "hi");
    assert_eq!(again_desk.asked(), [("auto".to_owned(), "hi".to_owned())]);
    assert!(again_desk.legacy.carried().is_empty());
}

#[test]
fn choices_already_made_here_are_kept() {
    let desk = Desk::new();
    desk.legacy.set_home(HOME);
    desk.legacy.set_incomplete(true);
    desk.legacy.put(KEY, r#"{"direction":"en-ja","pasteClipboardOnOpen":false,"autoTranslate":true,"keepOpenWithContent":true}"#);
    let mut first = desk.start();
    turn(&mut first, &Act::Source, "zh");
    turn(&mut first, &Act::Target, "ko");
    let saved = first.stop();
    assert_eq!(saved, json!({ "direction": "zh-ko" }));

    desk.legacy.set_incomplete(false);
    desk.legacy.choose("autoTranslate");
    let mut second = desk.fake().state(saved).start();
    second.submit(&surface(), "source", "hi");
    assert_eq!(desk.asked(), [("zh-ko".to_owned(), "hi".to_owned())]);
    assert_eq!(
        desk.legacy.carried(),
        BTreeMap::from([
            ("keepOpenWithContent".to_owned(), json!(true)),
            ("pasteClipboardOnOpen".to_owned(), json!(false)),
        ])
    );
    assert_eq!(second.stop(), json!({ "direction": "zh-ko", "imported": true }));
}

struct FlakyLegacy {
    inner: FakeLegacy,
    fail_settings: Mutex<bool>,
    fail_adopt: Mutex<bool>,
}

impl Legacy for FlakyLegacy {
    fn home(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<Home, Failure>> {
        self.inner.home(caller, ())
    }

    fn settings(&self, caller: Caller, wanted: Wanted) -> BoxFuture<'_, Result<Settings, Failure>> {
        if *self.fail_settings.lock().expect("lock") {
            return Box::pin(std::future::ready(Err(Failure::new("io", "locked"))));
        }
        self.inner.settings(caller, wanted)
    }

    fn adopt_secrets(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        self.inner.adopt_secrets(caller, ())
    }

    fn adopt_settings(&self, caller: Caller, values: BTreeMap<String, Value>) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        if *self.fail_adopt.lock().expect("lock") {
            return Box::pin(std::future::ready(Err(Failure::new("io", "disk full"))));
        }
        self.inner.adopt_settings(caller, values)
    }
}

#[test]
fn incomplete_or_failing_reads_retry_on_the_next_start() {
    let flaky = Arc::new(FlakyLegacy {
        inner: FakeLegacy::default(),
        fail_settings: Mutex::new(true),
        fail_adopt: Mutex::new(false),
    });
    flaky.inner.set_home(HOME);
    flaky.inner.put(KEY, r#"{"direction":"fr-de","autoTranslate":true}"#);

    let desk = Desk::new();
    let mut first = desk.fake().serve::<LegacyV1>(flaky.clone()).start();
    assert!(flaky.inner.carried().is_empty());
    let saved = first.stop();
    assert_eq!(saved, json!({ "direction": "auto" }));

    *flaky.fail_settings.lock().expect("lock") = false;
    *flaky.fail_adopt.lock().expect("lock") = true;
    let mut second = desk.fake().state(saved).serve::<LegacyV1>(flaky.clone()).start();
    assert!(flaky.inner.carried().is_empty());
    let saved = second.stop();
    assert_eq!(saved, json!({ "direction": "auto" }));

    *flaky.fail_adopt.lock().expect("lock") = false;
    flaky.inner.set_incomplete(true);
    let mut third = desk.fake().state(saved).serve::<LegacyV1>(flaky.clone()).start();
    assert!(flaky.inner.carried().is_empty());
    let saved = third.stop();
    assert_eq!(saved, json!({ "direction": "auto" }));

    flaky.inner.set_incomplete(false);
    let mut fourth = desk.fake().state(saved).serve::<LegacyV1>(flaky.clone()).start();
    fourth.submit(&surface(), "source", "bonjour");
    assert_eq!(desk.asked(), [("fr-de".to_owned(), "bonjour".to_owned())]);
    assert_eq!(flaky.inner.carried(), BTreeMap::from([("autoTranslate".to_owned(), json!(true))]));
    assert_eq!(fourth.stop(), json!({ "direction": "fr-de", "imported": true }));
}

#[test]
fn damaged_or_partial_old_settings_do_not_break_the_page() {
    for broken in ["{broken", "[1,2,3]", "42"] {
        let desk = Desk::new();
        desk.legacy.set_home(HOME);
        desk.legacy.put(KEY, broken);
        let mut fake = desk.start();
        fake.submit(&surface(), "source", "hi");
        assert_eq!(desk.asked(), [("auto".to_owned(), "hi".to_owned())]);
        assert!(desk.legacy.carried().is_empty());
        assert_eq!(fake.stop(), json!({ "direction": "auto", "imported": true }));
    }

    let desk = Desk::new();
    desk.legacy.set_home(HOME);
    desk.legacy.put(
        KEY,
        r#"{"direction":"xx-yy","pasteClipboardOnOpen":"nope","autoTranslate":true,"keepOpenWithContent":1,"newerVersion":9}"#,
    );
    let mut fake = desk.start();
    fake.submit(&surface(), "source", "hi");
    assert_eq!(desk.asked(), [("auto".to_owned(), "hi".to_owned())]);
    assert_eq!(desk.legacy.carried(), BTreeMap::from([("autoTranslate".to_owned(), json!(true))]));
    assert_eq!(fake.stop(), json!({ "direction": "auto", "imported": true }));
}

#[test]
fn without_an_old_install_nothing_is_marked_or_adopted() {
    let desk = Desk::new();
    let mut fake = desk.start();
    fake.submit(&surface(), "source", "hi");
    assert_eq!(desk.asked(), [("auto".to_owned(), "hi".to_owned())]);
    assert!(desk.legacy.carried().is_empty());
    assert_eq!(fake.stop(), json!({ "direction": "auto" }));
}

#[test]
fn app_data_only_old_settings_without_home_are_still_carried() {
    let desk = Desk::new();
    desk.legacy.put(KEY, r#"{"direction":"ko-zh","keepOpenWithContent":true}"#);
    let mut fake = desk.start();
    fake.submit(&surface(), "source", "안녕");
    assert_eq!(desk.asked(), [("ko-zh".to_owned(), "안녕".to_owned())]);
    assert_eq!(desk.legacy.carried(), BTreeMap::from([("keepOpenWithContent".to_owned(), json!(true))]));
    assert_eq!(fake.stop(), json!({ "direction": "ko-zh", "imported": true }));
}

#[test]
fn old_home_without_translation_key_marks_imported_without_adopting() {
    let desk = Desk::new();
    desk.legacy.set_home(HOME);
    let mut fake = desk.start();
    assert!(desk.legacy.carried().is_empty());
    assert_eq!(fake.stop(), json!({ "direction": "auto", "imported": true }));
}
