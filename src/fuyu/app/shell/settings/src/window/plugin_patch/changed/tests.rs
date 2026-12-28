use std::{fs, sync::Arc, time::Duration};

use app_kernel::{Hears, Kernel, Launch, Launching, News, Options, Patience, Runner, Running, Source, Status};
use app_kit::{
    Spec, Theme,
    form::{FormAction, FormReset, FormTyped, RecordEdit, Value},
    install,
};
use futures::channel::oneshot;
use fuyu_api::{Inbound, Outbound, PluginRuntime, Ready, raw, read_batch};
use gpui::{Modifiers, Role, Task, TestAppContext, VisualTestContext, point, px, size};
use serde_json::{Value as Json, json};
use tokio::{runtime::Runtime, sync::mpsc, time::timeout};

use super::*;
use crate::{Target, tests::source::Told};

mod boundaries;
mod events;

const RUST: &str = "@demo/alpha";
const NODE: &str = "@demo/beta";
const FIELDS: &str = r#"
version = "1.0.0"
license = "MIT"
icon = "box"
title = { zh = "示例", en = "Demo" }
summary = { zh = "设置", en = "Settings" }
settings = [
  { key = "sound", kind = "toggle", default = true, title = { zh = "声音", en = "Sound" } },
  { key = "items", kind = "list", id_key = "id", unique_by = "name", title = { zh = "项目", en = "Items" }, default = [
    { id = "a", name = "A" }, { id = "b", name = "B" }
  ], item_fields = [
    { key = "id", kind = "text", title = { zh = "编号", en = "ID" } },
    { key = "name", kind = "text", default = "", title = { zh = "名称", en = "Name" } }
  ] }
]
"#;

fn items(second: &str) -> Json {
    json!([{"id":"a","name":"A"}, {"id":"b","name":second}])
}

type Notice = (Arc<str>, BTreeMap<String, Json>);

struct Host(mpsc::UnboundedSender<Notice>);
struct Listener(Arc<str>, Arc<dyn Hears>, mpsc::UnboundedSender<Notice>);

impl Runner for Host {
    fn available(&self, runtime: PluginRuntime) -> bool { app_kernel::supports_runtime(runtime) }

    fn launch(&self, package: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
        let listener = Listener(package.plugin, hears, self.0.clone());
        Box::pin(async move { Ok(Arc::new(listener) as Arc<dyn Running>) })
    }
}

impl Running for Listener {
    fn stop(&self) {}

    fn turn(&self, _: u32, batch: Vec<u8>) {
        let mut replies = Vec::new();
        for message in read_batch(&batch) {
            match message.unwrap() {
                Inbound::Start(start) => replies.push(Outbound::Done { id: start.id, body: raw(&Ready::default()).unwrap() }),
                Inbound::Stop { id } => replies.push(Outbound::Done { id, body: raw(&()).unwrap() }),
                Inbound::Settings { values } => self.2.send((self.0.clone(), values)).unwrap(),
                _ => {}
            }
        }
        self.1.answer(serde_json::to_vec(&replies).unwrap(), true);
    }
}

struct Example {
    kernel: Arc<Kernel>,
    runtime: Runtime,
    home: tempfile::TempDir,
    started: mpsc::UnboundedReceiver<Arc<str>>,
    changes: mpsc::UnboundedReceiver<Notice>,
}

impl Example {
    fn new(cx: &mut TestAppContext) -> Self {
        cx.executor().allow_parking();
        cx.update(|cx| install(Theme::new(&Spec { lang: Lang::En, ..Spec::default() }), cx));
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
        let home = tempfile::tempdir().unwrap();
        let (tell, changes) = mpsc::unbounded_channel();
        let (ready, started) = mpsc::unbounded_channel();
        let kernel = Arc::new(Kernel::new(Options {
            home: home.path().join("engine"), runner: Arc::new(Host(tell)), runtime: runtime.handle().clone(),
            tells: Arc::new(move |news| {
                if let News::Status { plugin, status: Status::Running } = news { let _ = ready.send(plugin); }
            }),
            locale: "en".into(), utc_offset_min: Box::new(|| 0),
            fallback: Default::default(), limits: Default::default(),
        }));
        Self { kernel, runtime, home, started, changes }
    }

