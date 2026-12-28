use std::{rc::Rc, sync::Arc, time::Duration};

use app_shell_core::{
    open::{apps::{AppAction, AppRule}, scenes::Front},
    settings::IslandSettings,
};
use app_shell_native::Toast;
use app_shell_ui::{
    Deed, Host, Island, PageEntry, PauseOutcome::{Saved, Unavailable, Unchanged, WriteFailed},
    PauseReceipt, PauseRequest, Room,
};
use futures::{FutureExt, channel::mpsc::unbounded};
use gpui::{AnyElement, App, Pixels, Size, TestAppContext, Window, WindowHandle};
use serde_json::json;

use super::Store;
use crate::{
    card_keys::CardKeys,
    ring::Desktop,
    toasts::{Cover, Post, Slips},
    words::Lang,
};

struct Legacy;

impl Host for Legacy {
    fn page(&self, _: &PageEntry, _: Size<Pixels>, _: &mut Window, _: &mut App) -> AnyElement {
        unreachable!()
    }

    fn banner(&self, _: &str, _: &str, _: &mut Window, _: &mut App) -> AnyElement {
        unreachable!()
    }

    fn told(&self, _: Deed, _: &mut App) {}

    fn utc_offset_minutes(&self) -> i32 { 0 }

    fn toggle_notices(&self, _: &mut App) {
        panic!("a request with a target must never toggle");
    }
}

struct NoToasts;

impl Post for NoToasts {
    fn show(&self, _: Toast) {
        panic!("a pause receipt must not rely on a notification");
    }

    fn close(&self, _: &str) {}
    fn sweep(&self) {}
    fn finish(&self, _: Duration) {}
}

impl Store {
    fn desktop(&self) -> Rc<Desktop> {
        let slips = Slips::with(
            Box::new(NoToasts),
            Box::new(|_, _| None),
            Box::new(|| Some(Cover { locked: true, hides: true })),
            Lang::En,
            self.home.path().join("tray.png"),
        );
        Rc::new(Desktop {
            notices: self.desk.clone(),
            plugins: Rc::new(Legacy),
            engine: Default::default(),
            events: unbounded().0,
            card_keys: Arc::new(CardKeys::new(unbounded().0)),
            last_page: self.tastes.last_page(),
            position: self.tastes.position(),
            sizes: unbounded().0,
            slips: Arc::new(slips),
            queued: Default::default(),
        })
    }
}

fn open(host: Rc<Desktop>, cx: &mut TestAppContext) -> WindowHandle<Island> {
    let mut settings = IslandSettings::default();
    settings.scenes.apps.push(AppRule {
        process: "game".into(),
        action: AppAction::Quiet,
        ..Default::default()
    });
    cx.add_window(move |_, _| {
        Island::new(host, settings, Default::default(), Room { width: 1000.0, height: 700.0 })
    })
}

#[gpui::test]
fn an_unconnected_host_returns_no_invented_current_value(cx: &mut TestAppContext) {
    let host: &dyn Host = &Legacy;
    let request = PauseRequest::new(false, true);
    let reply = cx.update(|cx| host.set_notices_paused(request.clone(), cx));
    let read = cx.update(|cx| host.read_notices_paused(cx));
    assert_eq!(reply.now_or_never(), Some(PauseReceipt { request, outcome: Unavailable, current: None }));
    assert_eq!(read.now_or_never(), Some(None));
}

#[gpui::test]
fn the_desktop_keeps_the_pressed_target_when_settings_get_there_first(cx: &mut TestAppContext) {
    for original in [false, true] {
        let store = Store::new(Some(json!({"paused": original})));
        let host = store.desktop();
        let request = PauseRequest::new(original, !original);
        store.settings_save(!original);
        store.check(1, Some(!original));
        let reply = cx.update(|cx| host.set_notices_paused(request.clone(), cx));
        cx.run_until_parked();
        let expected = PauseReceipt { request, outcome: Unchanged, current: Some(!original) };
        assert_eq!(reply.now_or_never(), Some(expected));
        store.check(0, Some(!original));
        assert_eq!(store.stored(), Some(json!({"paused": !original})));
    }
}

