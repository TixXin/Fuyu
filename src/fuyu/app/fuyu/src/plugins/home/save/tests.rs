use std::{fs, path::Path, rc::Rc, sync::mpsc};

use app_kernel::{News, Status, Why};
use app_kit::{Spec, Theme};
use app_shell_core::{
    arbiter::{desk::Desk, lane::Lane},
    board::{grid::Grid, layout::Setting, size::WidgetSize, target::{Spot, lift}},
};
use app_shell_ui::{Host, Room, board::BoardDeed};
use futures::FutureExt;
use gpui::{AppContext, IntoElement, Render, TestAppContext, WindowHandle, px, size};
use serde_json::{Value, json};

use super::*;
use crate::plugins::{Teller, home::Kept};

fn host(cx: &mut TestAppContext) -> (Rc<Bridge>, Teller, WindowHandle<Island>) {
    cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
    let (bridge, teller) = Bridge::new(true);
    let host = bridge.clone();
    let island = cx.add_window(move |_, _| {
        Island::new(host, Default::default(), Desk::default(), Room { width: 1000.0, height: 700.0 })
    });
    island.update(cx, |island, window, cx| bridge.begin_home(|_| {}, island, window, cx)).unwrap();
    (bridge, teller, island)
}

fn start(cx: &mut TestAppContext, file: &Path) -> (Rc<Bridge>, Teller, WindowHandle<Island>) {
    let (bridge, teller, island) = host(cx);
    bridge.keeps_board(file.to_owned(), || None);
    cx.update(|cx| bridge.feed(island, cx));
    cx.run_until_parked();
    (bridge, teller, island)
}

fn pair() -> Layout {
    let mut layout = Layout::default();
    for _ in 0..2 {
        layout.add("weather", "city", WidgetSize::S).unwrap();
    }
    layout
}

fn saved(file: &Path) -> Layout {
    let data: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    serde_json::from_value(data["layout"].clone()).unwrap()
}

fn warning(island: WindowHandle<Island>, cx: &mut TestAppContext) -> Option<Banner> {
    island.update(cx, |island, _, _| island.desk().banners().banner(HOST, UNSAVED).cloned()).unwrap()
}

#[test]
fn the_home_warning_is_a_short_host_message_without_actions_or_an_approval() {
    for (chinese, words) in [(true, "尚未保存"), (false, "not saved")] {
        let message = notice(chinese, 123.0);
        let banner = message.banner;
        assert!(banner.title.contains(words));
        assert!(banner.is("fuyu", UNSAVED));
        assert_eq!(banner.cause, Cause::UserEvent { at: 123.0 });
        assert_eq!(banner.lane, Lane::Ongoing);
        assert!(!banner.stays() && !banner.is_request() && !banner.travels());
        assert!(banner.buttons.is_empty() && message.on.is_empty() && message.page.is_none());
        assert_eq!(banner.clone().cleaned(), banner);
    }
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Edit(u64),
    Saved(u64),
    Failed(u64),
    OtherBoard(u64),
}

#[gpui::test]
fn only_the_latest_attempt_of_this_board_can_settle_its_changes(cx: &mut TestAppContext) {
    use Step::{Edit, Failed, OtherBoard, Saved};

    let folder = tempfile::tempdir().unwrap();
    let (bridge, _, island) = host(cx);
    let store = Preferences::open(folder.path().join("board.json")).0;
    let kept = Kept { store, layout: None, old: None };
    island.update(cx, |island, window, cx| bridge.kept(kept, island, window, cx)).unwrap();
    let owner = bridge.board().unwrap().entity_id();
    let other = cx.new(|_| ());
    let steps = [
        (Edit(1), Some(1), false, false),
        (Edit(2), Some(2), false, false),
        (Saved(1), Some(2), false, false),
        (OtherBoard(2), Some(2), false, false),
        (Failed(2), Some(2), true, true),
        (Saved(1), Some(2), true, true),
        (Edit(3), Some(3), false, true),
        (Failed(2), Some(3), false, true),
        (Saved(3), None, false, false),
        (Failed(2), None, false, false),
        (Failed(3), None, false, false),
        (Edit(4), Some(4), false, false),
        (Failed(4), Some(4), true, true),
        (Saved(3), Some(4), true, true),
    ];
    for (step, pending, failed, warned) in steps {
        island.update(cx, |island, window, cx| {
            let (owner, serial, result) = match step {
                Edit(made) => {
                    bridge.board_told(BoardDeed::Changed(Layout { made, ..Layout::default() }), cx);
                    return;
                }
                Saved(serial) => (owner, serial, Ok(())),
                Failed(serial) => (owner, serial, Err(Failure::Write)),
                OtherBoard(serial) => (other.entity_id(), serial, Err(Failure::Write)),
            };
            let report = Report { ticket: Ticket { owner, serial }, result };
            bridge.take(Msg::HomeSaveResult(report), island, window, cx);
        }).unwrap();
        let latest = bridge.home.borrow().as_ref().unwrap().save.pending.as_ref().map(|layout| layout.made);
        assert_eq!(latest, pending, "{step:?}");
        assert_eq!(bridge.home_save_pending(), pending.is_some(), "{step:?}");
        assert_eq!(bridge.home_save_failed(), failed, "{step:?}");
        assert_eq!(warning(island, cx).is_some(), warned, "{step:?}");
    }
    cx.run_until_parked();
}