    fn add(&self, id: &str, fields: &str) {
        let dir = tempfile::tempdir_in(self.home.path()).unwrap();
        let (kind, file) = if id == RUST { ("rust", "plugin.wasm") } else { ("node", "plugin.mjs") };
        fs::write(dir.path().join("plugin.toml"), format!("id = \"{id}\"\nruntime = \"{kind}\"\n{fields}")).unwrap();
        fs::write(dir.path().join(file), "example").unwrap();
        self.runtime.block_on(self.kernel.install_local(dir.path().to_owned(), Source::File, Patience::User, true)).unwrap();
    }

    fn start(&mut self, id: &str) {
        self.runtime.block_on(async {
            self.kernel.turn_on(id).await.unwrap();
            let started = timeout(Duration::from_secs(5), self.started.recv()).await.unwrap().unwrap();
            assert_eq!(started.as_ref(), id);
        });
    }

    fn notice(&mut self, id: &str, sound: bool, second: &str) {
        let (from, values) = self.runtime.block_on(async {
            timeout(Duration::from_secs(5), self.changes.recv()).await.unwrap().unwrap()
        });
        assert_eq!(from.as_ref(), id);
        assert_eq!(values["sound"], sound);
        assert_eq!(values["items"], items(second));
    }

    async fn saved(&self, id: &str, sound: Option<bool>, second: Option<&str>) {
        let snapshot = self.kernel.settings_snapshot(id).await.unwrap();
        assert_eq!(snapshot.is_set("sound"), sound.is_some());
        assert_eq!(snapshot.is_set("items"), second.is_some());
        assert_eq!(snapshot.values()["sound"], sound.unwrap_or(true));
        assert_eq!(snapshot.values()["items"], items(second.unwrap_or("B")));
    }

    fn open<'a>(&self, id: &str, cx: &'a mut TestAppContext) -> (Entity<SettingsWindow>, &'a mut VisualTestContext) {
        let kernel = self.kernel.clone();
        let target = Target::Plugin(id.into());
        let (view, cx) = cx.add_window_view(move |window, cx| {
            let mut view = SettingsWindow::new(Arc::new(Told::default()), target, window, cx);
            view.connect_plugin_pages(kernel, |_, _, _, _, _, _| None, window, cx);
            view
        });
        cx.simulate_resize(size(px(1100.0), px(1600.0)));
        cx.simulate_accessibility_activation();
        (view, cx)
    }
}

async fn settle(view: &Entity<SettingsWindow>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| view.update(cx, |view, _| std::mem::replace(&mut view.queue, Task::ready(())))).await;
    cx.run_until_parked();
}

fn pause(view: &Entity<SettingsWindow>, cx: &mut VisualTestContext) -> oneshot::Sender<()> {
    let (release, wait) = oneshot::channel();
    cx.update(|window, cx| view.update(cx, |view, cx| {
        let before = std::mem::replace(&mut view.queue, Task::ready(()));
        view.queue = cx.spawn_in(window, async move |_, _| {
            before.await;
            wait.await.unwrap();
        });
    }));
    release
}

fn turn(view: &Entity<SettingsWindow>, cx: &mut VisualTestContext, page: &'static str, id: Option<&str>) {
    cx.update(|window, cx| view.update(cx, |view, cx| view.turn(page, id.map(str::to_owned), window, cx)));
    cx.run_until_parked();
}

fn count(cx: &mut VisualTestContext, name: &str) -> usize {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|window, _| window.last_a11y_tree_update().unwrap().nodes.iter()
        .filter(|(_, node)| matches!(node.role(), Role::Button | Role::Status) && node.label() == Some(name)).count())
}

fn position(cx: &mut VisualTestContext, role: Role, name: &str) -> gpui::Point<gpui::Pixels> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|window, _| {
        let tree = window.last_a11y_tree_update().unwrap();
        let bounds = tree.nodes.iter().filter(|(_, n)| n.role() == role && n.label() == Some(name))
            .filter_map(|(_, node)| node.bounds()).min_by(|a, b| a.y0.total_cmp(&b.y0)).unwrap();
        let scale = f64::from(window.scale_factor());
        point(px(((bounds.x0 + bounds.x1) / 2.0 / scale) as f32), px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32))
    })
}

