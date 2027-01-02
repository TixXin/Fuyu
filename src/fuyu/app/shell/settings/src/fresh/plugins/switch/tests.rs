use std::{fs, sync::Arc, time::{Duration, Instant}};

use app_kernel::{Hears, Kernel, Launch, Launching, Options, Patience, Preferences, Runner, Source, SwitchReason};
use gpui::{Modifiers, MouseButton, Role, TestAppContext, VisualTestContext, point, px};

use crate::{Desk, Target, tests::screen::{nodes, open_on, show, wait}};

const ID: &str = "@two/clock";

struct NoNode;

impl Runner for NoNode {
    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        panic!("缺少 Node 时不应启动插件")
    }
}

fn settle(cx: &mut VisualTestContext, mut ready: impl FnMut(&mut VisualTestContext) -> bool) {
    let start = Instant::now();
    loop {
        cx.run_until_parked();
        if ready(cx) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "未等到插件开关刷新");
        std::thread::yield_now();
    }
}

#[gpui::test]
fn the_original_press_survives_a_refresh_but_not_a_reinstall(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("sample");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("plugin.mjs"), "").unwrap();
    fs::write(folder.join("plugin.toml"), format!(r#"
id = "{ID}"
runtime = "node"
version = "1.0.0"
license = "MIT"
icon = "clock"
title = {{ zh = "时钟", en = "Clock" }}
summary = {{ zh = "", en = "" }}
"#)).unwrap();
    let kernel = Arc::new(Kernel::new(Options {
        home: home.path().join("engine"),
        runner: Arc::new(NoNode),
        tells: Arc::new(|_| {}),
        locale: "en".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: Default::default(),
        limits: Default::default(),
        runtime: runtime.handle().clone(),
    }));
    let install = || runtime.block_on(kernel.install_local(folder.clone(), Source::File, Patience::User, true)).unwrap();
    install();
    let desk = Arc::new(Desk::new(Preferences::open(home.path().join("prefs.json")).0));
    desk.ready(kernel.clone());
    let (view, cx) = open_on(cx, desk, Target::Plugin(ID.into()), 980.0);
    wait(cx);
    let all = nodes(cx);
    let switch = all.iter().find(|node| node.role() == Role::Switch && node.label().is_some_and(|s| s.contains(ID))).unwrap();
    let bounds = switch.bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let centre = point(
        px(((bounds.x0 + bounds.x1) / 2.0 / scale) as f32),
        px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32),
    );
    let retry = |cx: &mut VisualTestContext| nodes(cx).iter().any(|node| {
        node.role() == Role::Button && node.label().is_some_and(|s| s.starts_with("Retry start") && s.contains(ID))
    });
    assert!(!retry(cx));
    for replace in [true, false] {
        let old = view.read_with(cx, |view, _| Arc::clone(&view.known.facts));
        cx.simulate_mouse_down(centre, MouseButton::Left, Modifiers::default());
        if replace {
            install();
        }
        cx.update(|_, cx| view.update(cx, |view, cx| view.reload(cx)));
        settle(cx, |cx| view.read_with(cx, |view, _| !Arc::ptr_eq(&old, &view.known.facts)));
        view.read_with(cx, |view, _| {
            let original = old.card(ID).unwrap();
            assert!(view.known.switches.for_card(original).is_ok());
            assert!(view.known.switch_for(original).is_err());
        });
        cx.simulate_mouse_up(centre, MouseButton::Left, Modifiers::default());
        settle(cx, |cx| view.read_with(cx, |view, _| !view.switch_busy(ID)));
        let saved = &kernel.plugins_with_switches()[0].1;
        assert_eq!(saved.off(), replace.then_some(SwitchReason::User));
        assert_eq!(saved.saved_on(), !replace);
        assert_eq!(retry(cx), !replace);
    }
    cx.simulate_click(centre, Modifiers::default());
    settle(cx, |cx| view.read_with(cx, |view, _| !view.switch_busy(ID)));
    assert_eq!(kernel.plugins_with_switches()[0].1.off(), Some(SwitchReason::User));
    assert!(!retry(cx));
    runtime.block_on(kernel.close());
}