#[gpui::test]
fn edits_before_loading_and_undo_are_written_in_order_including_the_last_removal(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("board.json");
    let store = Preferences::open(file.clone()).0;
    let original = pair();
    store.set(PART, &original).unwrap();
    let (seen, writes) = mpsc::channel();
    let path = file.clone();
    store.on_change(move |part| {
        assert_eq!(part, PART);
        seen.send(saved(&path)).unwrap();
    });
    let (bridge, _, island) = host(cx);
    let board = bridge.board().unwrap();
    cx.update(|cx| {
        bridge.feed(island, cx);
        board.update(cx, |board, cx| {
            let id = board.add("clock", "time", Some(WidgetSize::S), cx).unwrap();
            board.resize(&id, WidgetSize::L, cx);
            board.undo(cx);
            board.remove(&id, cx);
        });
    });
    cx.run_until_parked();
    assert!(bridge.home_save_pending());
    assert!(writes.try_recv().is_err());
    let kept = Kept { store, layout: Some(original), old: None };
    island.update(cx, |island, window, cx| bridge.kept(kept, island, window, cx)).unwrap();
    cx.run_until_parked();
    let order: Vec<_> = writes.try_iter().map(|layout| {
        assert_eq!(layout.made, 1);
        layout.items.first().map(|item| item.size)
    }).collect();
    assert_eq!(order, [Some(WidgetSize::S), Some(WidgetSize::L), Some(WidgetSize::S), None]);
    let empty = Layout { items: Vec::new(), made: 1 };
    assert_eq!(saved(&file), empty);
    assert_eq!(cx.update(|cx| board.read(cx).layout().clone()), empty);
    assert!(!bridge.home_save_pending());
    let (again, _, second) = host(cx);
    again.keeps_board(file, || panic!("an explicitly empty board must not trigger migration"));
    cx.update(|cx| again.feed(second, cx));
    cx.run_until_parked();
    assert!(again.home.borrow().as_ref().unwrap().chosen);
    assert_eq!(cx.update(|cx| again.board().unwrap().read(cx).layout().clone()), empty);
}

fn city(instance: &str, expected_revision: u64, name: &str) -> News {
    News::WidgetUpdate {
        plugin: "weather".into(),
        instance: instance.to_owned(),
        expected_revision,
        patch: [("city".to_owned(), json!(name))].into(),
    }
}

#[gpui::test]
fn a_failed_instance_edit_stays_addressable_and_the_next_layout_saves_only_the_latest_values(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let parent = folder.path().join("data");
    let file = parent.join("board.json");
    let (bridge, teller, island) = start(cx, &file);
    let board = bridge.board().unwrap();
    cx.update(|cx| board.update(cx, |board, cx| board.set_layout(pair(), cx)));
    fs::write(&parent, b"blocked").unwrap();
    teller.news(city("2", 0, "Oslo"));
    cx.run_until_parked();
    assert!(bridge.home_save_pending() && bridge.home_save_failed());
    assert!(warning(island, cx).unwrap().title.contains("尚未保存"));
    assert!(!island.update(cx, |island, _, _| island.is_open()).unwrap());
    let (send, selections) = mpsc::channel();
    bridge.on_widget_settings(move |target| send.send(target).unwrap());
    cx.update(|cx| bridge.board_told(BoardDeed::Settings { id: "2".into() }, cx));
    let target = selections.try_recv().unwrap().unwrap();
    assert_eq!(target.identity.sdk_instance, "2");
    assert_eq!(target.revision, 1);
    assert_eq!(target.settings["city"], Setting::Text("Oslo".into()));
    island.update(cx, |island, window, cx| island.withdraw(HOST, UNSAVED, window, cx)).unwrap();
    teller.news(city("2", 0, "Stale"));
    teller.news(city("2", 1, "Tokyo"));
    teller.news(News::Status { plugin: "weather".into(), status: Status::Off { why: Some(Why::User) } });
    cx.run_until_parked();
    assert!(bridge.home_save_failed());
    assert!(warning(island, cx).is_none());
    assert!(!file.exists());
    fs::remove_file(&parent).unwrap();
    cx.update(|cx| {
        let grid = Grid { columns: 2, rows: 1, scale: 1.0 };
        let dragged = lift(board.read(cx).layout(), "1").unwrap().aim(Spot::Page(0), grid).settled();
        board.update(cx, |board, cx| board.set_layout(dragged.clone(), cx));
        bridge.board_told(BoardDeed::Changed(dragged), cx);
    });
    cx.run_until_parked();
    let mut expected = pair();
    expected.items[1].revision = 2;
    expected.items[1].settings.insert("city".into(), Setting::Text("Tokyo".into()));
    expected.items.swap(0, 1);
    assert_eq!(saved(&file), expected);
    assert_eq!(cx.update(|cx| board.read(cx).layout().clone()), expected);
    assert!(!bridge.home_save_pending() && !bridge.home_save_failed());
}

