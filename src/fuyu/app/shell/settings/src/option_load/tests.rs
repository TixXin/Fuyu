use app_kit::{Spec, Theme, form::Value, install};
use futures::channel::oneshot;
use fuyu_api::SettingKind;
use gpui::{TestAppContext, VisualTestContext, px, size};
use serde_json::json;

use super::*;
use crate::{
    SettingsWindow, Target,
    tests::{entry, lock, setting, source::{Said, Told, facts}},
};

fn screens(plugin: &str) -> Entry {
    let mut screen = setting("screen", SettingKind::Select, json!("primary"));
    screen.extra.insert("options_from".into(), json!("screens"));
    let mut layout = setting("layout", SettingKind::Select, json!("single"));
    layout.extra.insert("options_from".into(), json!("layouts"));
    layout.extra.insert("depends_on".into(), json!(["screen"]));
    let mut entry = entry(plugin, vec![screen, layout, setting("note", SettingKind::Text, json!(""))]);
    entry.values.running = true;
    entry.values.version = "1.0.0".into();
    entry.values.insert("layout".into(), json!("disconnected"));
    entry.values.drafts.insert("note".into(), json!("uncommitted"));
    entry
}

fn choices(key: &str, items: &[&str]) -> SettingsOptions {
    SettingsOptions { key: key.into(), items: items.iter().map(|item| json!(item)).collect() }
}

fn open(cx: &mut TestAppContext) -> (Arc<Told>, Entity<SettingsWindow>, &mut VisualTestContext) {
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let source = Arc::new(Told::default());
    let mut data = facts();
    data.entries = vec![screens("first"), screens("second")];
    data.cards[1].status = app_kernel::Status::Running;
    *lock(&source.facts) = data;
    let given = source.clone();
    let (view, cx) = cx.add_window_view(|window, cx| {
        SettingsWindow::new(given, Target::Plugin("first".into()), window, cx)
    });
    cx.simulate_resize(size(px(1100.0), px(900.0)));
    cx.run_until_parked();
    (source, view, cx)
}

fn refresh(view: &Entity<SettingsWindow>, cx: &mut VisualTestContext, key: &str) {
    cx.update(|_, cx| view.read(cx).form.clone().update(cx, |form, cx| form.retry(key, cx)));
    cx.run_until_parked();
}

#[gpui::test]
fn late_connection_loads_only_the_visible_plugin_and_waits_for_the_write(cx: &mut TestAppContext) {
    let (source, view, cx) = open(cx);
    cx.update(|window, cx| view.update(cx, |view, cx| view.go(Target::Plugin("second".into()), window, cx)));
    cx.run_until_parked();
    let asked = Rc::new(RefCell::new(Vec::new()));
    let log = asked.clone();
    let store = source.clone();
    cx.update(|window, cx| view.update(cx, |view, cx| {
        view.connect_plugin_options(move |plugin, query| {
            assert_eq!(plugin, "second");
            let options = match query.key.as_str() {
                "screen" => {
                    assert!(query.values.is_empty());
                    choices("screen", &["left"])
                }
                "layout" => {
                    assert_eq!(query.values.len(), 1);
                    if query.values["screen"] == "left" {
                        assert_eq!(*lock(&store.said), [Said::Set("second".into(), "screen".into(), Some(json!("left")))]);
                    }
                    choices("layout", &["two"])
                }
                _ => panic!(),
            };
            log.borrow_mut().push(query);
            Box::pin(async move { Ok(options) })
        }, window, cx);
    }));
    cx.run_until_parked();
    assert_eq!(asked.borrow().len(), 2);
    assert!(source.take().is_empty());
    refresh(&view, cx, "second options layout");
    assert_eq!(asked.borrow().len(), 3);
    cx.update(|window, cx| view.update(cx, |view, cx| {
        view.change("second screen", &Value::Text("left".into()), window, cx);
    }));
    cx.run_until_parked();
    assert_eq!(asked.borrow().len(), 4);
    assert_eq!(asked.borrow()[3].values["screen"], "left");
    assert_eq!(source.take().len(), 1);
    cx.update(|window, cx| view.update(cx, |view, cx| {
        assert_eq!(view.form.read(cx).value("second layout"), Some(Value::Text("disconnected".into())));
        view.change("second layout", &Value::Text("bogus".into()), window, cx);
        view.change("second layout", &Value::Text("two".into()), window, cx);
    }));
    cx.run_until_parked();
    assert_eq!(source.take(), [Said::Set("second".into(), "layout".into(), Some(json!("two")))]);
}

#[gpui::test]
fn returning_to_the_first_screen_cancels_its_old_request_and_leaving_drops_the_next(cx: &mut TestAppContext) {
    let (source, view, cx) = open(cx);
    let pending = Rc::new(RefCell::new(Vec::new()));
    let calls = pending.clone();
    cx.update(|window, cx| view.update(cx, |view, cx| {
        view.connect_plugin_options(move |_, query| {
            if query.key == "screen" {
                return Box::pin(async { Ok(choices("screen", &["left"])) });
            }
            let (send, answer) = oneshot::channel();
            calls.borrow_mut().push((query, send));
            Box::pin(async move { Ok(answer.await.unwrap()) })
        }, window, cx);
    }));
    cx.run_until_parked();
    let (first, old) = pending.borrow_mut().pop().unwrap();
    cx.update(|window, cx| view.update(cx, |view, cx| {
        for name in ["left", "primary"] {
            view.change("first screen", &Value::Text(name.into()), window, cx);
        }
    }));
    cx.run_until_parked();
    assert_eq!(source.take(), [
        Said::Set("first".into(), "screen".into(), Some(json!("left"))),
        Said::Set("first".into(), "screen".into(), None),
    ]);
    assert!(old.is_canceled());
    let (again, live) = pending.borrow_mut().pop().unwrap();
    assert_eq!(first, again);
    assert!(pending.borrow().is_empty());
    live.send(choices("layout", &["new"])).unwrap();
    cx.run_until_parked();
    refresh(&view, cx, "first options layout");
    let (_, abandoned) = pending.borrow_mut().pop().unwrap();
    cx.update(|window, cx| view.update(cx, |view, cx| view.go(Target::Overview, window, cx)));
    cx.run_until_parked();
    assert!(abandoned.is_canceled());
    assert!(source.take().is_empty());
}

