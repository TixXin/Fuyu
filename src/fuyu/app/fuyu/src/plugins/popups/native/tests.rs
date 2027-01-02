use std::{collections::BTreeSet, sync::{Arc, Mutex}, time::Instant};

use app_kernel::{Kernel, Patience};
use app_kit::{Spec, install};
use app_shell_settings::NodeFailure;
use app_system_base::flow::{Heard, begin};
use futures::channel::oneshot;
use fuyu_api::{Inbound, PAGE_NSH, PageMisfit, Point};
use fuyu_contracts_island::{OpenInstance, WindowInfo};
use gpui::TestAppContext;
use tokio::runtime::{Builder, Runtime};

use super::*;
use crate::{
    offer::fake::{World, plain},
    page_program::{Controlled, PageProgram},
    plugins::{bridge::At, popups::Put},
};

const ID: &str = "@a/board";
const OTHER: &str = "@b/notes";
const POINTS: &str = r#"points = [{ kind = "plugin-window/v1", id = "board", title = { zh = "板", en = "Board" }, native_page = "assets/board/main.js", nsh = "NSH" }]"#;
const OPTIONAL_POINTS: &str = r#"points = [{ kind = "plugin-window/v1", id = "board", title = { zh = "板", en = "Board" }, native_page = "assets/board/main.js", nsh = "NSH", page_by_choice = true }]"#;

fn setup(cx: &mut TestAppContext) -> (Runtime, World, Rc<Bridge>) {
    setup_with(PAGE_NSH, cx)
}

fn setup_with(nsh: &str, cx: &mut TestAppContext) -> (Runtime, World, Rc<Bridge>) {
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let runtime = Builder::new_current_thread().enable_all().build().unwrap();
    let world = runtime.block_on(async {
        let world = World::new();
        world.fakes.script("views", || plain(&[], |message, out| {
            if let Inbound::Command { id, .. } = message { out.done(*id, json!(null)); }
            Ok(())
        }));
        world.install(ID, "views", &POINTS.replace("NSH", nsh)).await;
        world.up(ID).await;
        world
    });
    let (bridge, _) = Bridge::new(false);
    bridge.kernel.replace(Some(world.kernel.clone()));
    (runtime, world, bridge)
}

fn close(runtime: &Runtime, kernel: &Kernel) {
    runtime.block_on(kernel.close());
}

fn ensure_page_folder(world: &World, id: &str) {
    let plugin = world.kernel.plugins().into_iter().find(|plugin| &*plugin.id == id).unwrap();
    let folder = plugin.folder.join("assets").join("board");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("main.js"), "").unwrap();
}

fn drive(runtime: &Runtime, cx: &mut TestAppContext) {
    for _ in 0..4 {
        runtime.block_on(async { tokio::task::yield_now().await });
        cx.run_until_parked();
    }
}

fn wait_until(cx: &mut TestAppContext, mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < Duration::from_secs(5), "timed out waiting for native page");
        std::thread::sleep(Duration::from_millis(5));
        cx.run_until_parked();
    }
}

#[gpui::test]
fn without_the_page_program_the_plugin_draws_its_own_window(cx: &mut TestAppContext) {
    let (runtime, world, bridge) = setup(cx);
    let request = OpenInstance { window: "board".into(), ..Default::default() };
    let host = cx.update(|cx| bridge.show_window(ID, request, true, cx)).unwrap();
    assert!(host.page.borrow().is_none());
    assert!(bridge.popup(&At::new(ID, Point::Window, "board")).is_some());
    cx.update(|cx| bridge.close_popup(ID, "board", cx));
    close(&runtime, &world.kernel);
}

#[gpui::test]
fn a_page_program_that_does_not_start_leaves_a_window_that_says_so(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (runtime, world, bridge) = setup(cx);
    let program = PageProgram::given(std::env::temp_dir().join("no-such-page-program"));
    bridge.runs_native_pages_with(Arc::new(program.into()));
    let request = OpenInstance { window: "board".into(), ..Default::default() };
    let host = cx.update(|cx| bridge.show_window(ID, request, true, cx)).unwrap();
    let at = At::new(ID, Point::Window, "board");
    assert!(bridge.runs_page(&at) && bridge.is_web_window(&at));
    let start = Instant::now();
    while host.trouble.get().is_none() {
        assert!(start.elapsed() < Duration::from_secs(10), "nothing was said");
        std::thread::sleep(Duration::from_millis(5));
        cx.run_until_parked();
    }
    assert!(!bridge.runs_page(&at) && bridge.popup(&at).is_some() && bridge.is_web_window(&at));
    assert!(host.page.borrow().is_none() && !host.info.borrow().closed);
    cx.update(|cx| bridge.close_popup(ID, "board", cx));
    assert!(bridge.popups.borrow().is_empty());
    close(&runtime, &world.kernel);
}

