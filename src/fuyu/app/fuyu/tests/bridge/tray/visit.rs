use app_kernel::News;
use app_shell_ui::Host;
use fuyu_api::Surface;
use gpui::App;

use super::*;

const RAIL_NEXT: &str = "@a/rail#next";
const BUS_NEXT: &str = "@b/bus#next";
const PAIR: &str = r#"points = [
    { kind = "island.page/v2", id = "stop", title = { zh = "到站", en = "Arrival" } },
    { kind = "island.page/v2", id = "next", title = { zh = "到站", en = "Arrival" } }
]"#;

#[derive(Debug, Default, PartialEq, Eq)]
struct Calls {
    visible: usize,
    render: usize,
}

fn calls(world: &fake::World, key: &str) -> Calls {
    let (plugin, id) = key.split_once('#').unwrap();
    let wanted = Surface::page(id);
    let mut calls = Calls::default();
    for (owner, message) in fake::lock(&world.fakes.heard).iter() {
        if owner.as_ref() != plugin {
            continue;
        }
        match serde_json::from_str::<Inbound>(message).unwrap() {
            Inbound::Visible { surface, visible: true } if surface == wanted => calls.visible += 1,
            Inbound::Render { surface, .. } if surface == wanted => calls.render += 1,
            _ => {}
        }
    }
    calls
}

fn layout(pages: &[(&str, Dock)]) -> PageLayout {
    let mut layout = PageLayout::default();
    for &(key, dock) in pages {
        layout.set_dock(key, dock);
    }
    layout
}

impl Arrivals {
    fn sides(&self, layout: PageLayout, pin: Option<&str>, cx: &mut TestAppContext) {
        let mut settings = WingSettings::default();
        settings.left.on = true;
        settings.right.on = true;
        settings.left.pinned = pin.is_some();
        settings.left.last_page = pin.map(str::to_owned);
        self.layout(layout.clone(), cx);
        cx.update(|cx| self.rig.bridge.set_wings(settings, cx));
        self.layout(layout, cx);
        cx.run_until_parked();
    }

    fn accept(&mut self, deed: &TrayDeed, dock: Dock, cx: &mut App) {
        assert_eq!(self.deliver_now(deed, cx), Some(dock));
        assert_eq!(self.shows, 0);
    }

    #[track_caller]
    fn silent(&self, keys: &[&str]) {
        for key in keys {
            assert_eq!(calls(&self.rig.world, key), Calls::default(), "{key}");
        }
    }

    fn reached(&mut self, keys: &[&str], cx: &mut TestAppContext) {
        self.rig.see(cx, "the selected wing pages starting their first render", |_, world| {
            keys.iter().all(|key| {
                let calls = calls(world, key);
                calls.visible > 0 && calls.render > 0
            })
        });
        for key in keys {
            assert_eq!(calls(&self.rig.world, key), Calls { visible: 1, render: 1 }, "{key}");
        }
    }

    fn finish_wings(self, cx: &mut TestAppContext) {
        assert_eq!(self.shows, 0);
        assert!(!self.rig.is_open(cx));
        cx.update(|cx| self.rig.bridge.set_wings(WingSettings::default(), cx));
        cx.run_until_parked();
        self.close(cx);
    }
}

#[gpui::test]
fn a_same_version_reinstall_after_acceptance_needs_a_new_click(cx: &mut TestAppContext) {
    for (plugin, key, node, reinstall_original) in [
        (RUST, RAIL, false, false),
        (NODE, BUS, true, false),
        (RUST, RAIL, true, false),
        (NODE, BUS, false, false),
        (RUST, RAIL, true, true),
    ] {
        let mut test = Arrivals::new(cx);
        test.sides(layout(&[(RAIL, Dock::Left), (BUS, Dock::Left)]), None, cx);
        let old = test.row(key, cx);
        let held = test.rig.world.kernel.plugins();
        cx.update(|cx| {
            test.accept(&old, Dock::Left, cx);
            install(&test.rig, plugin, "new", node);
            if reinstall_original {
                install(&test.rig, RUST, "rail", false);
            }
            test.silent(&[RAIL, BUS]);
        });
        cx.run_until_parked();
        assert_eq!(old, test.row(key, cx));
        test.silent(&[RAIL, BUS]);
        test.rig.frame(cx);
        let fresh = test.row(key, cx);
        assert_ne!(old, fresh);
        test.reject(&old, cx);
        test.silent(&[RAIL, BUS]);
        cx.update(|cx| test.accept(&fresh, Dock::Left, cx));
        test.reached(&[key], cx);
        test.silent(&[if key == BUS { RAIL } else { BUS }]);
        drop(held);
        test.finish_wings(cx);
    }
}

