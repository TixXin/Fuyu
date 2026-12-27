use std::{
    fs,
    path::Path,
    sync::{Arc, mpsc},
    thread,
    time::Duration,
};

use app_kernel::{Hears, Kernel, Launch, Launching, Options, Patience, Runner, SettingsError, Why};
use fuyu_api::PluginRuntime::{self, Node, Rust};
use serde_json::{Value, json};

use super::{
    Conflict, InvalidData, NOTICES, NoticeEdit, NoticeSourceEdit, NoticeSwitchEdit, Saved, Source,
    Unavailable, Unchanged, WriteFailed, listen, setup, stored,
};
use crate::NoticeSourceState::{Blocked, Ready};

const A: &str = "@north/timer";
const B: &str = "@south/timer";
const OTHER: &str = "@away/timer";

struct Host {
    node: bool,
}

impl Runner for Host {
    fn available(&self, runtime: PluginRuntime) -> bool {
        runtime == Rust || self.node
    }

    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        panic!("保存通知不应启动插件")
    }
}

fn kernel(home: &Path, node: bool) -> Arc<Kernel> {
    Arc::new(Kernel::new(Options {
        home: home.join("engine"),
        runner: Arc::new(Host { node }),
        tells: Arc::new(|_| {}),
        locale: "zh-CN".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: Default::default(),
        limits: Default::default(),
        runtime: tokio::runtime::Handle::current(),
    }))
}

async fn install(kernel: &Kernel, home: &Path, id: &str, runtime: PluginRuntime) {
    let folder = home.join("fixtures").join(id).join(runtime.as_str());
    fs::create_dir_all(&folder).unwrap();
    let entry = if runtime == Node { "plugin.mjs" } else { "plugin.wasm" };
    fs::write(folder.join(entry), "").unwrap();
    let manifest = format!(r#"
id = "{id}"
runtime = "{}"
version = "1.0"
license = "MIT"
icon = "box"
title = {{ zh = "计时器", en = "Timer" }}
summary = {{ zh = "", en = "" }}
start_if = "setting:place"
settings = [{{ key = "place", kind = "folder", title = {{ zh = "位置", en = "Location" }}, default = "" }}]
points = [
    {{ kind = "island.banner/v2", id = "bell", title = {{ zh = "提醒", en = "Bell" }} }},
    {{ kind = "island.banner/v2", id = "end", title = {{ zh = "结束", en = "End" }} }}
]
"#, runtime.as_str());
    fs::write(folder.join("plugin.toml"), manifest).unwrap();
    kernel.install(folder, false, Patience::User).await.unwrap();
}

fn choice(enabled: bool) -> NoticeSourceEdit {
    NoticeSourceEdit { enabled: Some(Some(enabled)), ..Default::default() }
}

fn batch() -> NoticeEdit {
    NoticeEdit {
        paused: Some(true),
        sources: [((A.into(), "bell".into()), choice(true))].into(),
        order: Some(vec![A.into(), B.into()]),
        ..Default::default()
    }
}

#[tokio::test]
async fn replacing_only_the_second_ranked_timer_rejects_the_entire_batch_and_stale_undo() {
    for (first, second) in [(Rust, Rust), (Node, Node), (Rust, Node), (Node, Rust)] {
        let (home, kept, desk) = setup();
        let kernel = kernel(home.path(), true);
        install(&kernel, home.path(), A, first).await;
        install(&kernel, home.path(), B, second).await;
        desk.ready(kernel.clone());
        let inherited = json!({"wishes":{
            "order":[B, OTHER, A], "sources_on":[[OTHER,"bell"]], "future":3
        }});
        kept.set("island", &inherited).unwrap();
        let shown = desk.notice_snapshot().unwrap();
        assert_eq!(shown.source_state(A, "bell"), Ready(first));
        assert_eq!(shown.source_state(B, "bell"), Ready(second));
        let heard = listen(&kept);
        let edit = batch();
        install(&kernel, home.path(), B, second).await;
        assert_eq!(desk.edit_notices_from(&shown, &edit), Err(Conflict));
        assert!(kept.get::<Value>(NOTICES).unwrap().is_none());
        assert!(heard.try_recv().is_err());

        let confirmed = desk.notice_snapshot().unwrap();
        assert_eq!(desk.edit_notices_from(&confirmed, &edit), Ok(Saved));
        assert_eq!(desk.edit_notices_from(&confirmed, &edit), Ok(Unchanged));
        let after = desk.notice_snapshot().unwrap();
        assert_eq!(confirmed.check_applied(&after, &edit), Ok(()));
        assert_eq!(shown.check_applied(&after, &edit), Err(Conflict));
        let saved = json!({"paused":true,"wishes":{
            "order":[A, OTHER, B], "sources_on":[[OTHER,"bell"],[A,"bell"]], "future":3
        }});
        assert_eq!(stored(&kept), saved);
        assert_eq!(kept.get::<Value>("island").unwrap(), Some(inherited));
        assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES]);

        let undo = NoticeEdit {
            paused: Some(false),
            sources: [((A.into(), "bell".into()), NoticeSourceEdit {
                enabled: Some(None), ..Default::default()
            })].into(),
            order: Some(vec![B.into(), A.into()]),
            ..Default::default()
        };
        kernel.uninstall(B, true).await.unwrap();
        assert_eq!(desk.edit_notices_from(&after, &undo), Err(Conflict));
        install(&kernel, home.path(), B, second).await;
        assert_eq!(desk.edit_notices_from(&after, &undo), Err(Conflict));
        assert_eq!(desk.edit_notices_from(&after, &edit), Err(Conflict));
        assert_eq!(stored(&kept), saved);
        assert!(heard.try_recv().is_err());
        kernel.close().await;
    }
}