#[gpui::test]
fn a_page_made_for_another_fuyu_leaves_a_window_that_says_who_has_to_update(cx: &mut TestAppContext) {
    for (nsh, why) in [("99.0.0", PageMisfit::TooNew), ("0.1.0", PageMisfit::TooOld)] {
        let (runtime, world, bridge) = setup_with(nsh, cx);
        bridge.runs_native_pages_with(Arc::new(PageProgram::given(std::env::temp_dir().join("no-such-page-program")).into()));
        let request = OpenInstance { window: "board".into(), ..Default::default() };
        let host = cx.update(|cx| bridge.show_window(ID, request, true, cx)).unwrap();
        let at = At::new(ID, Point::Window, "board");
        assert_eq!(host.trouble.get(), Some(Trouble::Misfit(why)));
        assert!(!bridge.runs_page(&at) && bridge.popup(&at).is_some());
        cx.update(|cx| bridge.close_popup(ID, "board", cx));
        close(&runtime, &world.kernel);
    }
}

#[test]
fn the_first_look_has_what_the_page_program_reads() {
    let look = dress(&Theme::new(&Spec::default()));
    assert!(look["dark"].is_boolean() && look["seen"]["colors"]["accent"].is_string());
    assert_eq!(look["base"].as_array().unwrap().len(), 3);
    for shade in ["light", "dark"] {
        assert!(look["theme"]["cssVars"][shade]["primary"].as_str().unwrap().starts_with("rgb("));
    }
}

#[gpui::test]
fn closing_the_opening_cover_stops_the_page_instead_of_popping_it_back_up(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (runtime, world, bridge) = setup(cx);
    ensure_page_folder(&world, ID);
    let temp = tempfile::tempdir().unwrap();
    let fake = process::fake::FakeProgram::new(temp.path().join("fuyu-page"));
    let (program, download) = Controlled::new(fake.path(), runtime.handle());
    bridge.runs_native_pages_with(Arc::new(program.into()));

    let request = OpenInstance { window: "board".into(), ..Default::default() };
    let at = At::new(ID, Point::Window, "board");
    let host = cx.update(|cx| bridge.show_window(ID, request, true, cx)).unwrap();
    drive(&runtime, cx);
    let cover = bridge.popup(&at).unwrap();
    assert!(cx.update(|cx| cover.read(cx).is_open()) && host.info.borrow().visible);

    download.finish(Ok(()));
    drive(&runtime, cx);
    let page = bridge.page_at(&at).unwrap();
    assert!(page.has_cover() && !host.info.borrow().visible);
    let mut opening = fake.next();
    assert_eq!(opening.plugin, ID);
    assert!(opening.folder.ends_with("board"));
    assert!(opening.read_line().unwrap()["start"].is_object());

    cx.update(|cx| cover.update(cx, Popup::close));
    opening.say(&json!({ "hello": { "version": "0.1.0", "protocol": 1 } }));
    opening.say(&json!({ "ready": null }));
    wait_until(cx, || bridge.popups.borrow().is_empty());

    assert!(host.info.borrow().closed && !host.info.borrow().visible);
    let mut saw_quit = false;
    while let Some(told) = opening.read_line() {
        if told.get("quit").is_some() {
            saw_quit = true;
            break;
        }
    }
    assert!(saw_quit && !opening.was_killed());
    opening.exit();
    close(&runtime, &world.kernel);
}