#[gpui::test]
fn equal_titles_on_both_sides_keep_the_last_explicit_full_key(cx: &mut TestAppContext) {
    let mut test = Arrivals::new(cx);
    test.rig.world.fakes.script("pair", || arrival("到站正文"));
    install_pages(&test.rig, RUST, "pair", false, PAIR);
    install_pages(&test.rig, NODE, "pair", true, PAIR);
    test.rig.told(cx, News::Plugins);
    test.rig.frame(cx);
    let [a, b, c, d] = [RAIL, RAIL_NEXT, BUS, BUS_NEXT].map(|key| test.row(key, cx));
    assert!(cx.read(|cx| test.card.read(cx).state().pages.iter().all(|row| row.name == "到站")));
    let mut moved = layout(&[(RAIL, Dock::Left), (RAIL_NEXT, Dock::Left), (BUS, Dock::Right), (BUS_NEXT, Dock::Right)]);
    test.sides(moved.clone(), None, cx);
    let TrayDeed::BoundPage { binding, .. } = &a else { panic!() };
    test.reject(&TrayDeed::BoundPage { key: RAIL_NEXT.into(), binding: binding.clone() }, cx);
    cx.update(|cx| {
        for deed in [&a, &b, &a, &a] {
            test.accept(deed, Dock::Left, cx);
        }
        test.accept(&c, Dock::Right, cx);
        test.accept(&d, Dock::Right, cx);
        for key in [RAIL_NEXT, RAIL, BUS, BUS_NEXT] {
            assert!(test.rig.bridge.opens_beside(key, false, cx));
        }
        moved.order = vec![BUS_NEXT.into(), RAIL_NEXT.into(), BUS.into(), RAIL.into()];
        moved.set_name(RAIL, Some("改名"));
        test.rig.bridge.set_tray_layout(moved, cx);
        test.rig.bridge.wing_screens_changed(cx);
        test.silent(&[RAIL, RAIL_NEXT, BUS, BUS_NEXT]);
    });
    test.reached(&[RAIL, BUS_NEXT], cx);
    test.silent(&[RAIL_NEXT, BUS]);
    assert_eq!(a, test.row(RAIL, cx));
    assert_eq!(d, test.row(BUS_NEXT, cx));
    cx.update(|cx| {
        assert!(test.rig.bridge.opens_beside(RAIL_NEXT, false, cx));
        assert!(test.rig.bridge.opens_beside(BUS, false, cx));
    });
    test.reached(&[RAIL_NEXT, BUS], cx);
    test.finish_wings(cx);
}

#[gpui::test]
fn only_a_move_before_acceptance_changes_the_destination(cx: &mut TestAppContext) {
    let mut test = Arrivals::new(cx);
    test.sides(layout(&[(BUS, Dock::Left)]), None, cx);
    let deed = test.row(BUS, cx);
    test.layout(layout(&[(BUS, Dock::Right), (RAIL, Dock::Right)]), cx);
    cx.update(|cx| {
        test.accept(&deed, Dock::Right, cx);
        test.rig.bridge.set_tray_layout(layout(&[(BUS, Dock::Left), (RAIL, Dock::Right)]), cx);
    });
    cx.run_until_parked();
    test.rig.frame(cx);
    test.silent(&[RAIL, BUS]);
    assert_eq!(deed, test.row(BUS, cx));
    cx.update(|cx| test.accept(&deed, Dock::Left, cx));
    test.reached(&[BUS], cx);
    test.silent(&[RAIL]);
    test.finish_wings(cx);
}

#[gpui::test]
fn turning_off_and_withdrawing_a_tray_row_cancel_only_the_pending_visit(cx: &mut TestAppContext) {
    let mut test = Arrivals::new(cx);
    test.sides(layout(&[(RAIL, Dock::Left), (BUS, Dock::Right)]), None, cx);
    let rail = test.row(RAIL, cx);
    let bus = test.row(BUS, cx);
    cx.update(|cx| {
        test.accept(&rail, Dock::Left, cx);
        test.accept(&bus, Dock::Right, cx);
        test.rig.runtime.block_on(test.rig.world.kernel.turn_off(RUST, Why::User)).unwrap();
        test.card.update(cx, |card, cx| card.update_state(|state| state.pages.retain(|row| row.key != BUS), cx));
    });
    cx.run_until_parked();
    test.rig.frame(cx);
    test.silent(&[RAIL, BUS]);
    let fresh = test.row(BUS, cx);
    assert_ne!(bus, fresh);
    cx.update(|cx| test.accept(&fresh, Dock::Right, cx));
    test.reached(&[BUS], cx);
    test.silent(&[RAIL]);
    test.finish_wings(cx);
}

#[gpui::test]
fn rejecting_a_new_visit_keeps_a_pinned_drawer_usable(cx: &mut TestAppContext) {
    let mut test = Arrivals::new(cx);
    test.sides(layout(&[(RAIL, Dock::Left), (BUS, Dock::Left)]), Some(RAIL), cx);
    test.reached(&[RAIL], cx);
    let bus = test.row(BUS, cx);
    cx.update(|cx| {
        test.accept(&bus, Dock::Left, cx);
        install(&test.rig, NODE, "new", true);
    });
    cx.run_until_parked();
    test.rig.frame(cx);
    test.silent(&[BUS]);
    let fresh = test.row(BUS, cx);
    assert_ne!(bus, fresh);
    cx.update(|cx| test.accept(&fresh, Dock::Left, cx));
    test.reached(&[BUS], cx);
    test.finish_wings(cx);
}