#[tokio::test]
async fn two_banners_share_one_gate_but_each_must_be_declared() {
    let (home, kept, desk) = setup();
    let kernel = kernel(home.path(), true);
    let not_ready = desk.notice_snapshot().unwrap();
    desk.ready(kernel.clone());
    let absent = desk.notice_snapshot().unwrap();
    install(&kernel, home.path(), A, Node).await;
    let shown = desk.notice_snapshot().unwrap();
    let mut edit = NoticeEdit {
        sources: [((A.into(), "bell".into()), choice(true)), ((A.into(), "end".into()), choice(false))].into(),
        switches: [(A.into(), NoticeSwitchEdit { lights: Some(false), ..Default::default() })].into(),
        order: Some(vec![A.into()]),
        ..Default::default()
    };
    let heard = listen(&kept);
    for snapshot in [&not_ready, &absent] {
        assert_eq!(desk.edit_notices_from(snapshot, &edit), Err(Unavailable));
    }
    edit.sources.insert((A.into(), "missing".into()), choice(true));
    assert_eq!(desk.edit_notices_from(&shown, &edit), Err(Conflict));
    assert!(heard.try_recv().is_err());
    edit.sources.remove(&(A.into(), "missing".into()));
    assert_eq!(desk.edit_notices_from(&shown, &edit), Ok(Saved));
    assert_eq!(stored(&kept), json!({"wishes":{
        "sources_on":[[A,"bell"]], "sources_off":[[A,"end"]],
        "switches":{(A):{"lights":false}}, "order":[A]
    }}));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES]);
    kernel.close().await;
}

#[tokio::test]
async fn a_busy_provider_blocks_each_kind_of_edit_but_not_a_global_pause() {
    let (home, kept, desk) = setup();
    let kernel = kernel(home.path(), true);
    install(&kernel, home.path(), A, Rust).await;
    install(&kernel, home.path(), B, Node).await;
    desk.ready(kernel.clone());
    let shown = desk.notice_snapshot().unwrap();
    let heard = listen(&kept);
    let pause = NoticeEdit { paused: Some(true), order: Some(Vec::new()), ..Default::default() };
    let switch = NoticeSwitchEdit { lights: Some(false), ..Default::default() };
    kernel.try_with_installed_providers([B].into(), || {
        thread::scope(|scope| scope.spawn(|| {
            for edit in [
                batch(),
                NoticeEdit { order: Some(vec![B.into(), A.into()]), ..pause.clone() },
                NoticeEdit { switches: [(B.into(), switch)].into(), ..pause.clone() },
                NoticeEdit { sources: [((B.into(), "bell".into()), choice(true))].into(), ..pause.clone() },
            ] {
                assert_eq!(desk.edit_notices_from(&shown, &edit), Err(Unavailable));
                assert_eq!(kernel.try_with_installed_providers([A].into(), || ()), Ok(()));
            }
            assert!(kept.get::<Value>(NOTICES).unwrap().is_none());
            assert_eq!(desk.edit_notices_from(&shown, &pause), Ok(Saved));
        }).join().unwrap());
    }).unwrap();
    assert_eq!(stored(&kept), json!({"paused":true}));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES]);
    kernel.close().await;
}