#[gpui::test]
fn cancelling_one_waiting_window_keeps_the_other_downloading_until_the_last_closes(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (runtime, world, bridge) = setup(cx);
    runtime.block_on(async {
        world.install(OTHER, "views", &POINTS.replace("NSH", PAGE_NSH)).await;
        world.up(OTHER).await;
    });
    ensure_page_folder(&world, ID);
    ensure_page_folder(&world, OTHER);

    let temp = tempfile::tempdir().unwrap();
    let fake = process::fake::FakeProgram::new(temp.path().join("fuyu-page"));
    let (program, download) = Controlled::new(fake.path(), runtime.handle());
    bridge.runs_native_pages_with(Arc::new(program.into()));

    let request = OpenInstance { window: "board".into(), ..Default::default() };
    let first = cx.update(|cx| bridge.show_window(ID, request.clone(), true, cx)).unwrap();
    drive(&runtime, cx);
    download.progress(4 << 20, 10 << 20);
    drive(&runtime, cx);
    let second = cx.update(|cx| bridge.show_window(OTHER, request.clone(), true, cx)).unwrap();
    drive(&runtime, cx);
    assert_eq!(download.watchers(), 2);
    assert!(matches!(&*second.getting.borrow(), Some(Getting::Now { at: Some((have, _)), .. }) if *have == 4 << 20));

    cx.update(|cx| bridge.stops_getting(&first, cx));
    drive(&runtime, cx);
    assert_eq!(download.watchers(), 1);
    assert!(!download.is_cancelled());
    assert!(matches!(&*first.getting.borrow(), Some(Getting::Stopped)));

    download.finish(Ok(()));
    drive(&runtime, cx);
    assert!(!bridge.runs_page(&At::new(ID, Point::Window, "board")));
    assert!(bridge.runs_page(&At::new(OTHER, Point::Window, "board")));
    let second_page = fake.next();
    assert_eq!(second_page.plugin, OTHER);
    second_page.say(&json!({ "ready": null }));
    wait_until(cx, || second.info.borrow().visible);
    assert!(matches!(&*first.getting.borrow(), Some(Getting::Stopped)));
    second_page.exit();
    cx.update(|cx| {
        bridge.close_popup(ID, "board", cx);
        bridge.close_popup(OTHER, "board", cx);
    });
    drive(&runtime, cx);

    download.reset();
    let _w1 = cx.update(|cx| bridge.show_window(ID, request.clone(), true, cx)).unwrap();
    let _w2 = cx.update(|cx| bridge.show_window(OTHER, request, true, cx)).unwrap();
    drive(&runtime, cx);
    assert_eq!(download.watchers(), 2);

    let popup1 = bridge.popup(&At::new(ID, Point::Window, "board")).unwrap();
    cx.update(|cx| popup1.update(cx, Popup::close));
    drive(&runtime, cx);
    assert_eq!(download.watchers(), 1);
    assert!(!download.is_cancelled());

    let popup2 = bridge.popup(&At::new(OTHER, Point::Window, "board")).unwrap();
    cx.update(|cx| popup2.update(cx, Popup::close));
    drive(&runtime, cx);
    assert_eq!(download.watchers(), 0);
    assert!(download.is_cancelled());
    close(&runtime, &world.kernel);
}

#[gpui::test]
fn reinstalling_closes_a_fallback_notice_window_and_opens_the_new_package(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (runtime, world, bridge) = setup_with("0.1.0", cx);
    let temp = tempfile::tempdir().unwrap();
    let fake = process::fake::FakeProgram::new(temp.path().join("fuyu-page"));
    bridge.runs_native_pages_with(Arc::new(PageProgram::given(fake.path()).into()));

    let request = OpenInstance { window: "board".into(), ..Default::default() };
    let at = At::new(ID, Point::Window, "board");
    let old = cx.update(|cx| bridge.show_window(ID, request.clone(), true, cx)).unwrap();
    cx.run_until_parked();
    assert_eq!(old.trouble.get(), Some(Trouble::Misfit(PageMisfit::TooOld)));
    assert!(old.page.borrow().is_none());

    let upgraded = world.package(ID, "2.0.0", "views", &POINTS.replace("NSH", PAGE_NSH));
    std::fs::create_dir_all(upgraded.join("assets").join("board")).unwrap();
    std::fs::write(upgraded.join("assets").join("board").join("main.js"), "").unwrap();
    runtime.block_on(world.kernel.install(upgraded, false, Patience::User)).unwrap();

    let next = cx.update(|cx| bridge.show_window(ID, request, true, cx)).unwrap();
    assert!(!Rc::ptr_eq(&old, &next));
    assert!(old.info.borrow().closed && bridge.runs_page(&at));
    let spawned = fake.next();
    spawned.say(&json!({ "ready": null }));
    wait_until(cx, || next.info.borrow().visible);

    spawned.exit();
    wait_until(cx, || next.trouble.get().is_some());
    assert!(matches!(next.trouble.get(), Some(Trouble::Fell { .. })) && next.page.borrow().is_none());

    let third = world.package(ID, "3.0.0", "views", &POINTS.replace("NSH", PAGE_NSH));
    runtime.block_on(world.kernel.install(third, false, Patience::User)).unwrap();
    cx.update(|cx| bridge.sync_windows(cx));
    cx.run_until_parked();
    assert!(next.info.borrow().closed && bridge.popups.borrow().is_empty());
    close(&runtime, &world.kernel);
}