#[gpui::test]
fn refused_write_reloads_without_querying_the_rejected_value(cx: &mut TestAppContext) {
    let (source, view, cx) = open(cx);
    let screens = Rc::new(RefCell::new(Vec::new()));
    let seen = screens.clone();
    cx.update(|window, cx| view.update(cx, |view, cx| {
        view.connect_plugin_options(move |_, query| {
            if query.key == "layout" {
                seen.borrow_mut().push(query.values["screen"].clone());
            }
            Box::pin(async move { Ok(choices(&query.key, &["left"])) })
        }, window, cx);
    }));
    cx.run_until_parked();
    *lock(&source.refuses) = true;
    cx.update(|window, cx| view.update(cx, |view, cx| {
        view.change("first screen", &Value::Text("left".into()), window, cx);
    }));
    cx.run_until_parked();
    assert_eq!(*screens.borrow(), [json!("primary"), json!("primary")]);
    assert!(source.take().is_empty());
}

fn without_kernel() -> Source {
    Source { kernel: None, ask: Box::new(|_, _| panic!()) }
}

#[test]
fn only_declared_saved_ordinary_values_are_queried() {
    let mut entry = screens("first");
    let source = without_kernel();
    entry.values.drafts.insert("screen".into(), json!("draft"));
    let query = entry.query("layout").unwrap();
    assert_eq!(query.values.len(), 1);
    assert_eq!(query.values["screen"], "primary");
    assert!(Query::new(&entry, "layout", &source).is_some());
    entry.settings[0].extra.insert("secret_id".into(), json!("private"));
    assert!(Query::new(&entry, "layout", &source).is_none());
    entry.settings[0].kind = SettingKind::Password;
    assert!(Query::new(&entry, "layout", &source).is_none());
}

#[test]
fn empty_keeps_selection_and_default_and_failures_cannot_replace_them() {
    let mut entry = screens("first");
    let source = without_kernel();
    let ask = |entry: &Entry| Query::new(entry, "layout", &source).unwrap();
    let original = entry.values.get("layout").cloned();
    assert!(ask(&entry).receive(&mut entry, &source, Ok(choices("layout", &[]))));
    let kept = entry.settings[1].options.clone();
    assert!(kept.contains(&json!("single")) && kept.contains(&json!("disconnected")));
    for result in [
        Ok(choices("other", &["bad"])),
        Ok(choices("layout", &["same", "same"])),
        Err(Failure::new(Failure::UNSUPPORTED, "settings.options")),
        Err(Failure::new(Failure::TIMEOUT, "settings.options")),
    ] {
        assert!(ask(&entry).receive(&mut entry, &source, result));
        assert!(!entry.values.results["layout"]);
        assert_eq!(entry.settings[1].options, kept);
        assert_eq!(entry.values.get("layout").cloned(), original);
    }
}

#[test]
fn stale_or_cancelled_answers_do_not_change_a_newer_result() {
    let source = without_kernel();
    let mut entry = screens("first");
    let ask = || Query::new(&screens("first"), "layout", &source).unwrap();
    assert!(ask().receive(&mut entry, &source, Ok(choices("layout", &["new"]))));
    let stale = || Ok(choices("layout", &["old"]));
    let mut other = screens("second");
    assert!(!ask().receive(&mut other, &source, stale()));
    assert!(!ask().receive(&mut entry, &source, Err(Failure::new(Failure::CANCELLED, "replaced"))));
    entry.values.insert("screen".into(), json!("left"));
    assert!(!ask().receive(&mut entry, &source, stale()));
    entry.values.insert("screen".into(), json!("primary"));
    entry.values.version = "2.0.0".into();
    assert!(!ask().receive(&mut entry, &source, stale()));
    entry.values.version = "1.0.0".into();
    entry.values.read_at = Some(std::time::Instant::now());
    assert!(!ask().receive(&mut entry, &source, stale()));
    assert!(entry.values.results["layout"]);
    assert!(!entry.settings[1].options.contains(&json!("old")));
}

#[gpui::test]
fn a_stalled_first_load_stops_at_eight_seconds_and_close_cancels_refresh(cx: &mut TestAppContext) {
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let source = Arc::new(Told::default());
    lock(&source.facts).entries = vec![screens("first")];
    let pending = Rc::new(RefCell::new(None));
    let calls = pending.clone();
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut view = SettingsWindow::new(source, Target::Plugin("first".into()), window, cx);
        view.connect_plugin_options(move |_, query| {
            if query.key == "screen" {
                return Box::pin(async { Ok(choices("screen", &["left"])) });
            }
            let (send, answer) = oneshot::channel();
            calls.replace(Some(send));
            Box::pin(async move { Ok(answer.await.unwrap()) })
        }, window, cx);
        view
    });
    cx.run_until_parked();
    let first = pending.take().unwrap();
    assert!(!first.is_canceled());
    cx.executor().advance_clock(Duration::from_secs(8));
    cx.run_until_parked();
    assert!(first.is_canceled());
    refresh(&view, cx, "first options layout");
    let next = pending.take().unwrap();
    assert!(!next.is_canceled());
    cx.update(|window, _| window.remove_window());
    cx.run_until_parked();
    assert!(next.is_canceled());
}