fn press(cx: &mut VisualTestContext, role: Role, name: &str) {
    let middle = position(cx, role, name);
    cx.simulate_click(middle, Modifiers::default());
    cx.run_until_parked();
}

fn edit(view: &Entity<SettingsWindow>, cx: &mut VisualTestContext, id: &str, second: &'static str) {
    cx.update(|window, cx| view.update(cx, |view, cx| {
        let form = view.form.clone();
        let cell = format!("record {id} items 1:b name");
        let (key, edit) = form.read(cx).cell_edit(&cell, &Value::Text(second.into())).unwrap();
        view.plugin_form(&form, &FormAction::Record { key, edit }, window, cx);
    }));
}

fn replay(view: &Entity<SettingsWindow>, cx: &mut VisualTestContext, old: &Entity<Form>, id: &str) {
    cx.update(|window, cx| view.update(cx, |view, cx| {
        let before = view.changes;
        view.reset_plugin(old, &FormReset { key: spec::key(id, "sound") }, window, cx);
        let reset = FormAction::Record { key: spec::key(id, "items"), edit: RecordEdit::Reset };
        view.plugin_form(old, &reset, window, cx);
        assert_eq!(view.changes, before);
    }));
}

fn overview(view: &Entity<SettingsWindow>, cx: &mut VisualTestContext, expected: usize) {
    turn(view, cx, pages::OVERVIEW, None);
    assert_eq!(count(cx, &format!("Settings changed {expected}")), 1);
    view.read_with(cx, |view, _| assert!(view.forms.record_resets.is_empty()));
    turn(view, cx, pages::CHANGED, None);
    assert_eq!(count(cx, "Everything is at its default") > 0, expected == 0);
    view.read_with(cx, |view, _| {
        let rows = view.changed_sections().iter().map(|section| section.fields.len()).sum::<usize>();
        assert_eq!(rows, expected);
    });
}

#[gpui::test]
async fn saving_equal_values_and_clearing_them_are_distinct_for_both_runtimes(cx: &mut TestAppContext) {
    let mut example = Example::new(cx);
    for id in [RUST, NODE] {
        example.add(id, FIELDS);
        example.start(id);
    }
    let (view, cx) = example.open(RUST, cx);
    settle(&view, cx).await;
    let before = view.read_with(cx, |view, _| view.changes);
    overview(&view, cx, 0);
    for (id, total) in [(RUST, 2), (NODE, 4)] {
        turn(&view, cx, pages::PLUGINS, Some(id));
        assert_eq!(count(cx, "Reset Sound") + count(cx, "Reset Items"), 0);
        press(cx, Role::Switch, "Sound");
        settle(&view, cx).await;
        example.saved(id, Some(false), None).await;
        example.notice(id, false, "B");
        press(cx, Role::Switch, "Sound");
        settle(&view, cx).await;
        example.notice(id, true, "B");
        edit(&view, cx, id, "X");
        settle(&view, cx).await;
        example.saved(id, Some(true), Some("X")).await;
        example.notice(id, true, "X");
        let release = pause(&view, cx);
        edit(&view, cx, id, "B");
        assert_eq!(count(cx, "Reset Sound"), 1);
        assert_eq!(count(cx, "Reset Items"), 1);
        let old = view.read_with(cx, |view, _| view.form.clone());
        turn(&view, cx, pages::CHANGED, None);
        replay(&view, cx, &old, id);
        overview(&view, cx, total);
        view.read_with(cx, |view, cx| {
            let sections = view.changed_sections();
            assert_eq!(sections.len(), total / 2);
            let section = sections.last().unwrap();
            assert_eq!(section.title, "Installed plugins · Demo");
            let [sound, table] = section.fields.as_slice() else { panic!() };
            assert_eq!(sound.key, spec::key(id, "sound"));
            assert_eq!(sound.default, Some(Value::Flag(true)));
            assert_eq!(sound.control.value(), sound.default);
            assert_eq!(table.key, spec::key(id, "items"));
            assert_eq!(view.form.read(cx).value(&format!("record {id} items 1:b name")), Some(Value::Text("B".into())));
            assert_eq!(view.plugin_entry(id).unwrap().values["items"], items("X"));
        });
        example.saved(id, Some(true), Some("X")).await;
        release.send(()).unwrap();
        settle(&view, cx).await;
        example.saved(id, Some(true), Some("B")).await;
        example.notice(id, true, "B");
        overview(&view, cx, total);
        assert_eq!(count(cx, "Reset Items"), total / 2);
        assert_eq!(count(cx, "Reset Sound"), total / 2);
    }
    for (id, left) in [(RUST, 2), (NODE, 0)] {
        let release = pause(&view, cx);
        press(cx, Role::Button, "Reset Items");
        overview(&view, cx, left + 1);
        assert_eq!(count(cx, "Reset Items"), left / 2);
        press(cx, Role::Button, "Reset Sound");
        overview(&view, cx, left);
        turn(&view, cx, pages::PLUGINS, Some(id));
        assert_eq!(count(cx, "Reset Sound") + count(cx, "Reset Items"), 0);
        example.saved(id, Some(true), Some("B")).await;
        release.send(()).unwrap();
        settle(&view, cx).await;
        example.saved(id, None, None).await;
        example.notice(id, true, "B");
        example.notice(id, true, "B");
        if id == RUST { example.saved(NODE, Some(true), Some("B")).await; }
        overview(&view, cx, left);
    }
    assert_eq!(view.read_with(cx, |view, _| view.changes), before + 12);
    cx.update(|window, _| window.remove_window());
    example.kernel.close().await;
    assert!(example.changes.try_recv().is_err());
}

