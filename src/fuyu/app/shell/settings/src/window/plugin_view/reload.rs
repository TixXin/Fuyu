use std::{cell::RefCell, fs, rc::Rc, time::Duration};

use app_kernel::{Hears, Launch, Launching, News, Options, Patience, Runner, Running, Status};
use app_kit::{Lang, Spec, Theme, install};
use futures::channel::oneshot;
use fuyu_api::{Inbound, Outbound, PluginRuntime, Ready, SettingsOptions, SettingsQuery, raw, read_batch};
use gpui::{KeyUpEvent, Keystroke, Modifiers, Role, TestAppContext, VisualTestContext, point, px, size};
use serde_json::json;
use tokio::sync::Notify;

use super::*;
use crate::{Target, tests::{entry, lock, setting, source::Told}};

const ID: &str = "@demo/screens";
const FIELDS: &str = r#"
id = "@demo/screens"
version = "1.0.0"
license = "MIT"
icon = "screen"
title = { zh = "屏幕", en = "Screen" }
summary = { zh = "布局", en = "Layout" }
settings = [
  { key = "screen", kind = "text", default = "wide", title = { zh = "屏幕", en = "Screen" } },
  { key = "layout", kind = "select", default = "single", options_from = "layouts", depends_on = ["screen"], title = { zh = "布局", en = "Layout" } },
  { key = "note", kind = "text", default = "", title = { zh = "备注", en = "Note" } },
  { key = "file", kind = "file", default = "", title = { zh = "文件", en = "File" } }
]
"#;

struct Host;
struct Instance(Arc<dyn Hears>);

impl Runner for Host {
    fn available(&self, _: PluginRuntime) -> bool { true }

    fn launch(&self, _: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
        Box::pin(async move { Ok(Arc::new(Instance(hears)) as Arc<dyn Running>) })
    }
}

impl Running for Instance {
    fn stop(&self) {}

    fn turn(&self, _: u32, batch: Vec<u8>) {
        let replies: Vec<_> = read_batch(&batch).into_iter().filter_map(|message| match message.unwrap() {
            Inbound::Start(start) => Some(Outbound::Done { id: start.id, body: raw(&Ready::default()).unwrap() }),
            Inbound::Stop { id } => Some(Outbound::Done { id, body: raw(&()).unwrap() }),
            _ => None,
        }).collect();
        self.0.answer(serde_json::to_vec(&replies).unwrap(), true);
    }
}

fn click(cx: &mut VisualTestContext, role: Role, label: &str) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let at = cx.update(|window, _| {
        let tree = window.last_a11y_tree_update().unwrap();
        let (_, node) = tree.nodes.iter().find(|(_, n)| n.role() == role && n.label() == Some(label)).unwrap();
        let bounds = node.bounds().unwrap();
        let scale = f64::from(window.scale_factor());
        assert!(bounds.x0 >= 0.0 && bounds.x1 <= 480.0 * scale + 1.0);
        point(px(((bounds.x0 + bounds.x1) / 2.0 / scale) as f32), px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32))
    });
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

async fn settle(view: &Entity<SettingsWindow>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| view.update(cx, |view, _| std::mem::replace(&mut view.queue, Task::ready(())))).await;
    cx.run_until_parked();
}