#[gpui::test]
fn a_switch_turned_in_the_list_is_reported_by_the_plugins_name(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("sample");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("plugin.mjs"), "").unwrap();
    fs::write(folder.join("plugin.toml"), format!(r#"
id = "{ID}"
runtime = "node"
version = "1.0.0"
license = "MIT"
icon = "clock"
title = {{ zh = "时钟", en = "Clock" }}
summary = {{ zh = "", en = "" }}
"#)).unwrap();
    let kernel = Arc::new(Kernel::new(Options {
        home: home.path().join("engine"),
        runner: Arc::new(NoNode),
        tells: Arc::new(|_| {}),
        locale: "en".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: Default::default(),
        limits: Default::default(),
        runtime: runtime.handle().clone(),
    }));
    runtime.block_on(kernel.install_local(folder, Source::File, Patience::User, true)).unwrap();
    let desk = Arc::new(Desk::new(Preferences::open(home.path().join("prefs.json")).0));
    desk.ready(kernel.clone());
    let (view, cx) = open_on(cx, desk, Target::Page(crate::PLUGINS), 980.0);
    wait(cx);
    let on = !kernel.plugins_with_switches()[0].1.saved_on();
    let all = nodes(cx);
    let switch = all.iter().find(|node| node.role() == Role::Switch && node.label().is_some_and(|s| s.contains(ID))).unwrap();
    let bounds = switch.bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    cx.simulate_click(point(
        px(((bounds.x0 + bounds.x1) / 2.0 / scale) as f32),
        px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32),
    ), Modifiers::default());
    settle(cx, |cx| {
        kernel.plugins_with_switches()[0].1.saved_on() == on && view.read_with(cx, |view, _| !view.switch_busy(ID))
    });
    let said: Vec<String> = nodes(cx).iter()
        .filter(|node| node.role() == Role::Status)
        .filter_map(|node| node.label().map(str::to_owned))
        .collect();
    assert!(said.iter().any(|line| line.starts_with("Clock · ")), "{said:?}");
    assert!(!said.iter().any(|line| line.starts_with(ID)), "{said:?}");
    runtime.block_on(kernel.close());
}

#[gpui::test]
fn a_source_without_installation_snapshots_is_read_only(cx: &mut TestAppContext) {
    let (told, _, cx) = show(cx, Target::Page(crate::PLUGINS), 980.0);
    let all = nodes(cx);
    assert!(all.iter().any(|node| node.role() == Role::Status && node.label().is_some_and(|s| s.contains("Switch state unknown"))));
    assert!(!all.iter().any(|node| node.role() == Role::Switch && node.label().is_some_and(|s| s.contains("first"))));
    assert!(told.take().is_empty());
}

struct SuspendedNode;

impl Runner for SuspendedNode {
    fn available(&self, runtime: fuyu_api::PluginRuntime) -> bool {
        matches!(runtime, fuyu_api::PluginRuntime::Rust | fuyu_api::PluginRuntime::Node)
    }

    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        Box::pin(async {
            Err(app_kernel::Refusal::Suspended(
                "Node 多次退出，已暂停。请稍后重新启用 / Node stopped repeatedly. Enable again later."
                    .into(),
            ))
        })
    }
}

#[gpui::test]
fn suspended_node_plugin_shows_paused_status_instead_of_missing_node(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("sample");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("plugin.mjs"), "").unwrap();
    fs::write(folder.join("plugin.toml"), format!(r#"
id = "{ID}"
runtime = "node"
version = "1.0.0"
license = "MIT"
icon = "clock"
title = {{ zh = "时钟", en = "Clock" }}
summary = {{ zh = "", en = "" }}
"#)).unwrap();
    let kernel = Arc::new(Kernel::new(Options {
        home: home.path().join("engine"),
        runner: Arc::new(SuspendedNode),
        tells: Arc::new(|_| {}),
        locale: "en".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: Default::default(),
        limits: Default::default(),
        runtime: runtime.handle().clone(),
    }));
    runtime.block_on(kernel.install_local(folder, Source::File, Patience::User, false)).unwrap();
    let part = home.path().join("part");
    fs::create_dir(&part).unwrap();
    fs::write(part.join("plugin.mjs"), "").unwrap();
    fs::write(part.join("plugin.toml"), format!(r#"
id = "@two/part"
part_of = "{ID}"
runtime = "node"
version = "1.0.0"
license = "MIT"
icon = "clock"
title = {{ zh = "秒针", en = "Second hand" }}
summary = {{ zh = "", en = "" }}
"#)).unwrap();
    runtime.block_on(kernel.install_local(part, Source::File, Patience::User, false)).unwrap();
    let start = Instant::now();
    while [ID, "@two/part"].iter().any(|id| !matches!(kernel.status(id), Some(app_kernel::Status::Broken { .. }))) {
        assert!(start.elapsed() < Duration::from_secs(5), "未等到插件暂停");
        std::thread::yield_now();
    }
    assert!(kernel.plugins_with_switches().iter().all(|(_, switch)| switch.suspended()));
    let desk = Arc::new(Desk::new(Preferences::open(home.path().join("prefs.json")).0));
    desk.ready(kernel.clone());
    let (_, cx) = open_on(cx, desk, Target::Plugin(ID.into()), 980.0);
    wait(cx);
    let labels: Vec<String> = nodes(cx)
        .into_iter()
        .filter_map(|node| node.label().map(str::to_owned))
        .collect();
    assert!(labels.iter().any(|s| s.contains("Paused")), "{labels:?}");
    assert!(labels.iter().any(|s| s.contains("Second hand") && s.contains("Paused")), "{labels:?}");
    assert!(labels.iter().any(|s| s.contains("Node stopped repeatedly. Enable again later.")), "{labels:?}");
    assert!(!labels.iter().any(|s| s.contains("Download Node to run this plugin")), "{labels:?}");
    assert!(!labels.iter().any(|s| s.contains("Needs Node")), "{labels:?}");
    assert!(!labels.iter().any(|s| s.contains("Not working")), "{labels:?}");
    runtime.block_on(kernel.close());
}
