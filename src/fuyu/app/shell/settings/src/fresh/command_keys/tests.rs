use std::{fs, sync::Arc, time::Duration};

use app_kernel::{Hears, Kernel, Launch, Launching, News, Options, Patience, Preferences, Runner, Running};
use app_kit::{Spec, form::Value, install};
use fuyu_api::{Inbound, Outbound, PluginRuntime, Ready, raw, read_batch};
use gpui::TestAppContext;
use tokio::{runtime::Runtime, sync::Notify, time::timeout};

use super::*;
use crate::{Desk, fresh::OpenFresh};

const PLUGIN: &str = "@one/keys";
const OPEN: &str = "open-island";
const MANIFEST: &str = r#"
id = "@one/keys"
runtime = "node"
version = "1.0.0"
license = "MIT"
icon = "box"
title = { zh = "按键", en = "Keys" }
summary = { zh = "", en = "" }
commands = [{ id = "open-island", title = { zh = "打开", en = "Open" }, key = "F6" }]
"#;

struct Host;
struct Instance(Arc<dyn Hears>);

impl Runner for Host {
    fn available(&self, _: PluginRuntime) -> bool {
        true
    }

    fn launch(&self, _: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
        Box::pin(async move { Ok(Arc::new(Instance(hears)) as Arc<dyn Running>) })
    }
}

impl Running for Instance {
    fn turn(&self, _: u32, batch: Vec<u8>) {
        let replies: Vec<_> = read_batch(&batch).into_iter().filter_map(|message| match message.unwrap() {
            Inbound::Start(start) => Some(Outbound::Done { id: start.id, body: raw(&Ready::default()).unwrap() }),
            Inbound::Stop { id } => Some(Outbound::Done { id, body: raw(&()).unwrap() }),
            _ => None,
        }).collect();
        self.0.answer(serde_json::to_vec(&replies).unwrap(), true);
    }

    fn stop(&self) {}
}

fn running(home: &std::path::Path, runtime: &Runtime) -> Arc<Kernel> {
    let ready = Arc::new(Notify::new());
    let started = Arc::clone(&ready);
    let kernel = Arc::new(Kernel::new(Options {
        home: home.join("engine"),
        runner: Arc::new(Host),
        tells: Arc::new(move |news| {
            if matches!(news, News::Status { status: Status::Running, .. }) {
                started.notify_one();
            }
        }),
        runtime: runtime.handle().clone(),
        locale: "en".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: Default::default(),
        limits: Default::default(),
    }));
    let folder = home.join("plugin");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("plugin.mjs"), "unused").unwrap();
    fs::write(folder.join("plugin.toml"), MANIFEST).unwrap();
    runtime.block_on(async {
        kernel.install(folder, false, Patience::User).await.unwrap();
        timeout(Duration::from_secs(5), ready.notified()).await.unwrap();
    });
    kernel
}

#[gpui::test]
fn a_shortcut_that_was_changed_elsewhere_is_not_written_over(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let home = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
    let kernel = running(home.path(), &runtime);
    let kept = Preferences::open(home.path().join("settings.json")).0;
    let desk = Arc::new(Desk::new(kept.clone()));
    desk.ready(Arc::clone(&kernel));
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let given = OpenFresh { source: desk, kept, island: None };
    let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::new(given, window, cx));
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| view.go(crate::fresh::pages::PLUGIN_KEYS.into(), window, cx));
    let key = commands::key(PLUGIN, OPEN);
    let kept_keys = || kernel.key_snapshot(PLUGIN, OPEN).unwrap().override_key().map(str::to_owned);
    let change = |to: &'static str, cx: &mut gpui::VisualTestContext| {
        view.update_in(cx, |view, window, cx| {
            let event = app_kit::form::FormEvent::Change { key: key.clone(), value: Value::Text(to.into()) };
            view.topic_event(&event, window, cx);
        });
        cx.run_until_parked();
    };

    change("F7", cx);
    assert_eq!(kept_keys().as_deref(), Some("F7"));
    assert!(view.read_with(cx, |view, _| view.problem.is_none() && view.has_topic_undo()));
    kernel.set_key(PLUGIN, OPEN, Some("F3")).unwrap();
    change("F8", cx);
    assert_eq!(kept_keys().as_deref(), Some("F3"));
    view.read_with(cx, |view, cx| {
        let lang = Theme::of(cx).lang;
        assert!(view.problem.as_ref().is_some_and(|problem| !problem.is_note && problem.why == Word::KeysMoved.shared(lang)));
        assert_eq!(view.form.read(cx).value(&key), Some(Value::Text("F3".into())));
    });
    change("F6", cx);
    assert_eq!(kept_keys(), None);
    runtime.block_on(kernel.close());
}
