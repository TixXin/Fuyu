mod fake;

use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex, atomic::Ordering::SeqCst},
    task::{Context, Waker},
    time::Duration,
};

use app_kernel::{Kernel, Patience, PluginRecord, PluginState, Status};
use fake::{World, lock, plain};
use fuyu_api::{
    BoxFuture, Failure, Frame, Inbound,
    PluginRuntime::{self, Node, Rust},
    Point, Surface, WidgetContext,
};
use serde_json::{Value, json};
use tokio::sync::oneshot;

const ID: &str = "@one/views";
const OTHER: &str = "@two/views";
const FRAME: Frame = Frame::new(320, 180, true);
const POINTS: &str = r#"points = [
    { kind = "island.page/v2", id = "probe", title = { zh = "页", en = "Page" } },
    { kind = "plugin-window/v1", id = "doc", title = { zh = "窗", en = "Window" } },
    { kind = "widget/v2", id = "tile", title = { zh = "卡", en = "Card" } }
]"#;
type Request = BoxFuture<'static, Result<Vec<u8>, Failure>>;
type Log = Arc<Mutex<Vec<(&'static str, &'static str)>>>;

fn world() -> (World, Log) {
    let world = World::new();
    world.fakes.node.store(true, SeqCst);
    let log = Log::default();
    for name in ["a", "b", "bad"] {
        let log = log.clone();
        world.fakes.script(name, move || {
            let log = log.clone();
            plain(&[], move |message, out| {
                let kind = match message {
                    Inbound::Render { id, surface, .. } if surface.id == "probe" => {
                        if name == "bad" {
                            out.said.pop();
                            out.done(*id, Value::Null);
                        }
                        "probe"
                    }
                    Inbound::Render { id, surface, frame } => {
                        out.said.pop();
                        out.done(*id, json!([name, surface, frame]));
                        "window"
                    }
                    Inbound::RenderWidget { id, surface, frame } => {
                        out.done(*id, json!([name, surface, frame.area, frame.widget]));
                        "widget"
                    }
                    Inbound::Rows { id, surface, list, from, to } => {
                        out.done(*id, json!([name, surface, list, from, to]));
                        "rows"
                    }
                    _ => return Ok(()),
                };
                lock(&log).push((name, kind));
                Ok(())
            })
        });
    }
    (world, log)
}