#[gpui::test]
fn a_locked_screen_gets_a_failure_receipt_without_a_toast(cx: &mut TestAppContext) {
    let store = Store::new(None);
    let host = store.desktop();
    std::fs::create_dir(store.home.path().join("settings.json")).unwrap();
    let request = PauseRequest::new(false, true);
    let reply = cx.update(|cx| host.set_notices_paused(request.clone(), cx));
    cx.run_until_parked();
    let expected = PauseReceipt { request, outcome: WriteFailed, current: Some(false) };
    assert_eq!(reply.now_or_never(), Some(expected));
    store.check(0, Some(false));
    assert_eq!(store.stored(), None);
}

#[gpui::test]
fn manual_resume_leaves_automatic_quiet_until_the_game_is_gone(cx: &mut TestAppContext) {
    cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
    let store = Store::new(Some(json!({"paused": true})));
    let host = store.desktop();
    let island = open(host.clone(), cx);
    let request = PauseRequest::new(true, false);
    let reply = island.update(cx, |island, window, cx| {
        island.set_quiet(true, window, cx);
        let game = Front { process: "game".into(), here: true, ..Default::default() };
        island.look_around(Some(&game), window, cx);
        assert!(island.desk().is_quiet());
        host.set_notices_paused(request.clone(), cx)
    }).unwrap();
    cx.run_until_parked();
    let receipt = reply.now_or_never().unwrap();
    assert_eq!(receipt, PauseReceipt { request, outcome: Saved, current: Some(false) });
    store.check(1, Some(false));
    island.update(cx, |island, window, cx| {
        island.set_quiet(receipt.current.unwrap(), window, cx);
        assert!(island.desk().is_quiet());
        island.look_around(None, window, cx);
        assert!(!island.desk().is_quiet());
    }).unwrap();
}

#[gpui::test]
fn reopening_and_repeating_the_choice_cannot_claim_a_late_receipt(cx: &mut TestAppContext) {
    cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
    let store = Store::new(None);
    let host = store.desktop();
    let old = open(host.clone(), cx);
    let first = PauseRequest::new(false, true);
    let late = old.update(cx, |_, window, cx| {
        let reply = host.set_notices_paused(first.clone(), cx);
        window.remove_window();
        reply
    }).unwrap();
    cx.run_until_parked();
    store.check(1, Some(true));
    store.settings_save(false);
    let new = open(host.clone(), cx);
    let read = new.update(cx, |_, _, cx| host.read_notices_paused(cx)).unwrap();
    cx.run_until_parked();
    assert_eq!(read.now_or_never(), Some(Some(false)));
    store.check(1, Some(false));
    let second = PauseRequest::new(false, true);
    let receipt = late.now_or_never().unwrap();
    assert_eq!(receipt, PauseReceipt { request: first, outcome: Saved, current: Some(true) });
    assert_ne!(receipt.request, second);
    assert!(!new.update(cx, |island, _, _| island.desk().is_quiet()).unwrap());
    let reply = new.update(cx, |_, _, cx| host.set_notices_paused(second.clone(), cx)).unwrap();
    cx.run_until_parked();
    assert_eq!(reply.now_or_never(), Some(PauseReceipt { request: second, outcome: Saved, current: Some(true) }));
    store.check(1, Some(true));
}

#[gpui::test]
fn dropping_the_waiter_does_not_cancel_or_repeat_an_accepted_save(cx: &mut TestAppContext) {
    let store = Store::new(None);
    let host = store.desktop();
    let reply = cx.update(|cx| host.set_notices_paused(PauseRequest::new(false, true), cx));
    drop(reply);
    drop(host);
    cx.run_until_parked();
    store.check(1, Some(true));
    assert_eq!(store.stored(), Some(json!({"paused": true})));
}