struct Picture(Rc<Bridge>);

impl Render for Picture {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.0.page_picture(&self.0.home_entry(), size(px(300.0), px(160.0)), window, cx)
    }
}

#[gpui::test]
fn a_hidden_failure_does_not_open_the_island_and_only_the_real_home_retries(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let parent = folder.path().join("data");
    let file = parent.join("board.json");
    let (bridge, teller, island) = start(cx, &file);
    let board = bridge.board().unwrap();
    island.update(cx, |island, window, cx| {
        board.update(cx, |board, cx| board.set_layout(pair(), cx));
        bridge.open_home(island, window, cx);
        island.show(false, window, cx);
    }).unwrap();
    cx.run_until_parked();
    fs::write(&parent, b"blocked").unwrap();
    teller.news(city("1", 0, "Rome"));
    cx.run_until_parked();
    assert!(island.update(cx, |island, _, _| island.is_hidden()).unwrap());
    assert!(warning(island, cx).is_none());
    assert!(bridge.home_save_failed());
    fs::remove_file(&parent).unwrap();
    let picture = bridge.clone();
    let preview = cx.add_window(move |_, _| Picture(picture));
    cx.run_until_parked();
    preview.update(cx, |_, window, _| window.refresh()).unwrap();
    cx.run_until_parked();
    assert!(bridge.faces.borrow().previews.contains(&preview.window_id()));
    assert!(!file.exists());
    assert!(bridge.home_save_pending() && bridge.home_save_failed());
    island.update(cx, |island, window, cx| {
        island.show(true, window, cx);
        bridge.open_home(island, window, cx);
    }).unwrap();
    cx.run_until_parked();
    let mut expected = pair();
    expected.items[0].revision = 1;
    expected.items[0].settings.insert("city".into(), Setting::Text("Rome".into()));
    assert_eq!(saved(&file), expected);
    assert!(!bridge.home_save_pending());
    assert!(warning(island, cx).is_none());
}

#[gpui::test]
fn a_closed_channel_reports_once_and_the_retry_withdraws_only_the_home_warning(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("board.json");
    let (bridge, _, island) = start(cx, &file);
    let board = bridge.board().unwrap();
    island.update(cx, |island, window, cx| {
        let banner = Banner {
            plugin: "other".into(),
            id: "request".into(),
            title: "允许吗？".into(),
            lane: Lane::NeedsYou,
            cause: Cause::NeedsAnswer,
            sealed: true,
            buttons: vec![app_shell_core::arbiter::banner::Button {
                action: "yes".into(), label: "允许".into(), ..Default::default()
            }],
            ..Banner::default()
        };
        let other = Notice { banner, ..Notice::default() };
        assert_eq!(island.notify_user(other, window, cx), Reply::Shown);
        bridge.home.borrow().as_ref().unwrap().save.send.close_channel();
        board.update(cx, |board, cx| {
            board.set_layout(pair(), cx);
            board.remove("1", cx);
        });
    }).unwrap();
    cx.run_until_parked();
    assert_eq!(bridge.home.borrow().as_ref().unwrap().save.failed, Some(Failure::Closed));
    assert!(warning(island, cx).is_some());
    assert!(!file.exists());
    let mut expected = pair();
    expected.remove("1").unwrap();
    assert_eq!(cx.update(|cx| board.read(cx).layout().clone()), expected);
    island.update(cx, |island, window, cx| {
        assert!(island.desk().banners().shown().unwrap().is("other", "request"));
        bridge.open_home(island, window, cx);
    }).unwrap();
    cx.run_until_parked();
    assert_eq!(saved(&file), expected);
    assert!(!bridge.home_save_pending() && !bridge.home_save_failed());
    assert!(warning(island, cx).is_none());
    island.update(cx, |island, _, _| {
        assert!(island.desk().banners().shown().unwrap().is("other", "request"));
    }).unwrap();
}

#[gpui::test]
fn shutdown_drains_accepted_edits_even_after_the_inbox_is_gone(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("board.json");
    let store = Preferences::open(file.clone()).0;
    let owner = cx.new(|_| ()).entity_id();
    let (inbox, messages) = unbounded();
    let mut state = State::new(owner);
    let latest = Layout { made: 2, ..Layout::default() };
    let drain = cx.update(|cx| {
        state.listen(store, &inbox, cx);
        state.change(pair(), &inbox, cx);
        state.change(latest.clone(), &inbox, cx);
        drop(messages);
        let drain = state.stop().unwrap();
        state.change(pair(), &inbox, cx);
        drain
    });
    cx.run_until_parked();
    assert_eq!(drain.now_or_never(), Some(()));
    assert_eq!(saved(&file), latest);
    assert!(!state.ready());
    assert!(!state.receive(Report { ticket: state.current, result: Ok(()) }));
}