#[gpui::test]
fn reinstalling_while_a_page_is_starting_delivers_none_of_its_events_to_the_new_package(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (runtime, world, bridge) = setup(cx);
    ensure_page_folder(&world, ID);
    let temp = tempfile::tempdir().unwrap();
    let fake = process::fake::FakeProgram::new(temp.path().join("fuyu-page"));
    bridge.runs_native_pages_with(Arc::new(PageProgram::given(fake.path()).into()));

    let request = OpenInstance { window: "board".into(), ..Default::default() };
    let old_host = cx.update(|cx| bridge.show_window(ID, request.clone(), true, cx)).unwrap();
    let old_page = fake.next();

    let upgraded = world.package(ID, "2.0.0", "views", &POINTS.replace("NSH", PAGE_NSH));
    std::fs::create_dir_all(upgraded.join("assets").join("board")).unwrap();
    std::fs::write(upgraded.join("assets").join("board").join("main.js"), "").unwrap();
    runtime.block_on(world.kernel.install(upgraded, false, Patience::User)).unwrap();

    let said_heard = Heard::default();
    let mut said_flow = bridge.places.said.listen(ID, said_heard.out());
    assert!(begin(&mut said_flow).is_pending());
    let changes_heard = Heard::default();
    let mut changes_flow = bridge.places.changes.listen(ID, changes_heard.out());
    assert!(begin(&mut changes_flow).is_pending());

    old_page.say(&json!({ "send": { "from": "old" } }));
    old_page.say(&json!({ "ready": null }));
    wait_until(cx, || old_host.info.borrow().closed);
    cx.update(|cx| bridge.sync_windows(cx));
    cx.run_until_parked();

    assert!(said_heard.take().is_empty());
    assert!(changes_heard.take().is_empty());

    let new_host = cx.update(|cx| bridge.show_window(ID, request, true, cx)).unwrap();
    let new_page = fake.next();
    new_page.say(&json!({ "ready": null }));
    new_page.say(&json!({ "send": { "from": "new" } }));
    old_page.exit();
    let mut delivered = Vec::new();
    wait_until(cx, || {
        delivered.extend(said_heard.take());
        !delivered.is_empty()
    });
    assert_eq!(delivered.len(), 1);
    assert_eq!(delivered[0]["data"], json!({ "from": "new" }));
    assert!(new_host.info.borrow().visible && !new_host.info.borrow().closed);
    let changes: Vec<WindowInfo> = changes_heard.take().into_iter().map(|v| serde_json::from_value(v).unwrap()).collect();
    assert_eq!(changes.len(), 1);
    assert!(changes[0].visible && !changes[0].closed);

    new_page.exit();
    cx.update(|cx| bridge.close_popup(ID, "board", cx));
    cx.run_until_parked();
    close(&runtime, &world.kernel);
}

#[gpui::test]
fn switching_or_closing_right_after_an_edit_still_delivers_the_last_message(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (runtime, world, bridge) = setup(cx);
    let optional = world.package(ID, "2.0.0", "views", &OPTIONAL_POINTS.replace("NSH", PAGE_NSH));
    std::fs::create_dir_all(optional.join("assets").join("board")).unwrap();
    std::fs::write(optional.join("assets").join("board").join("main.js"), "").unwrap();
    runtime.block_on(world.kernel.install(optional, false, Patience::User)).unwrap();

    let temp = tempfile::tempdir().unwrap();
    let fake = process::fake::FakeProgram::new(temp.path().join("fuyu-page"));
    bridge.runs_native_pages_with(Arc::new(PageProgram::given(fake.path()).into()));
    cx.update(|cx| bridge.set_paged(BTreeSet::from([ID.to_owned()]), cx));

    let said_heard = Heard::default();
    let mut said_flow = bridge.places.said.listen(ID, said_heard.out());
    assert!(begin(&mut said_flow).is_pending());

    let request = OpenInstance { window: "board".into(), ..Default::default() };
    let host = cx.update(|cx| bridge.show_window(ID, request, true, cx)).unwrap();
    let page1 = fake.next();
    page1.say(&json!({ "ready": null }));
    wait_until(cx, || host.info.borrow().visible);

    page1.say(&json!({ "send": { "edit": 1 } }));
    page1.say(&json!({ "send": { "edit": 2 } }));
    cx.update(|cx| bridge.set_paged(BTreeSet::new(), cx));
    page1.exit();

    let mut received = Vec::new();
    wait_until(cx, || {
        received.extend(said_heard.take());
        received.len() >= 2
    });
    assert_eq!(received[0]["data"], json!({ "edit": 1 }));
    assert_eq!(received[1]["data"], json!({ "edit": 2 }));

    cx.update(|cx| bridge.set_paged(BTreeSet::from([ID.to_owned()]), cx));
    let page2 = fake.next();
    page2.say(&json!({ "ready": null }));
    wait_until(cx, || host.info.borrow().visible);

    page2.say(&json!({ "send": { "edit": 3 } }));
    cx.update(|cx| bridge.close_popup(ID, "board", cx));
    page2.exit();

    let mut tail = Vec::new();
    wait_until(cx, || {
        tail.extend(said_heard.take());
        !tail.is_empty()
    });
    assert_eq!(tail[0]["data"], json!({ "edit": 3 }));
    close(&runtime, &world.kernel);
}