fn package(world: &World, name: &str, runtime: PluginRuntime) -> PathBuf {
    let more = format!("runtime = \"{}\"\n{POINTS}", runtime.as_str());
    let folder = world.package(ID, "1.0.0", name, &more);
    if runtime == Node {
        fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    folder
}

fn owner(kernel: &Kernel, id: &str) -> PluginState {
    let Some(PluginRecord::Installed(state)) = kernel.plugin_states().remove(id) else { panic!() };
    state
}

fn window() -> Surface {
    Surface::new(Point::Window, "doc").with_instance(Some("second".into()))
}

fn card() -> Surface {
    Surface::new(Point::Widget, "tile").with_instance(Some("desktop-1".into()))
}

fn widget() -> Box<WidgetContext> {
    Box::new(WidgetContext {
        instance: "desktop-1".into(), place: "desktop".into(), size: "s".into(),
        config: [("color".into(), json!("green"))].into(), revision: 42,
    })
}

fn requests(kernel: &Kernel, state: &PluginState) -> [Request; 3] {
    [
        kernel.render_for(ID, state, window(), FRAME),
        kernel.render_widget_for(ID, state, card(), FRAME, widget()),
        kernel.rows_for(ID, state, window(), "items".into(), 7, 11),
    ]
}

async fn answered([window_view, tile, rows]: [Request; 3], name: &str) {
    let read = |answer: Vec<u8>| serde_json::from_slice::<Value>(&answer).unwrap();
    assert_eq!(read(window_view.await.unwrap()), json!([name, window(), FRAME]));
    assert_eq!(read(tile.await.unwrap()), json!([name, card(), FRAME, widget()]));
    assert_eq!(read(rows.await.unwrap()), json!([name, window(), "items", 7, 11]));
}

async fn stale(requests: [Request; 3]) {
    for request in requests {
        assert!(request.await.unwrap_err().is(Failure::PEER_GONE));
    }
}

#[tokio::test(start_paused = true)]
async fn the_first_poll_cannot_claim_another_install_or_wake_it() {
    for (from, to) in [(Rust, Rust), (Rust, Node), (Node, Node), (Node, Rust)] {
        let (w, log) = world();
        let k = &w.kernel;
        k.install(package(&w, "a", from), false, Patience::User).await.unwrap();
        w.up(ID).await;
        let a = owner(k, ID);
        let pending = requests(k, &a);
        let legacy = [
            k.render(ID, window(), FRAME),
            k.render_widget(ID, card(), FRAME, widget()),
            k.rows(ID, window(), "items".into(), 7, 11),
        ];
        k.install(package(&w, "b", to), false, Patience::User).await.unwrap();
        let b = owner(k, ID);
        w.until(|w| w.kernel.status(ID) == Some(Status::Idle)).await;
        let launches = w.fakes.launches.load(SeqCst);
        stale(pending).await;
        stale(legacy).await;
        stale(requests(k, &a)).await;
        assert_eq!(w.fakes.launches.load(SeqCst), launches);
        assert_eq!(*lock(&log), [("b", "probe")]);
        answered(requests(k, &b), "b").await;
        assert_eq!(w.fakes.launches.load(SeqCst), launches + 1);
        assert_eq!(*lock(&log), [("b", "probe"), ("b", "window"), ("b", "widget"), ("b", "rows")]);
        k.close().await;
    }
}

#[tokio::test]
async fn a_request_during_stop_only_survives_a_return_to_the_original_package() {
    for (from, to, trial) in [
        (Node, Node, "b"), (Rust, Rust, "b"), (Rust, Node, "bad"), (Node, Rust, "bad"),
    ] {
        let (w, log) = world();
        let (entered, stopping) = oneshot::channel();
        let (release, resume) = oneshot::channel();
        *lock(&w.fakes.leaving) = Some(Box::pin(async move {
            entered.send(()).unwrap();
            resume.await.unwrap();
        }));
        let k = &w.kernel;
        k.install(package(&w, "a", from), false, Patience::User).await.unwrap();
        w.up(ID).await;
        let a = owner(k, ID);
        let next = package(&w, trial, to);
        let kernel = Arc::clone(k);
        let update = tokio::spawn(async move { kernel.install(next, false, Patience::User).await });
        tokio::time::timeout(Duration::from_secs(5), stopping).await.unwrap().unwrap();
        let mut pending = requests(k, &a);
        for request in &mut pending {
            assert!(request.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
        }
        release.send(()).unwrap();
        let installed = update.await.unwrap();
        if trial == "bad" {
            assert!(installed.unwrap_err().contains("old one is back"));
            answered(pending, "a").await;
            assert_eq!(*lock(&log), [("bad", "probe"), ("a", "window"), ("a", "widget"), ("a", "rows")]);
        } else {
            installed.unwrap();
            stale(pending).await;
            assert_eq!(*lock(&log), [("b", "probe")]);
        }
        k.close().await;
    }
}

#[tokio::test]
async fn dropping_one_window_does_not_cancel_another_instances_range() {
    let (w, log) = world();
    let k = &w.kernel;
    w.install(ID, "a", POINTS).await;
    w.up(ID).await;
    let a = owner(k, ID);
    let first = window().with_instance(Some("first".into()));
    let mut cancelled = k.rows_for(ID, &a, first, "items".into(), 0, 2);
    let mut kept = k.rows_for(ID, &a, window(), "items".into(), 7, 11);
    let mut cx = Context::from_waker(Waker::noop());
    assert!(cancelled.as_mut().poll(&mut cx).is_pending());
    assert!(kept.as_mut().poll(&mut cx).is_pending());
    drop(cancelled);
    let rows: Value = serde_json::from_slice(&kept.await.unwrap()).unwrap();
    assert_eq!(rows, json!(["a", window(), "items", 7, 11]));
    assert_eq!(*lock(&log), [("a", "rows")]);
    k.close().await;
}

#[tokio::test]
async fn other_plugins_snapshots_and_reinstalls_cannot_inherit_an_owner() {
    let (w, log) = world();
    let k = &w.kernel;
    w.install(ID, "a", POINTS).await;
    w.up(ID).await;
    let a = owner(k, ID);
    w.install(OTHER, "b", POINTS).await;
    stale(requests(k, &owner(k, OTHER))).await;
    answered(requests(k, &a), "a").await;
    w.install(ID, "b", POINTS).await;
    let snapshot = k.snapshots(ID).remove(0);
    k.go_back_to(ID, &snapshot.name).await.unwrap();
    stale(requests(k, &a)).await;
    let restored = owner(k, ID);
    let pending = requests(k, &restored);
    k.uninstall(ID, false).await.unwrap();
    stale(requests(k, &restored)).await;
    w.install(ID, "a", POINTS).await;
    w.up(ID).await;
    stale(pending).await;
    stale(requests(k, &restored)).await;
    assert_eq!(*lock(&log), [("a", "window"), ("a", "widget"), ("a", "rows"), ("b", "probe"), ("a", "probe")]);
    k.close().await;
}
