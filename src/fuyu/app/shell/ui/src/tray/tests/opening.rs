use std::rc::Rc;

use app_shell_core::{popup::Anchor, tray::Deed};
use gpui::{AnyElement, App, AppContext, IntoElement, TestAppContext, Window, div, size};

use super::{NOTEPAD, bench, command};
use crate::{
    PopupDeed, PopupHost, PopupSpec, Stays,
    popup::{Fitted, Looked, Popup},
};

#[gpui::test]
fn a_click_opens_the_card_and_the_next_one_closes_it(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.click();
    assert!(bench.open());
    bench.click();
    assert!(!bench.open());
    assert_eq!(bench.host.menus.get(), 0);
}

#[gpui::test]
fn the_click_that_took_the_focus_away_does_not_open_it_again(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.click();
    bench.click();
    bench.wait(300);
    bench.click();
    assert!(!bench.open());
    bench.wait(200);
    bench.click();
    assert!(bench.open());
}

#[gpui::test]
fn a_computer_that_cannot_draw_gets_the_menu(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.host.blind.set(true);
    bench.click();
    assert!(!bench.open());
    assert_eq!(bench.host.menus.get(), 1);
    bench.host.blind.set(false);
    bench.sight.borrow_mut().displays.clear();
    bench.click();
    assert!(!bench.open());
    assert_eq!(bench.host.menus.get(), 2);
}

struct Empty;

impl PopupHost for Empty {
    fn content(&self, _: &mut Window, _: &mut App) -> AnyElement {
        div().into_any_element()
    }

    fn told(&self, _: PopupDeed, _: &mut Window, _: &mut App) {}
}

#[gpui::test]
fn a_card_whose_window_cannot_be_looked_after_says_so_once(cx: &mut TestAppContext) {
    let failures = Rc::new(std::cell::Cell::new(0));
    let told = Rc::clone(&failures);
    let popup = cx.update(|cx| {
        app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx);
        let spec = PopupSpec {
            stays: Stays::default(),
            name: "card".into(),
            size: size(300.0, 300.0),
            anchor: Anchor::Pointer,
            pinned: None,
            keep: None,
        };
        let fitted = Fitted {
            place: Rc::new(|_| None),
            failed: Rc::new(move |_| told.set(told.get() + 1)),
        };
        let eyes = Rc::new(Looked::default);
        cx.new(|cx| Popup::seeing(eyes, spec, Rc::new(Empty), cx).fitted(fitted, true))
    });
    cx.update(|cx| popup.update(cx, Popup::warm));
    cx.run_until_parked();
    assert_eq!(failures.get(), 0);
    cx.update(|cx| popup.update(cx, Popup::open));
    cx.run_until_parked();
    assert_eq!(failures.get(), 1);
    assert!(!cx.read(|cx| popup.read(cx).is_open()));
    assert!(cx.windows().is_empty());
}

#[gpui::test]
fn a_closed_card_is_gone_after_two_minutes(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.click();
    bench.click();
    bench.wait(119_000);
    assert!(bench.window().is_some());
    bench.wait(2_000);
    assert!(bench.window().is_none());
    bench.click();
    assert!(bench.open());
}

#[gpui::test]
fn a_card_made_ahead_is_gone_after_two_minutes_unless_it_was_opened(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.warm();
    bench.wait(119_000);
    assert!(bench.window().is_some());
    bench.wait(2_000);
    assert!(bench.window().is_none());
    bench.warm();
    bench.wait(60_000);
    bench.click();
    bench.wait(120_000);
    assert!(bench.open() && bench.window().is_some());
}

#[gpui::test]
fn going_elsewhere_closes_the_card(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.click();
    let mut looked = bench.looked.get();
    looked.window = Some(NOTEPAD + 1);
    bench.looked.set(looked);
    let popup = bench.cx.read(|cx| bench.card.read(cx).popup.clone());
    let heard = app_shell_native::Moment::Deactivated;
    bench
        .cx
        .update(|cx| popup.update(cx, |popup, cx| popup.hear(heard, cx)));
    bench.cx.run_until_parked();
    assert!(!bench.open());
}

#[gpui::test]
fn the_card_is_as_tall_as_what_is_in_it(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.click();
    let tall = |bench: &mut super::Bench| {
        bench.nodes();
        bench.cx.read(|cx| bench.card.read(cx).size(cx).height)
    };
    let before = tall(&mut bench);
    bench.state(|state| {
        let more = ["one", "two", "three"].map(|id| command(id, id));
        state.commands.extend(more);
    });
    let after = tall(&mut bench);
    assert!((after - before - 96.0).abs() < 1.5, "{before} {after}");
    bench.click();
    bench.state(|state| state.commands.clear());
    bench.wait(500);
    bench.click();
    let reopened = bench.cx.read(|cx| bench.card.read(cx).size(cx).height);
    assert!(reopened < before, "{reopened} {before}");
}

#[gpui::test]
fn a_command_runs_after_the_card_is_gone(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.click();
    bench.press("Tidy up");
    assert!(!bench.open());
    bench.wait(400);
    let ran = Deed::Command {
        plugin: "ann.tools".to_owned(),
        id: "tidy".to_owned(),
    };
    assert_eq!(bench.deeds(), [ran]);
}

#[gpui::test]
fn first_open_measures_height_before_appearing(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.state(|state| {
        state.commands.clear();
        state.pages.clear();
        state.switches.clear();
    });
    bench.click();
    let initial = bench.cx.read(|cx| bench.card.read(cx).size(cx).height);
    bench.nodes();
    let drawn = bench.cx.read(|cx| bench.card.read(cx).size(cx).height);
    assert!((initial - drawn).abs() < 1.5, "{initial} {drawn}");
    assert!((initial - 480.0).abs() > 10.0, "{initial}");
}

#[test]
fn mac_tray_target_uses_the_clicked_screens_backing_scale() {
    use app_shell_core::{
        place::Rect,
        tray::{Display, System},
    };
    use app_shell_native::Pixels;

    let retina = Display {
        area: Rect::new(0, 0, 1512, 982),
        work: Rect::new(0, 37, 1512, 945),
        scale: 1.0,
    };
    let plain = Display {
        area: Rect::new(1512, 0, 1920, 1080),
        work: Rect::new(1512, 25, 1920, 1055),
        scale: 1.0,
    };
    let plain_only = super::Sight {
        pointer: (22, 10),
        displays: vec![(
            Display {
                area: Rect::new(0, 0, 1920, 1080),
                work: Rect::new(0, 25, 1920, 1055),
                scale: 1.0,
            },
            1.0,
        )],
    };
    assert_eq!(
        super::super::target_icon(System::Mac, Pixels::new(20, 0, 30, 24), &plain_only),
        Some(Rect::new(20, 0, 30, 24))
    );

    let on_retina = super::Sight {
        pointer: (1310, 12),
        displays: vec![(retina, 2.0), (plain, 1.0)],
    };
    assert_eq!(
        super::super::target_icon(System::Mac, Pixels::new(2600, 0, 60, 74), &on_retina),
        Some(Rect::new(1300, 0, 30, 37))
    );

    let on_plain = super::Sight {
        pointer: (2610, 12),
        displays: vec![(retina, 2.0), (plain, 1.0)],
    };
    assert_eq!(
        super::super::target_icon(System::Mac, Pixels::new(2600, 0, 30, 24), &on_plain),
        Some(Rect::new(2600, 0, 30, 24))
    );
}