#[tokio::test]
async fn both_installations_stay_guarded_through_the_single_preference_commit() {
    let (home, kept, desk) = setup();
    let kernel = kernel(home.path(), true);
    install(&kernel, home.path(), A, Node).await;
    install(&kernel, home.path(), B, Rust).await;
    desk.ready(kernel.clone());
    let shown = desk.notice_snapshot().unwrap();
    let (committed, heard) = mpsc::channel();
    let timeout = Duration::from_secs(5);
    kept.on_change(move |part| {
        let (finish, wait) = mpsc::channel::<()>();
        committed.send((part.to_owned(), finish)).unwrap();
        let _ = wait.recv_timeout(timeout);
    });
    thread::scope(|scope| {
        let saving = scope.spawn(|| desk.edit_notices_from(&shown, &batch()));
        let (part, finish) = heard.recv_timeout(timeout).unwrap();
        assert_eq!(part, NOTICES);
        for id in [A, B] {
            assert_eq!(kernel.try_with_installed_providers([id].into(), || ()), Err(SettingsError::Busy));
        }
        let reverse = NoticeEdit { order: Some(vec![B.into(), A.into()]), ..Default::default() };
        assert_eq!(desk.edit_notices_from(&shown, &reverse), Err(Unavailable));
        finish.send(()).unwrap();
        assert_eq!(saving.join().unwrap(), Ok(Saved));
    });
    assert!(heard.try_recv().is_err());
    assert_eq!(kernel.try_with_installed_providers([B, A].into(), || ()), Ok(()));
    assert_eq!(stored(&kept)["wishes"]["order"], json!([A, B]));
    kernel.close().await;
}

#[tokio::test]
async fn disabled_and_blocked_providers_do_not_commit_global_changes() {
    let (home, kept, desk) = setup();
    let kernel = kernel(home.path(), false);
    install(&kernel, home.path(), A, Rust).await;
    install(&kernel, home.path(), B, Node).await;
    desk.ready(kernel.clone());
    let shown = desk.notice_snapshot().unwrap();
    assert_eq!(shown.source_state(B, "bell"), Blocked);
    let heard = listen(&kept);
    assert_eq!(desk.edit_notices_from(&shown, &batch()), Err(Unavailable));
    kernel.turn_off(A, Why::User).await.unwrap();
    let edit = NoticeEdit { order: None, ..batch() };
    assert_eq!(desk.edit_notices_from(&shown, &edit), Err(Conflict));
    assert!(kept.get::<Value>(NOTICES).unwrap().is_none());
    assert!(heard.try_recv().is_err());
    kernel.close().await;
}

#[tokio::test]
async fn invalid_data_and_a_failed_write_release_every_provider_without_notifying() {
    let (home, kept, desk) = setup();
    let kernel = kernel(home.path(), true);
    install(&kernel, home.path(), A, Rust).await;
    install(&kernel, home.path(), B, Node).await;
    desk.ready(kernel.clone());
    let shown = desk.notice_snapshot().unwrap();
    let edit = batch();
    let path = home.path().join("settings.json");
    fs::create_dir(&path).unwrap();
    let heard = listen(&kept);
    assert_eq!(desk.edit_notices_from(&shown, &edit), Err(WriteFailed));
    assert!(kept.get::<Value>(NOTICES).unwrap().is_none());
    assert!(heard.try_recv().is_err());
    fs::remove_dir(path).unwrap();
    let damaged = json!({"wishes":{"order":false}});
    kept.set(NOTICES, &damaged).unwrap();
    assert_eq!(desk.edit_notices_from(&shown, &edit), Err(InvalidData));
    assert_eq!(stored(&kept), damaged);
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES]);
    assert_eq!(kernel.try_with_installed_providers([A, B].into(), || ()), Ok(()));
    kernel.close().await;
}
