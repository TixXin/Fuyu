use futures::{FutureExt, channel::mpsc::{UnboundedReceiver, unbounded}};
use gpui::TestAppContext;

use super::*;

fn service() -> (Files, UnboundedReceiver<Event>) {
    let (events, inbox) = unbounded();
    (Files::new(events), inbox)
}

fn user(id: &str) -> Caller {
    Caller::of(&Arc::from(id)).with_by_user(true)
}

fn window(cx: &mut TestAppContext) -> gpui::AnyWindowHandle {
    cx.add_empty_window().update(|window, _| window.window_handle())
}

fn with_window(cx: &mut TestAppContext) -> WindowId {
    let relay = window(cx).window_id();
    let _ = window(cx);
    relay
}

fn request(inbox: &mut UnboundedReceiver<Event>) -> Request {
    let Event::FileDialog(request) = inbox.try_recv().unwrap() else { panic!("expected a file dialog") };
    request
}

fn path(name: &str) -> PathBuf {
    PathBuf::from(if cfg!(windows) { "C:/报告" } else { "/报告" }).join(name)
}

fn expected(name: &str) -> String {
    let root = if cfg!(windows) { "C:/" } else { "/" };
    format!("{root}报告/{name}")
}

#[tokio::test]
async fn a_real_kernel_routes_clicks_and_discards_the_previous_runs_result() {
    use std::time::Duration;

    use app_kernel::Why;
    use futures::StreamExt;
    use fuyu_api::{Inbound, Surface, UserAct};
    use serde_json::Value;
    use tokio::time::timeout;

    use crate::offer::fake::{World, plain};

    const ID: &str = "@a/dialog";
    let world = World::new();
    let (events, mut inbox) = unbounded();
    register(&world.kernel, events).unwrap();
    let background = world.call("dialog/v1", "open_folder", Value::Null).await;
    assert!(background.unwrap_err().is("unsupported"));
    let (tell, mut replies) = unbounded();
    world.fakes.script("picker", move || {
        let tell = tell.clone();
        plain(&[], move |message, out| {
            match message {
                Inbound::Act { seq, .. } => {
                    out.call("dialog/v1", "open_folder", Value::Null, Some(*seq));
                }
                Inbound::Failed { failure, .. } => tell.unbounded_send(Err(failure.code.clone())).unwrap(),
                Inbound::Done { body, .. } => tell.unbounded_send(Ok(body.get().to_owned())).unwrap(),
                _ => {}
            }
            Ok(())
        })
    });
    world.install(ID, "picker", r#"uses = ["dialog/v1"]"#).await;
    world.up(ID).await;
    let click = || world.kernel.act(ID, Surface::page("main"), UserAct::default());
    let limit = Duration::from_secs(5);
    click();
    let Some(Event::FileDialog(old)) = timeout(limit, inbox.next()).await.unwrap() else { panic!() };
    assert!(old.pending.begin());
    world.kernel.turn_off(ID, Why::User).await.unwrap();
    world.kernel.turn_on(ID).await.unwrap();
    world.up(ID).await;
    click();
    assert_eq!(timeout(limit, replies.next()).await.unwrap(), Some(Err("busy".into())));
    old.pending.finish(Ok(Some(vec![path("旧")])));
    click();
    let Some(Event::FileDialog(new)) = timeout(limit, inbox.next()).await.unwrap() else { panic!() };
    assert!(new.pending.begin());
    new.pending.finish(Ok(Some(vec![path("新")])));
    let received = timeout(limit, replies.next()).await.unwrap().unwrap().unwrap();
    assert_eq!(serde_json::from_str::<String>(&received).unwrap(), expected("新"));
    world.kernel.close().await;
}

#[test]
fn the_host_checks_the_cause_and_save_name_before_sending_any_event() {
    let (files, mut inbox) = service();
    let background = Caller::of(&Arc::from("a"));
    let result = files.open_files(background, OpenFiles::new()).now_or_never().unwrap();
    assert!(result.unwrap_err().is("unsupported"));
    let result = files.open_folder(Caller::new().with_by_user(true), ()).now_or_never().unwrap();
    assert!(result.unwrap_err().is("unsupported"));
    for name in ["", "..", "x/y", r"..\x", r"C:\file.txt", "C:foo", "a\0b"] {
        let result = files.save_file(user("a"), SaveFile::new(name)).now_or_never().unwrap();
        assert!(result.unwrap_err().is("bad-params"));
    }
    assert!(inbox.try_recv().is_err());
}

#[gpui::test]
fn another_click_cannot_replace_or_queue_behind_a_file_selection(cx: &mut TestAppContext) {
    let (files, mut inbox) = service();
    let dialogs = Dialogs::default();
    let relay = with_window(cx);
    let mut first = files.open_files(user("a"), OpenFiles::new().with_multiple(true));
    assert!(first.as_mut().now_or_never().is_none());
    assert!(files.open_folder(user("b"), ()).now_or_never().unwrap().unwrap_err().is("busy"));
    dialogs.show(request(&mut inbox), relay, &mut cx.to_async());
    files.stop("b");
    assert!(files.open_folder(user("a"), ()).now_or_never().unwrap().unwrap_err().is("busy"));
    assert!(inbox.try_recv().is_err());
    cx.simulate_path_prompt_response(|options| {
        assert!(options.files && !options.directories && options.multiple && options.prompt.is_none());
        Some(vec![path("乙 图片.png"), path("甲 图片.png")])
    });
    cx.run_until_parked();
    assert_eq!(first.now_or_never().unwrap(), Ok(Some(vec![expected("乙 图片.png"), expected("甲 图片.png")])));
    assert!(!cx.did_prompt_for_paths());
}

#[gpui::test]
fn folder_save_and_user_cancel_remain_distinct(cx: &mut TestAppContext) {
    let (files, mut inbox) = service();
    let dialogs = Dialogs::default();
    let relay = with_window(cx);
    let mut folder = files.open_folder(user("a"), ());
    assert!(folder.as_mut().now_or_never().is_none());
    dialogs.show(request(&mut inbox), relay, &mut cx.to_async());
    cx.simulate_path_prompt_response(|options| {
        assert!(!options.files && options.directories && !options.multiple && options.prompt.is_none());
        Some(vec![path("归档 目录")])
    });
    cx.run_until_parked();
    assert_eq!(folder.now_or_never().unwrap(), Ok(Some(expected("归档 目录"))));

    let mut save = files.save_file(user("a"), SaveFile::new("原 名.tar.gz"));
    assert!(save.as_mut().now_or_never().is_none());
    let save_request = request(&mut inbox);
    assert_eq!(save_request.picker, FilePicker::Save { name: "原 名.tar.gz".into() });
    dialogs.show(save_request, relay, &mut cx.to_async());
    cx.simulate_new_path_selection(|dir| {
        assert!(dir.as_os_str().is_empty());
        Some(path("新 名.tar.gz"))
    });
    cx.run_until_parked();
    assert_eq!(save.now_or_never().unwrap(), Ok(Some(expected("新 名.tar.gz"))));

    let mut single = files.open_files(user("a"), OpenFiles::new());
    assert!(single.as_mut().now_or_never().is_none());
    dialogs.show(request(&mut inbox), relay, &mut cx.to_async());
    cx.simulate_path_prompt_response(|options| {
        assert!(options.files && !options.directories && !options.multiple);
        None
    });
    cx.run_until_parked();
    assert_eq!(single.now_or_never().unwrap(), Ok(None));
}

#[gpui::test]
fn a_stopped_or_cancelled_call_never_delivers_to_the_next_instance(cx: &mut TestAppContext) {
    let (files, mut inbox) = service();
    let dialogs = Dialogs::default();
    let relay = with_window(cx);
    for stopped in [true, false] {
        let mut old = files.open_folder(user("a"), ());
        assert!(old.as_mut().now_or_never().is_none());
        dialogs.show(request(&mut inbox), relay, &mut cx.to_async());
        if stopped {
            files.stop("a");
            assert!(old.now_or_never().unwrap().unwrap_err().is("cancelled"));
        } else {
            drop(old);
        }
        assert!(files.open_folder(user("a"), ()).now_or_never().unwrap().unwrap_err().is("busy"));
        cx.simulate_path_prompt_response(|_| Some(vec![path("旧")]));
        cx.run_until_parked();
        let mut new = files.open_folder(user("a"), ());
        assert!(new.as_mut().now_or_never().is_none());
        dialogs.show(request(&mut inbox), relay, &mut cx.to_async());
        cx.simulate_path_prompt_response(|_| Some(vec![path("新")]));
        cx.run_until_parked();
        assert_eq!(new.now_or_never().unwrap(), Ok(Some(expected("新"))));
    }
}

#[gpui::test]
fn abandoned_events_cannot_open_a_picker(cx: &mut TestAppContext) {
    let (files, mut inbox) = service();
    let dialogs = Dialogs::default();
    let relay = with_window(cx);
    let mut abandoned = files.open_folder(user("a"), ());
    assert!(abandoned.as_mut().now_or_never().is_none());
    drop(abandoned);
    let mut next = files.open_folder(user("b"), ());
    assert!(next.as_mut().now_or_never().is_none());
    dialogs.show(request(&mut inbox), relay, &mut cx.to_async());
    assert!(!cx.did_prompt_for_paths());
    files.stop("b");
    dialogs.show(request(&mut inbox), relay, &mut cx.to_async());
    assert!(!cx.did_prompt_for_paths());
    assert!(next.now_or_never().unwrap().unwrap_err().is("cancelled"));
}

#[gpui::test]
fn losing_the_window_fails_the_call_even_before_the_panel_returns(cx: &mut TestAppContext) {
    let (files, mut inbox) = service();
    let dialogs = Dialogs::default();
    let relay_window = window(cx);
    let relay = relay_window.window_id();
    let mut first = files.open_folder(user("a"), ());
    assert!(first.as_mut().now_or_never().is_none());
    dialogs.show(request(&mut inbox), relay, &mut cx.to_async());
    relay_window.update(cx, |_, window, _| window.remove_window()).unwrap();
    cx.run_until_parked();
    assert!(first.now_or_never().unwrap().unwrap_err().is("not-ready"));
    cx.simulate_path_prompt_response(|_| Some(vec![path("旧")]));
    cx.run_until_parked();
    let mut next = files.open_folder(user("b"), ());
    assert!(next.as_mut().now_or_never().is_none());
    dialogs.show(request(&mut inbox), relay, &mut cx.to_async());
    assert!(next.now_or_never().unwrap().unwrap_err().is("not-ready"));
    assert!(!cx.did_prompt_for_paths());
}

#[gpui::test]
fn relay_alone_can_prompt_and_closing_an_auto_hide_popup_keeps_the_selection(cx: &mut TestAppContext) {
    let (files, mut inbox) = service();
    let dialogs = Dialogs::default();
    let relay = window(cx).window_id();
    assert_eq!(cx.windows().len(), 1);
    let mut background = files.open_folder(user("a"), ());
    assert!(background.as_mut().now_or_never().is_none());
    dialogs.show(request(&mut inbox), relay, &mut cx.to_async());
    cx.simulate_path_prompt_response(|_| Some(vec![path("后台")]));
    cx.run_until_parked();
    assert_eq!(background.now_or_never().unwrap(), Ok(Some(expected("后台"))));

    let popup = window(cx);
    popup.update(cx, |_, window, _| window.activate_window()).unwrap();
    let mut from_popup = files.open_files(user("a"), OpenFiles::new());
    assert!(from_popup.as_mut().now_or_never().is_none());
    dialogs.show(request(&mut inbox), relay, &mut cx.to_async());
    popup.update(cx, |_, window, _| window.remove_window()).unwrap();
    cx.run_until_parked();
    assert!(from_popup.as_mut().now_or_never().is_none());
    cx.simulate_path_prompt_response(|_| Some(vec![path("弹窗文件.txt")]));
    cx.run_until_parked();
    assert_eq!(from_popup.now_or_never().unwrap(), Ok(Some(vec![expected("弹窗文件.txt")])));
}

#[test]
fn native_failure_dropped_event_and_closed_inbox_are_not_user_cancellation() {
    let (files, mut inbox) = service();
    let mut failed = files.open_folder(user("a"), ());
    assert!(failed.as_mut().now_or_never().is_none());
    request(&mut inbox).pending.finish(Err(PickError::Failed));
    assert!(failed.now_or_never().unwrap().unwrap_err().is("failed"));
    let mut ignored = files.open_folder(user("a"), ());
    assert!(ignored.as_mut().now_or_never().is_none());
    drop(inbox.try_recv().unwrap());
    assert!(ignored.now_or_never().unwrap().unwrap_err().is("not-ready"));
    drop(inbox);
    assert!(files.open_folder(user("b"), ()).now_or_never().unwrap().unwrap_err().is("not-ready"));
}

#[test]
fn a_bad_item_or_unexpected_count_rejects_the_whole_selection() {
    assert!(selected(vec![path("a"), "b".into()], true).unwrap_err().is("bad-result"));
    assert!(selected(vec![path("a"), path("b")], false).unwrap_err().is("bad-result"));
    assert!(selected(Vec::new(), true).unwrap_err().is("bad-result"));
    assert!(selected(vec![path("x"); MAX_FILES + 1], true).unwrap_err().is("too-large"));
}

#[cfg(windows)]
mod win;

#[cfg(target_os = "macos")]
mod mac;
