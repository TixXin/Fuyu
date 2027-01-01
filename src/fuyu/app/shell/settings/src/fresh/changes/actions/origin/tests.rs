use std::{
    fs,
    sync::{Arc, atomic::{AtomicUsize, Ordering}},
    time::{Duration, Instant},
};

use app_kernel::{Hears, Kernel, Launch, Launching, Options, Patience, Preferences, Runner, Running, Source, Status};
use app_kit::form::FormAction;
use fuyu_api::{Inbound, Outbound, PluginRuntime, Ready, raw, read_batch};
use gpui::{Entity, Role, TestAppContext, VisualTestContext};

use super::{FreshSettings, super::State};
use crate::{Desk, Target, tests::screen::{has, open_on, press, wait}};

const PAGE: &str = "@lab/alpha";
const OWNER: &str = "@lab/beta";
const KEY: &str = "@lab/beta block send";
const RUN: &str = "Run · Beta · Submit";
const CONFIRM: &str = "Confirm · Beta · Submit";
const FIELD: &str = r#"settings = [{ key="memo", kind="text", title={zh="便签",en="Memo"}, default="" }]"#;
const ACTION: &str = r#"
settings = [{ key="visible", kind="toggle", default=true, title={zh="显示",en="Visible"} }]
commands = [{ id="submit", title={zh="提交",en="Submit"} }]
settings_blocks = [{ id="send", kind="action", target="@lab/alpha", command="submit", title={zh="提交",en="Submit"}, show_if={key="visible",is=true}, confirm={zh="确认提交",en="Confirm"} }]
"#;

struct Host(Arc<AtomicUsize>);
struct Instance(Arc<dyn Hears>, Arc<AtomicUsize>);

impl Runner for Host {
    fn available(&self, _: PluginRuntime) -> bool { true }

    fn launch(&self, _: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
        let instance = Instance(hears, self.0.clone());
        Box::pin(async move { Ok(Arc::new(instance) as Arc<dyn Running>) })
    }
}

impl Running for Instance {
    fn turn(&self, _: u32, batch: Vec<u8>) {
        let replies: Vec<_> = read_batch(&batch).into_iter().filter_map(|message| match message.unwrap() {
            Inbound::Start(start) => Some(Outbound::Done { id: start.id, body: raw(&Ready::default()).unwrap() }),
            Inbound::Stop { id } => Some(Outbound::Done { id, body: raw(&()).unwrap() }),
            Inbound::Command { id, command, .. } => {
                assert_eq!(command, "submit");
                self.1.fetch_add(1, Ordering::Relaxed);
                Some(Outbound::Done { id, body: raw(&()).unwrap() })
            }
            _ => None,
        }).collect();
        self.0.answer(serde_json::to_vec(&replies).unwrap(), true);
    }

    fn stop(&self) {}
}

fn until(cx: &mut VisualTestContext, view: &Entity<FreshSettings>, ready: impl Fn(&FreshSettings) -> bool) {
    let start = Instant::now();
    loop {
        cx.run_until_parked();
        if view.read_with(cx, |view, _| ready(view)) { return; }
        assert!(start.elapsed() < Duration::from_secs(5), "没有等到设置窗口更新");
        std::thread::yield_now();
    }
}

fn reload(cx: &mut VisualTestContext, view: &Entity<FreshSettings>) {
    let before = cx.update(|_, cx| view.update(cx, |view, cx| {
        view.reload(cx);
        view.known.stamp
    }));
    until(cx, view, |view| view.known.stamp > before);
}

fn attached_action(cx: &mut TestAppContext, page: &str, owner: &str) {
    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
    let home = tempfile::tempdir().unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let kernel = Arc::new(Kernel::new(Options {
        home: home.path().join("engine"),
        runner: Arc::new(Host(calls.clone())),
        tells: Arc::new(|_| {}),
        locale: "en".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: Default::default(),
        limits: Default::default(),
        runtime: runtime.handle().clone(),
    }));
    let install = |id: &str, kind: &str, tag: &str| {
        let folder = home.path().join(tag);
        fs::create_dir(&folder).unwrap();
        let (name, fields) = if id == PAGE { ("Alpha", FIELD) } else { ("Beta", ACTION) };
        fs::write(folder.join(if kind == "node" { "plugin.mjs" } else { "plugin.wasm" }), tag).unwrap();
        fs::write(folder.join("plugin.toml"), format!(r#"
id = "{id}"
runtime = "{kind}"
version = "1.0.0"
license = "MIT"
icon = "box"
title = {{zh="{name}",en="{name}"}}
summary = {{zh="",en=""}}
{fields}
"#)).unwrap();
        runtime.block_on(kernel.install_local(folder, Source::File, Patience::User, false)).unwrap();
        let start = Instant::now();
        while !matches!(kernel.status(id), Some(Status::Running | Status::Idle)) {
            assert!(start.elapsed() < Duration::from_secs(5), "{id} 没有启动");
            std::thread::yield_now();
        }
    };
    install(PAGE, page, "a");
    install(OWNER, owner, "b1");
    let desk = Arc::new(Desk::new(Preferences::open(home.path().join("settings.json")).0));
    desk.ready(kernel.clone());
    let (view, cx) = open_on(cx, desk, Target::Plugin(PAGE.into()), 1100.0);
    cx.update(|_, cx| view.update(cx, |view, cx| view.connect_plugins(kernel.clone(), cx)));
    until(cx, &view, |view| view.actions.ready.contains_key(KEY));
    wait(cx);
    let (form, first) = view.read_with(cx, |view, _| (view.form(), view.actions.ready[KEY].clone()));
    press(cx, Role::Button, RUN);
    reload(cx, &view);
    assert!(has(cx, CONFIRM));
    install(OWNER, owner, "b2");
    reload(cx, &view);
    assert!(has(cx, RUN));
    let second = view.read_with(cx, |view, _| view.actions.ready[KEY].clone());
    assert_ne!(first.entity_id(), second.entity_id());
    cx.update(|window, cx| view.update(cx, |view, cx| view.run_block(&first, window, cx)));
    cx.update(|_, cx| form.update(cx, |_, cx| cx.emit(FormAction::Run { key: KEY.into() })));
    cx.run_until_parked();
    assert!(view.read_with(cx, |view, _| view.actions.requests.is_empty()));

    kernel.set(OWNER, "visible", Some(false.into())).unwrap();
    reload(cx, &view);
    assert!(!view.read_with(cx, |view, _| view.actions.ready.contains_key(KEY)));
    kernel.set(OWNER, "visible", Some(true.into())).unwrap();
    reload(cx, &view);
    cx.update(|window, cx| view.update(cx, |view, cx| view.run_block(&second, window, cx)));
    assert!(view.read_with(cx, |view, _| view.form == form && view.actions.requests.is_empty()));
    press(cx, Role::Button, RUN);
    assert!(has(cx, CONFIRM));
    assert_eq!(calls.load(Ordering::Relaxed), 0);
    wait(cx);
    press(cx, Role::Button, CONFIRM);
    until(cx, &view, |view| view.actions.requests.get(KEY).is_some_and(|r| matches!(r.state, State::Responded)));
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    runtime.block_on(kernel.close());
}

#[gpui::test]
fn a_node_action_on_a_rust_page_needs_a_fresh_confirmation(cx: &mut TestAppContext) {
    attached_action(cx, "rust", "node");
}

#[gpui::test]
fn a_rust_action_on_a_node_page_needs_a_fresh_confirmation(cx: &mut TestAppContext) {
    attached_action(cx, "node", "rust");
}