#[gpui::test]
fn quitting_with_an_open_page_stops_a_stalled_process_and_saves_where_it_was_moved(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (runtime, world, bridge) = setup(cx);
    ensure_page_folder(&world, ID);

    let home = tempfile::tempdir().unwrap();
    let noted: Arc<Mutex<Put>> = Arc::default();
    let flushed: Arc<Mutex<Option<Put>>> = Arc::default();
    let notes = Arc::clone(&noted);
    bridge.keeps_windows(Put::default(), move |put, _| *notes.lock().unwrap() = put);
    let (reads, writes) = (Arc::clone(&noted), Arc::clone(&flushed));
    bridge.flushes_windows(move || *writes.lock().unwrap() = Some(reads.lock().unwrap().clone()));
    let fake = process::fake::FakeProgram::new(home.path().join("fuyu-page"));
    bridge.runs_native_pages_with(Arc::new(PageProgram::given(fake.path()).into()));

    let said_heard = Heard::default();
    let mut said_flow = bridge.places.said.listen(ID, said_heard.out());
    assert!(begin(&mut said_flow).is_pending());

    let request = OpenInstance { window: "board".into(), ..Default::default() };
    let host = cx.update(|cx| bridge.show_window(ID, request, true, cx)).unwrap();
    let page = fake.next();
    page.say(&json!({ "ready": null }));
    page.say(&json!({ "frame": [210, 340, 760, 540] }));
    let start = Instant::now();
    while host.info.borrow().bounds.x != 210 {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(5));
        cx.run_until_parked();
    }

    page.say(&json!({ "send": { "final": true } }));
    let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let finished = Arc::clone(&done);
    cx.update(|cx| {
        let flush = bridge.flush_for_quit(cx).expect("flush work for open native page");
        cx.spawn(async move |_| {
            flush.await;
            finished.store(true, std::sync::atomic::Ordering::Release);
        }).detach();
    });

    let start = Instant::now();
    while !done.load(std::sync::atomic::Ordering::Acquire) {
        assert!(start.elapsed() < Duration::from_secs(5), "quit flush timed out");
        std::thread::sleep(Duration::from_millis(10));
        cx.run_until_parked();
    }

    assert!(page.was_killed());
    let events = said_heard.take();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["data"], json!({ "final": true }));
    let saved = flushed.lock().unwrap().clone().unwrap();
    assert_eq!(saved.get("@a/board#board"), Some(&(210, 340)));
    close(&runtime, &world.kernel);
}

#[gpui::test]
fn hiding_a_waiting_window_during_download_still_lets_it_open_later(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (runtime, world, bridge) = setup(cx);
    ensure_page_folder(&world, ID);
    let temp = tempfile::tempdir().unwrap();
    let fake = process::fake::FakeProgram::new(temp.path().join("fuyu-page"));
    let (program, download) = Controlled::new(fake.path(), runtime.handle());
    bridge.runs_native_pages_with(Arc::new(program.into()));

    let request = OpenInstance { window: "board".into(), ..Default::default() };
    let host = cx.update(|cx| bridge.show_window(ID, request.clone(), true, cx)).unwrap();
    drive(&runtime, cx);
    assert!(host.info.borrow().visible);

    let hide = UpdateWindow { id: "board".into(), visible: Some(false), ..Default::default() };
    cx.update(|cx| bridge.change_window(ID, hide, true, cx)).unwrap();
    drive(&runtime, cx);
    assert!(host.hidden.get() && !host.info.borrow().visible);

    download.finish(Ok(()));
    drive(&runtime, cx);
    let page = bridge.page_at(&At::new(ID, Point::Window, "board")).unwrap();
    assert!(!page.has_cover());

    cx.update(|cx| bridge.show_window(ID, request, true, cx)).unwrap();
    let spawned = fake.next();
    spawned.say(&json!({ "ready": null }));
    wait_until(cx, || host.info.borrow().visible);
    assert!(!host.info.borrow().closed);

    spawned.exit();
    cx.update(|cx| bridge.close_popup(ID, "board", cx));
    cx.run_until_parked();
    close(&runtime, &world.kernel);
}

#[gpui::test]
fn send_to_page_before_sync_does_not_reach_an_obsolete_package_page(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (runtime, world, bridge) = setup(cx);
    ensure_page_folder(&world, ID);
    let temp = tempfile::tempdir().unwrap();
    let fake = process::fake::FakeProgram::new(temp.path().join("fuyu-page"));
    bridge.runs_native_pages_with(Arc::new(PageProgram::given(fake.path()).into()));

    let request = OpenInstance { window: "board".into(), ..Default::default() };
    let old_host = cx.update(|cx| bridge.show_window(ID, request, true, cx)).unwrap();
    let mut old_page = fake.next();
    assert!(old_page.read_line().unwrap()["start"].is_object());
    old_page.say(&json!({ "ready": null }));
    wait_until(cx, || old_host.info.borrow().visible);

    let upgraded = world.package(ID, "2.0.0", "views", &POINTS.replace("NSH", PAGE_NSH));
    std::fs::create_dir_all(upgraded.join("assets").join("board")).unwrap();
    std::fs::write(upgraded.join("assets").join("board").join("main.js"), "").unwrap();
    runtime.block_on(world.kernel.install(upgraded, false, Patience::User)).unwrap();

    let message = PageMessage::new("board".into(), json!({ "secret": "new" }));
    let result = cx.update(|cx| bridge.tell_page(ID, &message, cx));
    assert!(result.err().unwrap().is(Failure::NOT_FOUND));
    assert!(old_host.info.borrow().closed && bridge.popups.borrow().is_empty());
    let mut saw_data = false;
    while let Some(line) = old_page.read_line() {
        if line.get("data").is_some() {
            saw_data = true;
        }
        if line.get("quit").is_some() {
            break;
        }
    }
    assert!(!saw_data);
    old_page.exit();
    close(&runtime, &world.kernel);
}