#[gpui::test]
async fn reload_reads_the_installed_screen_after_writes_and_keeps_unsubmitted_text(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
    let home = tempfile::tempdir().unwrap();
    let ready = Arc::new(Notify::new());
    let running = ready.clone();
    let kernel = Arc::new(Kernel::new(Options {
        home: home.path().join("engine"), runner: Arc::new(Host), runtime: runtime.handle().clone(),
        tells: Arc::new(move |news| {
            if matches!(news, News::Status { status: Status::Running, .. }) { running.notify_one(); }
        }),
        locale: "zh-CN".into(), utc_offset_min: Box::new(|| 0),
        fallback: Default::default(), limits: Default::default(),
    }));
    let install_package = |kind: &str| {
        let folder = home.path().join(kind);
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("plugin.toml"), format!("runtime = \"{kind}\"\n{FIELDS}")).unwrap();
        fs::write(folder.join(if kind == "rust" { "plugin.wasm" } else { "plugin.mjs" }), "example").unwrap();
        runtime.block_on(async {
            kernel.install(folder, false, Patience::User).await.unwrap();
            tokio::time::timeout(Duration::from_secs(5), ready.notified()).await.unwrap();
        });
    };
    install_package("rust");
    cx.update(|cx| install(Theme::new(&Spec { lang: Lang::Zh, ..Spec::default() }), cx));
    let source = Arc::new(Told::default());
    let calls = Rc::new(RefCell::new(Vec::new()));
    let pending = Rc::new(RefCell::new(Vec::new()));
    let (log, waits) = (calls.clone(), pending.clone());
    let (given, engine) = (source.clone(), kernel.clone());
    let (view, cx) = cx.add_window_view(move |window, cx| {
        let mut view = SettingsWindow::new(given, Target::Plugin(ID.into()), window, cx);
        view.connect_plugin_pages(engine, |_, _, _, _, _, _| None, window, cx);
        view.connect_plugin_options(move |plugin, query| {
            assert_eq!(plugin, ID);
            log.borrow_mut().push(query);
            let (send, receive) = oneshot::channel();
            waits.borrow_mut().push(send);
            Box::pin(async move { receive.await.unwrap() })
        }, window, cx);
        view
    });
    cx.simulate_resize(size(px(480.0), px(900.0)));
    cx.simulate_accessibility_activation();
    settle(&view, cx).await;
    let query = |screen| SettingsQuery {
        key: "layout".into(), options_from: "layouts".into(), values: [("screen".into(), json!(screen))].into(),
        query: String::new(),
    };
    assert_eq!(*calls.borrow(), [query("wide")]);
    let old = pending.borrow_mut().pop().unwrap();
    kernel.set(ID, "screen", Some(json!("portrait"))).unwrap();
    click(cx, Role::TextInput, "备注");
    cx.simulate_input("draft");
    click(cx, Role::Button, "重新读取");
    settle(&view, cx).await;
    assert!(old.is_canceled());
    assert_eq!(*calls.borrow(), [query("wide"), query("portrait")]);
    pending.borrow_mut().pop().unwrap().send(Ok(SettingsOptions { key: "layout".into(), items: vec![] })).unwrap();
    cx.run_until_parked();
    cx.update(|window, cx| view.update(cx, |view, cx| {
        assert_eq!(view.review["@demo/screens note"], Some(json!("draft")));
        assert!(view.problem.as_ref().is_some_and(|message| !message.contains("draft")));
        assert_eq!(view.form.read(cx).value("@demo/screens note"), Some(InputValue::Text("".into())));
        assert_eq!(view.form.read(cx).value("@demo/screens layout"), Some(InputValue::Text("single".into())));
        view.turn(PLUGINS, Some(ID.into()), window, cx);
        assert!(view.problem.as_ref().is_some_and(|message| message.contains("draft")));
        view.change("@demo/screens screen", &InputValue::Text("wide".into()), window, cx);
        let target = view.reload_target().unwrap();
        view.read_again(&target, window, cx);
        view.read_again(&target, window, cx);
    }));
    settle(&view, cx).await;
    assert_eq!(*calls.borrow(), [query("wide"), query("portrait"), query("wide")]);
    let saved = kernel.settings_snapshot(ID).await.unwrap();
    assert_eq!(saved.values()["screen"], "wide");
    assert!(!saved.is_set("note") && !saved.is_set("layout"));
    let (target, picker) = cx.update(|_, cx| {
        let view = view.read(cx);
        (view.reload_target().unwrap(), view.forms.stamp(ID).unwrap())
    });
    install_package("node");
    kernel.set(ID, "screen", Some(json!("portrait"))).unwrap();
    cx.update(|window, cx| view.update(cx, |view, cx| {
        let form = view.form.clone();
        let typed = FormTyped { key: spec::key(ID, "screen"), value: Some(InputValue::Text("unsent".into())) };
        view.note_typed(&form, &typed, window, cx);
        view.problem = Some("earlier error".into());
        view.read_again(&target, window, cx);
    }));
    settle(&view, cx).await;
    assert_eq!(*calls.borrow(), [query("wide"), query("portrait"), query("wide"), query("portrait")]);
    cx.update(|window, cx| view.update(cx, |view, cx| {
        assert!(!view.forms.same_form(&picker));
        assert_eq!(view.review["@demo/screens screen"], Some(json!("unsent")));
        assert_eq!(view.problem.as_deref(), Some("earlier error"));
        assert_eq!(view.form.read(cx).value("@demo/screens screen"), Some(InputValue::Text("portrait".into())));
        view.read_again(&target, window, cx);
        assert!(view.loaded);
        view.picked_paths(&picker, &spec::key(ID, "file"), vec!["late".into()], window, cx);
        assert_ne!(view.problem.as_deref(), Some("earlier error"));
        window.remove_window();
    }));
    cx.run_until_parked();
    assert!(pending.borrow().iter().all(oneshot::Sender::is_canceled));
    let saved = kernel.settings_snapshot(ID).await.unwrap();
    assert!(!saved.is_set("file"));
    assert_eq!(saved.values()["screen"], "portrait");
    assert!(source.take().is_empty());
    kernel.close().await;
}

