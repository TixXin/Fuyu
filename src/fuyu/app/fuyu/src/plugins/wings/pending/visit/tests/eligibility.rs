use app_shell_core::tray::{IslandNow, TraySettings};

use super::*;

impl Desk {
    fn entry(&self, visible: bool, island_on: bool, cx: &mut App) {
        self.tray.update(cx, |card, cx| {
            card.set_settings(TraySettings { visible, ..TraySettings::default() }, cx);
        });
        self.bridge.refresh_tray_visits(island_on, cx);
    }

    fn fallback(&self, key: &str, cx: &mut App) {
        self.entry(false, false, cx);
        assert_eq!(self.deliver(key, false, cx), Some(Dock::Left));
        assert!(self.wing(Left).read(cx).is_open());
        assert!(!self.tray.read(cx).is_open(cx));
    }
}

#[gpui::test]
fn losing_the_fallback_before_placement_requires_a_new_choice(cx: &mut TestAppContext) {
    for key in [RUST, NODE] {
        controlled(cx, |desk, gate, _, _, cx| {
            cx.update(|cx| desk.fallback(key, cx));
            cx.run_until_parked();
            desk.effects(key, false);
            cx.update(|cx| {
                desk.wing(Left).update(cx, |_, cx| desk.bridge.refresh_tray_visits(true, cx));
                assert_eq!(desk.deliver(key, true, cx), None);
                desk.bridge.refresh_tray_visits(false, cx);
            });
            cx.run_until_parked();
            assert!(!cx.read(|cx| desk.wing(Left).read(cx).is_open()));
            desk.reveal(cx);
            assert_eq!(gate.reports.get(), 0);
            desk.effects(RUST, false);
            desk.effects(NODE, false);
            cx.update(|cx| desk.fallback(key, cx));
            cx.run_until_parked();
            assert_eq!(gate.reports.get(), 1);
            desk.effects(key, true);
        });
    }
}

#[gpui::test]
fn enabling_the_island_inside_the_first_report_blocks_forwarding(cx: &mut TestAppContext) {
    for key in [RUST, NODE] {
        controlled(cx, |desk, gate, _, _, cx| {
            cx.update(|cx| desk.fallback(key, cx));
            let bridge = desk.bridge.clone();
            gate.before.replace(Some(Box::new(move |cx| {
                bridge.refresh_tray_visits(true, cx);
            })));
            desk.reveal(cx);
            assert_eq!(gate.reports.get(), 1);
            assert!(!cx.read(|cx| desk.wing(Left).read(cx).is_open()));
            desk.effects(RUST, false);
            desk.effects(NODE, false);
        });
    }
}

#[gpui::test]
fn keeping_the_icon_or_only_peeking_preserves_the_original_visit(cx: &mut TestAppContext) {
    for (key, other) in [(RUST, NODE), (NODE, RUST)] {
        for keep_icon in [false, true] {
            controlled(cx, |desk, gate, _, _, cx| {
                cx.update(|cx| {
                    desk.fallback(key, cx);
                    let original = desk.row(key, cx);
                    for now in [IslandNow::Shown, IslandNow::Behind, IslandNow::Shown] {
                        desk.tray.update(cx, |card, cx| card.update_state(|state| state.island = now, cx));
                        desk.entry(keep_icon, keep_icon, cx);
                        desk.bridge.sync_tray(cx);
                        assert_eq!(desk.row(key, cx), original);
                    }
                    assert!(desk.bridge.opens_beside(other, false, cx));
                });
                desk.reveal(cx);
                desk.effects(key, true);
                desk.effects(other, false);
                cx.update(|cx| desk.entry(false, true, cx));
                cx.run_until_parked();
                assert_eq!(gate.reports.get(), 1);
                desk.effects(key, true);
            });
        }
    }
}

#[gpui::test]
fn switching_from_a_kept_icon_to_a_fallback_updates_the_report_check(cx: &mut TestAppContext) {
    controlled(cx, |desk, gate, _, _, cx| {
        cx.update(|cx| desk.click(NODE, cx));
        let bridge = desk.bridge.clone();
        let tray = desk.tray.clone();
        gate.before.replace(Some(Box::new(move |cx| {
            tray.update(cx, |card, cx| {
                card.set_settings(TraySettings { visible: false, ..TraySettings::default() }, cx);
            });
            bridge.refresh_tray_visits(false, cx);
        })));
        desk.reveal(cx);
        assert_eq!(gate.reports.get(), 1);
        desk.effects(NODE, true);
        desk.effects(RUST, false);
    });
}

#[gpui::test]
fn a_new_same_page_choice_survives_the_old_cancellation(cx: &mut TestAppContext) {
    for replace in [false, true] {
        controlled(cx, |desk, mut gate, _, _, cx| {
            let old = desk.wing(Left);
            cx.update(|cx| {
                desk.fallback(RUST, cx);
                desk.bridge.refresh_tray_visits(true, cx);
                if replace {
                    desk.bridge.set_wings(WingSettings::default(), cx);
                    gate = desk.attach(Left, cx);
                    desk.attach(Right, cx);
                    desk.enable(false, cx);
                }
                desk.fallback(RUST, cx);
                assert!(desk.bridge.opens_beside(NODE, false, cx));
            });
            desk.reveal(cx);
            assert_eq!(old.entity_id() != desk.wing(Left).entity_id(), replace);
            assert_eq!(gate.reports.get(), 1);
            desk.effects(RUST, true);
            desk.effects(NODE, false);
        });
    }
}

#[gpui::test]
fn losing_the_icon_leaves_an_explicit_reselection_and_the_other_wing_alone(cx: &mut TestAppContext) {
    for reselect in [false, true] {
        controlled(cx, |desk, left, _, _, cx| {
            cx.update(|cx| {
                let mut layout = PageLayout::default();
                layout.set_dock(NODE, Dock::Left);
                layout.set_dock(RUST, Dock::Right);
                desk.bridge.set_tray_layout(layout, cx);
                desk.fallback(NODE, cx);
                if reselect {
                    assert!(desk.bridge.opens_beside(NODE, true, cx));
                }
                assert!(desk.bridge.opens_beside(RUST, false, cx));
                desk.bridge.refresh_tray_visits(true, cx);
            });
            desk.reveal(cx);
            assert_eq!(left.reports.get(), usize::from(reselect));
            desk.effects(NODE, reselect);
            desk.effects(RUST, true);
        });
    }
}

#[gpui::test]
fn withdrawing_the_fallback_restores_the_pinned_page(cx: &mut TestAppContext) {
    controlled(cx, |desk, gate, _, _, cx| {
        cx.update(|cx| {
            desk.enable(true, cx);
            desk.fallback(NODE, cx);
            desk.bridge.refresh_tray_visits(true, cx);
        });
        desk.reveal(cx);
        assert!(cx.read(|cx| desk.wing(Left).read(cx).is_open()));
        assert_eq!(gate.reports.get(), 1);
        desk.effects(RUST, true);
        desk.effects(NODE, false);
    });
}