#[gpui::test]
fn open_window_answers_once_the_download_shows_and_messages_wait_for_the_page(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (runtime, world, bridge) = setup(cx);
    ensure_page_folder(&world, ID);
    let temp = tempfile::tempdir().unwrap();
    let fake = process::fake::FakeProgram::new(temp.path().join("fuyu-page"));
    let (program, download) = Controlled::new(fake.path(), runtime.handle());
    bridge.runs_native_pages_with(Arc::new(program.into()));

    let request = OpenInstance { window: "board".into(), ..Default::default() };
    let (send, mut first) = oneshot::channel();
    let host = cx.update(|cx| {
        let host = bridge.show_window(ID, request.clone(), true, cx).unwrap();
        host.answer_when_shown(send);
        host
    });
    drive(&runtime, cx);
    assert!(host.info.borrow().visible);
    assert!(first.try_recv().unwrap().unwrap().is_ok());
    let msg = PageMessage::new("board".into(), json!({ "a": 1 }));
    assert!(cx.update(|cx| bridge.tell_page(ID, &msg, cx)).unwrap_err().is(Failure::NOT_READY));

    cx.update(|cx| bridge.stops_getting(&host, cx));
    drive(&runtime, cx);
    assert!(cx.update(|cx| bridge.tell_page(ID, &msg, cx)).unwrap_err().is(Failure::NOT_READY));

    let (send, mut second) = oneshot::channel();
    cx.update(|cx| {
        let host = bridge.show_window(ID, request.clone(), true, cx).unwrap();
        host.answer_when_shown(send);
    });
    drive(&runtime, cx);
    assert!(second.try_recv().unwrap().unwrap().is_ok());
    download.finish(Err(NodeFailure::Network));
    drive(&runtime, cx);
    assert!(cx.update(|cx| bridge.tell_page(ID, &msg, cx)).unwrap_err().is(Failure::NOT_READY));

    download.reset();
    let (send, mut crash_first) = oneshot::channel();
    cx.update(|cx| {
        let host = bridge.show_window(ID, request.clone(), true, cx).unwrap();
        host.answer_when_shown(send);
    });
    drive(&runtime, cx);
    assert!(crash_first.try_recv().unwrap().unwrap().is_ok());
    download.finish(Ok(()));
    drive(&runtime, cx);
    let crashed = fake.next();
    crashed.exit();
    wait_until(cx, || matches!(host.trouble.get(), Some(Trouble::Fell { can_retry: true, .. })));
    assert!(cx.update(|cx| bridge.tell_page(ID, &msg, cx)).unwrap_err().is("failed"));

    let (send, mut third) = oneshot::channel();
    cx.update(|cx| {
        let host = bridge.show_window(ID, request, true, cx).unwrap();
        host.answer_when_shown(send);
    });
    drive(&runtime, cx);
    assert!(third.try_recv().unwrap().is_none());
    let spawned = fake.next();
    spawned.say(&json!({ "ready": null }));
    wait_until(cx, || host.info.borrow().visible && host.trouble.get().is_none());
    assert!(third.try_recv().unwrap().unwrap().is_ok());

    spawned.exit();
    cx.update(|cx| bridge.close_popup(ID, "board", cx));
    cx.run_until_parked();
    close(&runtime, &world.kernel);
}

