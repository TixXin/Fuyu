use std::sync::{Arc, mpsc};

use app_kit::{Spec, Theme};
use app_shell_core::{
    arbiter::desk::{Desk, Wishes},
    board::layout::{Item, Layout, Setting, Settings},
    desktop::{cards::Card, settings::Saved},
    settings::IslandSettings,
};
use app_shell_settings::widget_target::{Destination, Openings};
use app_shell_ui::{Island, Room, board::BoardDeed, desktop::Eyes};
use gpui::TestAppContext;

use super::*;

const PLUGIN: &str = "@example/forecast";

fn city(name: &str) -> Settings {
    Settings::from([("city".into(), Setting::Text(name.into()))])
}

fn desktop() -> Saved {
    let mut saved = Saved::default();
    saved.settings.on = true;
    for (id, name, revision) in [("A", "Oslo", 5), ("B", "Lima", 7)] {
        saved.cards.items.push(Card {
            id: id.into(),
            plugin: PLUGIN.into(),
            widget: "weather".into(),
            click_through: id == "B",
            settings: city(name),
            revision,
            ..Card::default()
        });
    }
    saved.cards.made = 2;
    saved
}

fn setup(bridge: &Bridge, cx: &mut TestAppContext) -> mpsc::Receiver<Selection> {
    cx.update(|cx| {
        app_kit::install(Theme::new(&Spec::default()), cx);
        let eyes = Eyes { desks: Arc::new(Vec::new), points: false, ..Eyes::default() };
        bridge.keeps_desktop(eyes, |_| {}, cx);
        bridge.set_desktop(desktop(), cx);
    });
    let (send, received) = mpsc::channel();
    bridge.on_widget_settings(move |target| send.send(target).unwrap());
    received
}

#[gpui::test]
fn the_desktop_menu_and_home_deed_keep_all_three_copies_distinct(cx: &mut TestAppContext) {
    let (bridge, _) = Bridge::new(false);
    let received = setup(&bridge, cx);
    let host = bridge.clone();
    let island = cx.add_window(move |_, _| {
        Island::new(host, IslandSettings::default(), Desk::new(Wishes::default(), []), Room { width: 1000.0, height: 700.0 })
    });
    island.update(cx, |island, window, cx| {
        bridge.begin_home(|_| {}, island, window, cx);
        let item = Item {
            id: "A".into(), plugin: PLUGIN.into(), widget: "weather".into(),
            settings: city("Tokyo"), revision: 11, ..Item::default()
        };
        let layout = Layout { items: vec![item], made: 1 };
        bridge.board().unwrap().update(cx, |board, cx| board.set_layout(layout, cx));
    }).unwrap();

    for (place, id, instance, name, revision) in [
        (Place::Desktop, "A", "desktop/A", "Oslo", 5),
        (Place::Desktop, "B", "desktop/B", "Lima", 7),
        (Place::Home, "A", "A", "Tokyo", 11),
    ] {
        cx.update(|cx| match place {
            Place::Desktop => assert!(bridge.desktop_picked(&format!("desktop|{id}|settings"), cx)),
            Place::Home => bridge.board_told(BoardDeed::Settings { id: id.into() }, cx),
        });
        cx.run_until_parked();
        let target = received.try_recv().unwrap().unwrap();
        assert_eq!(target.identity, Identity {
            place, plugin: PLUGIN.into(), widget: "weather".into(), stored_id: id.into(), sdk_instance: instance.into(),
        });
        assert_eq!(target.settings, city(name));
        assert_eq!(target.revision, revision);
    }
    assert!(cx.update(|cx| bridge.desktop_picked("desktop|missing|settings", cx)));
    cx.update(|cx| bridge.board_told(BoardDeed::Settings { id: "B".into() }, cx));
    cx.run_until_parked();
    assert_eq!(received.try_recv().unwrap(), Err(Failure::Missing));
    assert_eq!(received.try_recv().unwrap(), Err(Failure::Missing));

    cx.update(|cx| bridge.board_told(BoardDeed::Settings { id: "A".into() }, cx));
    let openings = Openings::default();
    let pending = openings.begin(Destination::Classic, received.try_recv().unwrap());
    cx.update(|cx| {
        bridge.board().unwrap().update(cx, |board, cx| board.set_layout(Layout::default(), cx));
        assert_eq!(bridge.deliver_widget(pending, cx), Err(Failure::Missing));
    });
}

#[gpui::test]
fn the_same_desktop_id_cannot_redirect_a_request_to_a_different_owner_or_widget(cx: &mut TestAppContext) {
    let (bridge, _) = Bridge::new(false);
    let received = setup(&bridge, cx);
    let openings = Openings::default();
    let original = desktop();
    let mut removed = original.clone();
    assert!(removed.cards.remove("B").is_some());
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
        assert!(cx.update(|cx| bridge.desktop_picked("desktop|B|settings", cx)));
        cx.run_until_parked();
        let pending = openings.begin(Destination::Classic, received.try_recv().unwrap());
        cx.update(|cx| {
            bridge.set_desktop(next.clone(), cx);
            assert_eq!(bridge.deliver_widget(pending, cx), Err(failure));
            assert_eq!(bridge.desktop().unwrap().read(cx).cards(), &next.cards);
            bridge.set_desktop(original.clone(), cx);
        });
    }
}
