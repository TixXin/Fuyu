mod menu;

use app_shell_core::{
    board::layout::{Item, Layout, Setting, Settings},
    desktop::{cards::Card, frame::Frame, settings::Saved},
};
use app_shell_settings::widget_target::{Destination, Openings};
use gpui::TestAppContext;

use super::{Failure, Identity, Place, Target};
use menu::{with_card_pages, with_each_runtime};

const PLUGIN: &str = "@example/forecast";

fn city(name: &str) -> Settings {
    Settings::from([("city".into(), Setting::Text(name.into()))])
}

fn desktop() -> Saved {
    let mut saved = Saved::default();
    saved.settings.on = true;
    for (id, name, revision, top) in [("A", "Oslo", 5, 16.0), ("B", "Lima", 7, 240.0)] {
        saved.cards.items.push(Card {
            id: id.into(),
            plugin: PLUGIN.into(),
            widget: "weather".into(),
            click_through: id == "B",
            settings: city(name),
            revision,
            frame: Frame::new(16.0, top, 320.0, 176.0),
            ..Card::default()
        });
    }
    saved.cards.made = 2;
    saved
}

#[gpui::test]
fn the_desktop_menu_and_home_deed_keep_all_three_copies_distinct(cx: &mut TestAppContext) {
    with_each_runtime(cx, |menu, cx| {
        let bridge = &menu.bridge;
        menu.island.update(cx, |island, window, cx| {
            bridge.begin_home(|_| {}, island, window, cx);
            let item = Item {
                id: "A".into(), plugin: PLUGIN.into(), widget: "weather".into(),
                settings: city("Tokyo"), revision: 11, ..Item::default()
            };
            let layout = Layout { items: vec![item], made: 1 };
            bridge.board().unwrap().update(cx, |board, cx| board.set_layout(layout, cx));
        }).unwrap();

        let openings = Openings::default();
        for (place, id, instance, name, revision) in [
            (Place::Desktop, "A", "desktop/A", "Oslo", 5),
            (Place::Desktop, "B", "desktop/B", "Lima", 7),
            (Place::Home, "A", "A", "Tokyo", 11),
        ] {
            let target = menu.select(place, id, cx).unwrap();
            assert_eq!(target.identity, Identity {
                place, plugin: PLUGIN.into(), widget: "weather".into(), stored_id: id.into(), sdk_instance: instance.into(),
            });
            assert_eq!(target.settings, city(name));
            assert_eq!(target.revision, revision);
            let pending = openings.begin(Destination::Classic, Ok(target));
            assert_eq!(cx.update(|cx| bridge.deliver_widget(pending, cx)), Ok(Some(Target::Plugin(PLUGIN.into()))));
        }

        assert_eq!(menu.select(Place::Home, "B", cx), Err(Failure::Missing));
        let home = menu.select(Place::Home, "A", cx).unwrap();
        let pending = openings.begin(Destination::Classic, Ok(home));
        cx.update(|cx| {
            bridge.board().unwrap().update(cx, |board, cx| board.set_layout(Layout::default(), cx));
            assert_eq!(bridge.deliver_widget(pending, cx), Err(Failure::Missing));
        });
    });
}

#[gpui::test]
fn superseded_replayed_and_removed_card_rows_never_send_settings(cx: &mut TestAppContext) {
    with_each_runtime(cx, |menu, cx| {
        let old = menu.open_settings("B", cx);
        let current = menu.open_settings("B", cx);
        menu.pick(&old, cx);
        menu.expect_none();
        menu.pick(&current, cx);
        assert_eq!(menu.receive().unwrap().identity.sdk_instance, "desktop/B");
        menu.pick(&current, cx);
        menu.expect_none();

        let stale = menu.open_settings("B", cx);
        let mut removed = desktop();
        removed.cards.remove("B").unwrap();
        cx.update(|cx| menu.bridge.set_desktop(removed, cx));
        cx.run_until_parked();
        assert!(cx.read(|cx| menu.bridge.desktop_window("B", cx)).is_none());
        menu.pick(&stale, cx);
        menu.expect_none();
    });
}

#[gpui::test]
fn the_same_desktop_id_cannot_redirect_a_request_to_a_different_owner_or_widget(cx: &mut TestAppContext) {
    with_each_runtime(cx, |menu, cx| {
        let bridge = &menu.bridge;
        let openings = Openings::default();
        let original = desktop();
        let mut removed = original.clone();
        removed.cards.remove("B").unwrap();
        let mut replaced = original.clone();
        replaced.cards.items[1].plugin = "@example/other".into();
        let mut different = original.clone();
        different.cards.items[1].widget = "other".into();
        let mut disabled = original.clone();
        disabled.settings.on = false;
        for (next, failure) in [
            (removed, Failure::Missing), (replaced, Failure::Replaced),
            (different, Failure::Replaced), (disabled, Failure::Unavailable),
        ] {
            let target = menu.select(Place::Desktop, "B", cx).unwrap();
            assert_eq!(target.identity.sdk_instance, "desktop/B");
            let pending = openings.begin(Destination::Classic, Ok(target));
            cx.update(|cx| {
                bridge.set_desktop(next.clone(), cx);
                assert_eq!(bridge.deliver_widget(pending, cx), Err(failure));
                let desktop = bridge.desktop().unwrap();
                assert_eq!(desktop.read(cx).settings(), next.settings);
                assert_eq!(desktop.read(cx).cards(), &next.cards);
            });
            cx.update(|cx| bridge.set_desktop(original.clone(), cx));
        }
    });
}

#[gpui::test]
fn a_card_with_its_own_settings_opens_one_window_that_closes_with_the_card(cx: &mut TestAppContext) {
    with_card_pages(cx, |menu, cx| {
        let bridge = &menu.bridge;
        let openings = Openings::default();
        let target = menu.select(Place::Desktop, "B", cx).unwrap();
        let before = cx.windows().len();
        for _ in 0..2 {
            let pending = openings.begin(Destination::Classic, Ok(target.clone()));
            assert_eq!(cx.update(|cx| bridge.deliver_widget(pending, cx)), Ok(None));
            cx.run_until_parked();
            assert_eq!(cx.windows().len(), before + 1);
        }
        let mut removed = desktop();
        removed.cards.remove("B").unwrap();
        cx.update(|cx| bridge.set_desktop(removed, cx));
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), before - 1);
    });
}