#[gpui::test]
fn open_window_and_send_to_page_report_start_failure_and_version_misfit(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (runtime, world, bridge) = setup(cx);
    let program = PageProgram::given(std::env::temp_dir().join("no-such-page-program"));
    bridge.runs_native_pages_with(Arc::new(program.into()));
    let request = OpenInstance { window: "board".into(), ..Default::default() };
    let (send, mut failed) = oneshot::channel();
    let host = cx.update(|cx| {
        let host = bridge.show_window(ID, request.clone(), true, cx).unwrap();
        host.answer_when_shown(send);
        host
    });
    wait_until(cx, || host.trouble.get().is_some());
    let mut start_result = None;
    wait_until(cx, || {
        if let Ok(Some(result)) = failed.try_recv() {
            start_result = Some(result);
        }
        start_result.is_some()
    });
    assert!(start_result.unwrap().unwrap_err().is("failed"));
    let msg = PageMessage::new("board".into(), json!({ "a": 1 }));
    assert!(cx.update(|cx| bridge.tell_page(ID, &msg, cx)).unwrap_err().is("failed"));
    cx.update(|cx| bridge.close_popup(ID, "board", cx));
    close(&runtime, &world.kernel);

    let (runtime, world, bridge) = setup_with("99.0.0", cx);
    bridge.runs_native_pages_with(Arc::new(PageProgram::given(std::env::temp_dir().join("no-such-page-program")).into()));
    let (send, mut misfit) = oneshot::channel();
    cx.update(|cx| {
        let host = bridge.show_window(ID, request, true, cx).unwrap();
        host.answer_when_shown(send);
    });
    assert!(misfit.try_recv().unwrap().unwrap().unwrap_err().is(Failure::UNSUPPORTED));
    assert!(cx.update(|cx| bridge.tell_page(ID, &msg, cx)).unwrap_err().is(Failure::UNSUPPORTED));
    cx.update(|cx| bridge.close_popup(ID, "board", cx));
    close(&runtime, &world.kernel);
}

#[gpui::test]
fn dual_view_native_page_can_fall_back_to_regular_view_when_download_fails(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (runtime, world, bridge) = setup(cx);
    let optional = world.package(ID, "2.0.0", "views", &OPTIONAL_POINTS.replace("NSH", PAGE_NSH));
    std::fs::create_dir_all(optional.join("assets").join("board")).unwrap();
    std::fs::write(optional.join("assets").join("board").join("main.js"), "").unwrap();
    runtime.block_on(world.kernel.install(optional, false, Patience::User)).unwrap();
    runtime.block_on(async {
        world.install(OTHER, "views", &POINTS.replace("NSH", PAGE_NSH)).await;
        world.up(OTHER).await;
    });
    ensure_page_folder(&world, OTHER);

    let temp = tempfile::tempdir().unwrap();
    let fake = process::fake::FakeProgram::new(temp.path().join("fuyu-page"));
    let (program, download) = Controlled::new(fake.path(), runtime.handle());
    bridge.runs_native_pages_with(Arc::new(program.into()));
    cx.update(|cx| bridge.set_paged(BTreeSet::from([ID.to_owned()]), cx));

    let request = OpenInstance { window: "board".into(), ..Default::default() };
    let dual = cx.update(|cx| bridge.show_window(ID, request.clone(), true, cx)).unwrap();
    let native_only = cx.update(|cx| bridge.show_window(OTHER, request, true, cx)).unwrap();
    drive(&runtime, cx);
    download.finish(Err(NodeFailure::Network));
    drive(&runtime, cx);

    let dual_at = At::new(ID, Point::Window, "board");
    let only_at = At::new(OTHER, Point::Window, "board");
    assert!(bridge.has_regular_view(&dual_at));
    assert!(!bridge.has_regular_view(&only_at));
    for forbidden in [
        UpdateWindow { id: "board".into(), click_through: Some(true), ..Default::default() },
        UpdateWindow { id: "board".into(), hide_from_capture: Some(true), ..Default::default() },
        UpdateWindow { id: "board".into(), topmost: Some(true), ..Default::default() },
    ] {
        assert!(cx.update(|cx| bridge.change_window(ID, forbidden, true, cx)).err().unwrap().is(Failure::UNSUPPORTED));
    }

    cx.update(|cx| {
        bridge.use_regular_view(&dual, cx);
        bridge.use_regular_view(&native_only, cx);
    });
    drive(&runtime, cx);

    assert!(dual.trouble.get().is_none() && dual.getting.borrow().is_none() && dual.page.borrow().is_none());
    assert!(bridge.popup(&dual_at).is_some());
    let msg = PageMessage::new("board".into(), json!({ "a": 1 }));
    assert!(cx.update(|cx| bridge.tell_page(ID, &msg, cx)).unwrap_err().is(Failure::UNSUPPORTED));

    cx.update(|cx| bridge.set_paged(BTreeSet::from([ID.to_owned(), "@c/unrelated".to_owned()]), cx));
    drive(&runtime, cx);
    assert!(dual.trouble.get().is_none() && dual.page.borrow().is_none());

    let pin_top = UpdateWindow { id: "board".into(), topmost: Some(true), ..Default::default() };
    cx.update(|cx| bridge.change_window(ID, pin_top, true, cx)).unwrap();
    dual.info.borrow_mut().click_through = true;
    dual.info.borrow_mut().hide_from_capture = true;
    assert!(dual.info.borrow().topmost);

    cx.update(|cx| bridge.set_paged(BTreeSet::new(), cx));
    cx.update(|cx| bridge.set_paged(BTreeSet::from([ID.to_owned()]), cx));
    drive(&runtime, cx);
    assert_eq!(dual.trouble.get(), Some(Trouble::NoProgram));
    assert!(!dual.info.borrow().topmost && !dual.info.borrow().click_through && !dual.info.borrow().hide_from_capture);

    assert_eq!(native_only.trouble.get(), Some(Trouble::NoProgram));
    assert!(cx.update(|cx| bridge.tell_page(OTHER, &msg, cx)).unwrap_err().is(Failure::NOT_READY));

    cx.update(|cx| {
        bridge.close_popup(ID, "board", cx);
        bridge.close_popup(OTHER, "board", cx);
    });
    close(&runtime, &world.kernel);
}