#[gpui::test]
fn only_a_visible_dynamic_form_can_reload_and_field_refresh_stays_local(cx: &mut TestAppContext) {
    cx.update(|cx| install(Theme::new(&Spec { lang: Lang::En, ..Spec::default() }), cx));
    let source = Arc::new(Told::default());
    let mut layout = setting("layout", SettingKind::Select, json!("single"));
    layout.extra.insert("options_from".into(), json!("layouts"));
    layout.extra.insert("depends_on".into(), json!(["screen"]));
    let mut screens = entry(ID, vec![setting("screen", SettingKind::Text, json!("wide")), layout]);
    screens.values.running = true;
    let mut hidden = screens.clone();
    hidden.plugin = "hidden".into();
    hidden.settings[1].extra.insert("hidden".into(), json!(true));
    let mut preview = entry("preview", vec![]);
    preview.values.running = true;
    preview.values.blocks.push(serde_json::from_value(json!({
        "id": "swatch", "kind": "preview", "view_id": "sample", "watch": []
    })).unwrap());
    let mut failed = screens.clone();
    failed.plugin = "failed".into();
    failed.values.failed = true;
    {
        let mut facts = lock(&source.facts);
        facts.cards.push(crate::tests::source::card("preview", Status::Running));
        facts.entries = vec![screens, hidden, preview, failed, entry("plain", vec![setting("sound", SettingKind::Toggle, json!(true))])];
    }
    let calls = Rc::new(RefCell::new(Vec::new()));
    let log = calls.clone();
    let given = source.clone();
    let (view, cx) = cx.add_window_view(move |window, cx| {
        let mut view = SettingsWindow::new(given, Target::Plugin(ID.into()), window, cx);
        view.connect_plugin_options(move |_, query| {
            log.borrow_mut().push(query.values["screen"].clone());
            Box::pin(async move { Ok(SettingsOptions { key: query.key, items: vec![] }) })
        }, window, cx);
        view
    });
    cx.simulate_resize(size(px(480.0), px(900.0)));
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    lock(&source.facts).entries[0].values.insert("screen".into(), json!("portrait"));
    click(cx, Role::Button, "Refresh");
    assert_eq!(*calls.borrow(), [json!("wide"), json!("wide")]);
    for _ in 0..60 {
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
        if cx.update(|window, _| window.last_a11y_tree_update().is_some_and(|tree| {
            tree.nodes.iter().any(|(id, node)| *id == tree.focus && node.label() == Some("Reload"))
        })) {
            cx.simulate_keystrokes("enter");
            cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse("enter").unwrap() });
            cx.run_until_parked();
            break;
        }
    }
    assert_eq!(*calls.borrow(), [json!("wide"), json!("wide"), json!("portrait")]);
    cx.update(|window, cx| view.update(cx, |view, cx| {
        let target = view.reload_target().unwrap();
        let reading = view.reading;
        view.query = "layout".into();
        assert!(view.reload_target().is_none());
        view.read_again(&target, window, cx);
        view.query = SharedString::default();
        view.back_to_list(window, cx);
        view.read_again(&target, window, cx);
        for plugin in ["plain", "hidden", "preview", "failed"] {
            view.turn(PLUGINS, Some(plugin.into()), window, cx);
            assert!(view.reload_target().is_none());
            view.read_again(&target, window, cx);
        }
        view.turn(PLUGINS, Some(ID.into()), window, cx);
        assert!(view.reload_target().is_some());
        view.read_again(&target, window, cx);
        assert_eq!(view.reading, reading);
    }));
    assert!(source.take().is_empty());
}
