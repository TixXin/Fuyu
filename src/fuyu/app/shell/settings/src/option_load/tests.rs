mod shared;

use std::time::Duration;

use app_kit::{Spec, Theme, Tone, form::{Control, Field, FormSpec, Value}, install};
use futures::channel::oneshot;
use fuyu_api::SettingKind;
use gpui::{AppContext, IntoElement, Render, TestAppContext, VisualTestContext, px, size};
use serde_json::json;

use super::*;
use crate::{
    SettingsWindow, Target,
    tests::{entry, lock, setting, source::{Said, Told}},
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

fn field<'a>(fields: &'a [Field], key: &str) -> &'a Field {
    fields.iter().find(|field| field.key == key).unwrap()
}

fn assert_select(field: &Field, current: &str, items: &[&str]) {
    let Control::Select { options, value, .. } = &field.control else { panic!() };
    assert_eq!(value, current);
    let ids: Vec<&str> = options.iter().map(|opt| opt.id.as_ref()).collect();
    assert_eq!(ids, items);
}

fn assert_status(fields: &[Field], key: &str, shown: &str, expected: Tone) {
    let Control::Status { text, tone } = &field(fields, key).control else { panic!() };
    assert_eq!(text, shown);
    assert_eq!(*tone, expected);
}

struct Page {
    form: Entity<Form>,
    shown: FormSpec,
    entries: Vec<Entry>,
    chosen: Option<String>,
    load: OptionLoad,
    store: Arc<Told>,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.form.clone()
    }
}

impl Page {
    fn new(store: Arc<Told>, entries: Vec<Entry>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let form = cx.new(|cx| Form::new(Default::default(), cx));
        let load = OptionLoad::subscribe(&form, window, cx, |this, _| {
            OptionForm::new(&this.form, &mut this.entries, this.chosen.as_deref()?)
        }, Self::rebuild);
        let chosen = Some(entries[0].plugin.clone());
        let mut page = Self { form, shown: FormSpec::default(), entries, chosen, load, store };
        page.rebuild(window, cx);
        page
    }

    fn rebuild(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sections = spec::sections(&self.entries, app_kit::Lang::En).into_iter()
            .filter_map(|(id, section)| (self.chosen.as_ref() == Some(&id)).then_some(section))
            .collect();
        self.shown = FormSpec { sections, ..FormSpec::default() };
        self.form.update(cx, |form, cx| form.respec(self.shown.clone(), window, cx));
        cx.notify();
    }

    fn go(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        self.chosen = match target { Target::Plugin(plugin) => Some(plugin), _ => None };
        self.rebuild(window, cx);
    }

    fn connect_plugin_options(
        &self, ask: impl Fn(String, SettingsQuery) -> BoxFuture<'static, query::Answer> + 'static,
        _: &mut Window, cx: &mut Context<Self>,
    ) {
        self.load.connect(None, ask, cx);
    }

    fn change(&mut self, key: &str, value: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.entries.clone();
        let Some((plugin, field, value)) = spec::change(&mut self.entries, key, value) else { return };
        self.load.writing();
        self.rebuild(window, cx);
        cx.defer_in(window, move |this, window, cx| {
            let saved = crate::Source::set(this.store.as_ref(), &plugin, &field, value).is_ok();
            this.load.written(saved, cx);
            if !saved {
                this.entries = before;
                this.rebuild(window, cx);
                this.load.reloaded(cx);
            }
        });
    }
}

fn open(cx: &mut TestAppContext) -> (Arc<Told>, Entity<Page>, &mut VisualTestContext) {
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let source = Arc::new(Told::default());
    let given = source.clone();
    let (view, cx) = cx.add_window_view(|window, cx| {
        Page::new(given, vec![screens("first"), screens("second")], window, cx)
    });
    cx.simulate_resize(size(px(1100.0), px(900.0)));
    cx.run_until_parked();
    (source, view, cx)
}