#[gpui::test]
async fn duplicate_rows_are_marked_as_drafts_and_can_be_fixed_or_discarded_without_writing(cx: &mut TestAppContext) {
    let mut example = Example::new(cx);
    example.add(NODE, FIELDS);
    example.start(NODE);
    let (view, cx) = example.open(NODE, cx);
    settle(&view, cx).await;
    let before = view.read_with(cx, |view, _| view.changes);
    let typed = |value| FormTyped { key: format!("record {NODE} items 1:b name").into(), value };
    cx.update(|window, cx| view.update(cx, |view, cx| {
        let form = view.form.clone();
        for text in ["X", "B"] {
            view.note_typed(&form, &typed(Some(Value::Text(text.into()))), window, cx);
            assert!(view.changed_sections().is_empty());
        }
        view.note_typed(&form, &typed(None), window, cx);
    }));
    for correct in [true, false] {
        turn(&view, cx, pages::PLUGINS, Some(NODE));
        edit(&view, cx, NODE, "A");
        overview(&view, cx, 1);
        assert_eq!(count(cx, "Reset Items"), 1);
        view.read_with(cx, |view, _| {
            let sections = view.changed_sections();
            let row = &sections[0].fields[0];
            assert!(row.help.contains("Unsaved draft") && !row.wrong.is_empty());
            assert!(!view.forms.owners[NODE].overridden("items"));
        });
        if correct {
            edit(&view, cx, NODE, "B");
        } else {
            cx.update(|_, cx| Theme::new(&Spec { lang: Lang::Zh, ..Spec::default() }).install(cx));
            assert_eq!(count(cx, "恢复默认 项目"), 1);
            view.read_with(cx, |view, _| {
                let sections = view.changed_sections();
                assert_eq!(sections[0].title, "已装插件 · 示例");
                assert!(sections[0].fields[0].help.contains("未保存的草稿"));
            });
            press(cx, Role::Button, "恢复默认 项目");
            cx.update(|_, cx| Theme::new(&Spec { lang: Lang::En, ..Spec::default() }).install(cx));
            cx.run_until_parked();
        }
        settle(&view, cx).await;
        overview(&view, cx, 0);
        assert_eq!(view.read_with(cx, |view, _| view.changes), before);
        example.saved(NODE, None, None).await;
    }
    cx.update(|window, _| window.remove_window());
    example.kernel.close().await;
    assert!(example.changes.try_recv().is_err());
}