#[gpui::test]
fn reshowing_via_update_window_resumes_troubled_pages_and_guards_hidden_replacements(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (runtime, world, bridge) = setup(cx);
    ensure_page_folder(&world, ID);
    let temp = tempfile::tempdir().unwrap();
    let fake = process::fake::FakeProgram::new(temp.path().join("fuyu-page"));
    let (program, download) = Controlled::new(fake.path(), runtime.handle());
    bridge.runs_native_pages_with(Arc::new(program.into()));

    let request = OpenInstance { window: "board".into(), ..Default::default() };
    let host = cx.update(|cx| bridge.show_window(ID, request.clone(), true, cx)).unwrap();
    drive(&runtime, cx);
    cx.update(|cx| bridge.stops_getting(&host, cx));
    drive(&runtime, cx);
    assert_eq!(download.watchers(), 0);

    let hide = UpdateWindow { id: "board".into(), visible: Some(false), ..Default::default() };
    cx.update(|cx| bridge.change_window(ID, hide.clone(), true, cx)).unwrap();
    drive(&runtime, cx);
    assert!(host.hidden.get() && !host.info.borrow().visible);

    let show = UpdateWindow { id: "board".into(), visible: Some(true), ..Default::default() };
    let (send, mut shown_getting) = oneshot::channel();
    cx.update(|cx| bridge.update_order(ID, show.clone(), true, send, cx));
    drive(&runtime, cx);
    assert_eq!(download.watchers(), 1);
    assert!(shown_getting.try_recv().unwrap().unwrap().is_ok());

    download.finish(Ok(()));
    drive(&runtime, cx);
    let crashed = fake.next();
    crashed.exit();
    wait_until(cx, || matches!(host.trouble.get(), Some(Trouble::Fell { can_retry: true, .. })));

    cx.update(|cx| bridge.change_window(ID, hide.clone(), true, cx)).unwrap();
    drive(&runtime, cx);
    let (send, mut shown_restarted) = oneshot::channel();
    cx.update(|cx| bridge.update_order(ID, show, true, send, cx));
    drive(&runtime, cx);
    assert!(shown_restarted.try_recv().unwrap().is_none());
    let restarted = fake.next();
    restarted.say(&json!({ "ready": null }));
    wait_until(cx, || host.info.borrow().visible && host.trouble.get().is_none());
    assert!(shown_restarted.try_recv().unwrap().unwrap().is_ok());
    restarted.exit();
    wait_until(cx, || matches!(host.trouble.get(), Some(Trouble::Fell { .. })));

    for (version, forbidden) in [
        ("2.0.0", UpdateWindow { id: "board".into(), visible: Some(true), topmost: Some(true), ..Default::default() }),
        ("3.0.0", UpdateWindow { id: "board".into(), visible: Some(true), click_through: Some(true), ..Default::default() }),
        ("4.0.0", UpdateWindow { id: "board".into(), visible: Some(true), hide_from_capture: Some(true), ..Default::default() }),
    ] {
        let current = cx.update(|cx| bridge.show_window(ID, request.clone(), true, cx)).unwrap();
        drive(&runtime, cx);
        let page = bridge.runs_page(&At::new(ID, Point::Window, "board")).then(|| {
            let page = fake.next();
            page.say(&json!({ "ready": null }));
            wait_until(cx, || current.info.borrow().visible);
            page
        });
        cx.update(|cx| bridge.change_window(ID, hide.clone(), true, cx)).unwrap();
        if let Some(page) = page {
            page.exit();
        }
        drive(&runtime, cx);
        let upgraded = world.package(ID, version, "views", &POINTS.replace("NSH", PAGE_NSH));
        std::fs::create_dir_all(upgraded.join("assets").join("board")).unwrap();
        std::fs::write(upgraded.join("assets").join("board").join("main.js"), "").unwrap();
        runtime.block_on(world.kernel.install(upgraded, false, Patience::User)).unwrap();
        let err = cx.update(|cx| bridge.change_window(ID, forbidden, true, cx)).err().unwrap();
        assert!(err.is(Failure::UNSUPPORTED));
    }
    close(&runtime, &world.kernel);
}