fn refresh(view: &Entity<Page>, cx: &mut VisualTestContext, key: &str) {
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
        let fields = &view.shown.sections[0].fields;
        assert_select(field(fields, "second layout"), "disconnected", &["two"]);
        assert_status(fields, "second current layout", "disconnected", Tone::Warn);
        view.change("second layout", &Value::Text("bogus".into()), window, cx);
        view.change("second layout", &Value::Text("two".into()), window, cx);
        view.change("second layout", &Value::Text("disconnected".into()), window, cx);
        assert_eq!(view.entries[1].values["layout"], "two");
        assert!(!view.shown.sections[0].fields.iter().any(|f| f.key == "second current layout"));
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
    assert_eq!(first.values["screen"], "primary");
    cx.update(|window, cx| view.update(cx, |view, cx| {
        let fields = &view.shown.sections[0].fields;
        assert_select(field(fields, "first screen"), "primary", &["left"]);
        assert_status(fields, "first current screen", "primary", Tone::Warn);
        view.change("first screen", &Value::Text("left".into()), window, cx);
        view.change("first screen", &Value::Text("primary".into()), window, cx);
        assert_eq!(view.entries[0].values["screen"], "left");
        let screen = field(&view.shown.sections[0].fields, "first screen");
        assert_select(screen, "left", &["left"]);
        assert!(screen.blocked.is_empty() && screen.changed());
        let reset = screen.default.clone().unwrap();
        view.change("first screen", &reset, window, cx);
        assert_eq!(view.entries[0].values["screen"], "primary");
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

fn rows(entry: &Entry) -> Vec<Field> {
    spec::sections(std::slice::from_ref(entry), app_kit::Lang::En).pop().unwrap().1.fields
}

fn change_layout(entry: &mut Entry, value: &Value) -> Option<(String, String, Option<serde_json::Value>)> {
    spec::change(std::slice::from_mut(entry), "first layout", value)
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
fn empty_allows_only_reset_and_failures_keep_the_saved_layout() {
    let mut entry = screens("first");
    let source = without_kernel();
    let ask = |entry: &Entry| Query::new(entry, "layout", &source).unwrap();
    assert!(ask(&entry).receive(&mut entry, &source, Ok(choices("layout", &[]))));
    assert!(entry.values.results["layout"]);
    assert!(entry.ready(&entry.settings[1]));
    assert!(entry.settings[1].options.is_empty());
    assert_eq!(entry.settings[1].default, "single");
    assert_eq!(entry.values["layout"], "disconnected");
    assert!(entry.editable(&entry.settings[1]));
    let fields = rows(&entry);
    let layout = field(&fields, "first layout");
    assert_select(layout, "disconnected", &[]);
    assert_status(&fields, "first current layout", "disconnected", Tone::Warn);
    assert!(field(&fields, "first options layout").help.is_empty());
    assert!(layout.blocked.is_empty() && layout.changed());
    assert!(layout.help.contains("No choices available"));
    for id in ["single", "disconnected"] {
        let pick = Value::Text(id.into());
        assert_eq!(spec::stored(&entry.settings[1], &pick), None);
        assert_eq!(change_layout(&mut entry, &pick), None);
    }
    let reset = layout.default.as_ref().unwrap();
    let mut restored = entry.clone();
    assert_eq!(change_layout(&mut restored, reset), Some(("first".into(), "layout".into(), None)));
    assert_eq!(restored.values["layout"], "single");
    assert!(!restored.editable(&restored.settings[1]));
    let after = rows(&restored);
    let single = field(&after, "first layout");
    assert_select(single, "single", &[]);
    assert_status(&after, "first current layout", "single", Tone::Warn);
    assert_eq!(single.blocked, "No choices available");
    assert!(!single.changed());
    for result in [
        Ok(choices("other", &["bad"])),
        Ok(choices("layout", &["same", "same"])),
        Err(Failure::new(Failure::UNSUPPORTED, "settings.options")),
        Err(Failure::new(Failure::TIMEOUT, "settings.options")),
    ] {
        assert!(ask(&entry).receive(&mut entry, &source, result));
        assert!(!entry.values.results["layout"]);
        assert!(entry.ready(&entry.settings[1]));
        assert!(entry.settings[1].options.is_empty());
        assert!(entry.editable(&entry.settings[1]));
        assert_eq!(entry.values["layout"], "disconnected");
        let failed = rows(&entry);
        assert!(!field(&failed, "first options layout").help.is_empty());
        assert_status(&failed, "first current layout", "disconnected", Tone::Warn);
        assert_select(field(&failed, "first layout"), "disconnected", &[]);
        assert_eq!(field(&failed, "first layout").default.as_ref(), Some(reset));
    }
    let cancelled = Err(Failure::new(Failure::CANCELLED, "settings changed"));
    assert!(ask(&entry).receive(&mut entry, &source, cancelled));
    assert!(!entry.values.results["layout"]);
    assert!(!entry.ready(&entry.settings[1]));
    assert!(entry.settings[1].options.is_empty());
    assert!(!entry.editable(&entry.settings[1]));
    assert_eq!(change_layout(&mut entry, reset), None);
    assert_eq!(entry.values["layout"], "disconnected");
    let failed = rows(&entry);
    assert_status(&failed, "first current layout", "disconnected", Tone::Dim);
    assert!(!field(&failed, "first layout").blocked.is_empty());
    assert!(!field(&failed, "first options layout").help.is_empty());
    assert!(ask(&entry).receive(&mut entry, &source, Ok(choices("layout", &["recovered"]))));
    assert!(entry.values.results["layout"]);
    assert!(entry.ready(&entry.settings[1]));
    assert_eq!(entry.settings[1].options, [json!("recovered")]);
    assert_eq!(entry.values["layout"], "disconnected");
    let recovered = rows(&entry);
    assert_select(field(&recovered, "first layout"), "disconnected", &["recovered"]);
    assert!(field(&recovered, "first options layout").help.is_empty());
    let timeout = Err(Failure::new(Failure::TIMEOUT, "settings.options"));
    assert!(ask(&entry).receive(&mut entry, &source, timeout));
    assert!(!entry.values.results["layout"]);
    assert!(entry.ready(&entry.settings[1]));
    assert_eq!(entry.settings[1].options, [json!("recovered")]);
    assert_eq!(entry.values["layout"], "disconnected");
    let retained = rows(&entry);
    assert_select(field(&retained, "first layout"), "disconnected", &["recovered"]);
    assert!(!field(&retained, "first options layout").help.is_empty());
}

#[test]
fn empty_multi_can_remove_an_unavailable_default_then_only_reset() {
    let source = without_kernel();
    let mut entry = screens("first");
    entry.settings[1].kind = SettingKind::Multi;
    entry.settings[1].default = json!(["disconnected"]);
    entry.values.insert("layout".into(), json!(["disconnected"]));
    let query = Query::new(&entry, "layout", &source).unwrap();
    assert!(query.receive(&mut entry, &source, Ok(choices("layout", &[]))));
    assert!(entry.values.results["layout"]);
    assert!(entry.ready(&entry.settings[1]));
    assert!(entry.settings[1].options.is_empty());
    assert!(entry.editable(&entry.settings[1]));
    let fields = rows(&entry);
    let layout = field(&fields, "first layout");
    assert_status(&fields, "first current layout", "disconnected", Tone::Warn);
    assert!(layout.blocked.is_empty() && !layout.changed());
    let Control::Multi { options, .. } = &layout.control else { panic!() };
    assert_eq!(layout.control.value(), Some(Value::Many(vec!["disconnected".into()])));
    let [remove] = options.as_slice() else { panic!() };
    assert_eq!(remove.label, "Remove unavailable choices");
    assert_eq!(change_layout(&mut entry, &Value::Many(vec![])), None);
    assert_eq!(entry.values["layout"], json!(["disconnected"]));
    let action = Value::Many(vec![remove.id.clone()]);
    assert_eq!(change_layout(&mut entry, &action), Some(("first".into(), "layout".into(), Some(json!([])))));
    assert_eq!(entry.values["layout"], json!([]));
    let after = rows(&entry);
    assert!(!after.iter().any(|f| f.key == "first current layout"));
    let empty = field(&after, "first layout");
    assert!(empty.blocked.is_empty() && empty.changed());
    let Control::Multi { options, values } = &empty.control else { panic!() };
    assert!(options.is_empty() && values.is_empty());
    assert_eq!(change_layout(&mut entry, &action), None);
    assert_eq!(change_layout(&mut entry, &Value::Many(vec!["disconnected".into()])), None);
    assert_eq!(change_layout(&mut entry, empty.default.as_ref().unwrap()), Some(("first".into(), "layout".into(), None)));
    assert_eq!(entry.values["layout"], json!(["disconnected"]));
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
    assert_eq!(entry.settings[1].options, [json!("new")]);
    assert_eq!(entry.values["layout"], "disconnected");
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
    cx.update(|_, cx| view.read(cx).form.clone().update(cx, |form, cx| form.retry("first options layout", cx)));
    cx.run_until_parked();
    let next = pending.take().unwrap();
    assert!(!next.is_canceled());
    cx.update(|window, _| window.remove_window());
    cx.run_until_parked();
    assert!(next.is_canceled());
}
