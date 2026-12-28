use app_shell_core::desktop::settings::Saved;
use app_shell_settings::{
    Watching,
    widget_target::{Destination, Failure, Opening, Openings, Place, Request},
};
use gpui::{AppContext, TestAppContext};

use super::{PLUGIN, Target, city, desktop, menu::{Menu, with_card_pages, with_each_runtime}};

fn receive(menu: &Menu, openings: &Openings, cx: &mut TestAppContext) -> (Watching, Request) {
    let received = cx.update(|cx| cx.new(|_| None::<Request>));
    let slot = received.clone();
    let watch = openings.subscribe(Destination::Fresh, move |opening, cx| {
        let Opening::Widget(request) = opening else { panic!("应该收到当前卡的设置请求") };
        slot.update(cx, |slot, _| assert!(slot.replace(request).is_none()));
    });
    let pick = menu.select(Place::Desktop, "B", cx);
    let pending = pick.begin(openings, Destination::Fresh);
    let request = cx.update(|cx| {
        assert_eq!(pending(&menu.bridge, cx), Ok(None));
        received.update(cx, |slot, _| slot.take().unwrap())
    });
    (watch, request)
}

fn rejected(request: &mut Request, failure: Failure, cx: &mut TestAppContext) {
    let original = request.target().clone();
    cx.read(|cx| {
        assert_eq!(request.check(cx), Err(failure));
        assert_eq!(request.refresh(cx), Err(failure));
        assert_eq!(request.target(), &original);
    });
}

#[gpui::test]
fn identical_reinstalls_block_the_menu_the_queued_card_page_and_later_reads(cx: &mut TestAppContext) {
    with_card_pages(cx, |menu, cx| {
        let extra = ", card_settings = true";
        let row = menu.open_settings("B", cx);
        menu.install(PLUGIN, "before-pick", extra);
        menu.pick(&row, cx);
        menu.expect_none();

        let openings = Openings::default();
        let pick = menu.select(Place::Desktop, "B", cx);
        let pending = pick.begin(&openings, Destination::Fresh);
        let before = cx.windows().len();
        menu.install(PLUGIN, "after-pick", extra);
        assert_eq!(cx.update(|cx| pending(&menu.bridge, cx)), Err(Failure::Replaced));
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), before);

        let (_watch, mut request) = receive(menu, &openings, cx);
        assert_eq!(cx.read(|cx| request.check(cx)), Ok(()));
        menu.install(PLUGIN, "after-delivery", extra);
        rejected(&mut request, Failure::Replaced, cx);
        assert_eq!(cx.windows().len(), before);
    });
}

#[gpui::test]
fn a_move_and_another_cards_edit_do_not_hide_a_conflict_or_allow_a_new_owner(cx: &mut TestAppContext) {
    with_each_runtime(cx, |menu, cx| {
        let openings = Openings::default();
        let mut saved = desktop();
        let pick = menu.select(Place::Desktop, "B", cx);
        let pending = pick.begin(&openings, Destination::Fresh);
        saved.cards.items[0].settings = city("Tokyo");
        saved.cards.items[0].revision += 1;
        saved.cards.items[1].frame.left += 64.0;
        cx.update(|cx| menu.bridge.set_desktop(saved.clone(), cx));
        cx.run_until_parked();
        assert_eq!(cx.update(|cx| pending(&menu.bridge, cx)), Ok(Some(Target::Plugin(PLUGIN.into()))));

        let (watch, mut request) = receive(menu, &openings, cx);
        saved.cards.items[1].settings = city("Rome");
        saved.cards.items[1].revision += 1;
        cx.update(|cx| menu.bridge.set_desktop(saved.clone(), cx));
        cx.read(|cx| {
            assert_eq!(request.check(cx), Err(Failure::Conflict));
            assert_eq!(request.target().settings, city("Lima"));
            assert_eq!(request.refresh(cx).unwrap().settings, city("Rome"));
            assert_eq!(request.check(cx), Ok(()));
        });
        let other = "@example/other";
        menu.install(other, "other", "");
        cx.update(|cx| {
            let kernel = menu.bridge.kernel().unwrap();
            menu.bridge.furnish(&kernel, &kernel.plugins(), &mut Vec::new(), &mut Vec::new(), cx);
        });
        assert_eq!(cx.read(|cx| request.check(cx)), Ok(()));
        saved.cards.items[1].plugin = other.into();
        cx.update(|cx| menu.bridge.set_desktop(saved, cx));
        cx.run_until_parked();
        rejected(&mut request, Failure::Replaced, cx);
        drop(watch);
        let pick = menu.select(Place::Desktop, "B", cx);
        let pending = pick.begin(&openings, Destination::Fresh);
        assert_eq!(cx.update(|cx| pending(&menu.bridge, cx)), Ok(Some(Target::Plugin(other.into()))));
    });
}

#[gpui::test]
fn a_reopened_window_or_new_desktop_cannot_inherit_the_same_card_number(cx: &mut TestAppContext) {
    with_each_runtime(cx, |menu, cx| {
        let openings = Openings::default();
        let bridge = &menu.bridge;
        let window = cx.read(|cx| bridge.desktop_window("B", cx)).unwrap();
        let entity = bridge.desktop().unwrap().entity_id();
        let pick = menu.select(Place::Desktop, "B", cx);
        let pending = pick.begin(&openings, Destination::Fresh);
        cx.update(|cx| bridge.set_desktop(Saved::default(), cx));
        cx.run_until_parked();
        cx.update(|cx| bridge.set_desktop(desktop(), cx));
        cx.run_until_parked();
        assert_eq!(bridge.desktop().unwrap().entity_id(), entity);
        assert_ne!(cx.read(|cx| bridge.desktop_window("B", cx)).unwrap(), window);
        assert_eq!(cx.update(|cx| pending(bridge, cx)), Err(Failure::Replaced));

        let (_watch, mut request) = receive(menu, &openings, cx);
        menu.reattach(cx);
        assert_ne!(bridge.desktop().unwrap().entity_id(), entity);
        assert!(cx.read(|cx| bridge.desktop_window("B", cx)).is_some());
        rejected(&mut request, Failure::Replaced, cx);
    });
}

#[gpui::test]
fn a_withdrawn_widget_and_ordinary_navigation_invalidate_delivered_requests(cx: &mut TestAppContext) {
    with_each_runtime(cx, |menu, cx| {
        let openings = Openings::default();
        let (_watch, mut request) = receive(menu, &openings, cx);
        cx.update(|cx| menu.bridge.furnish_desktop(&[], cx));
        rejected(&mut request, Failure::Unavailable, cx);
        cx.update(|cx| openings.ordinary(&Target::Overview, cx));
        rejected(&mut request, Failure::Superseded, cx);
    });
}
