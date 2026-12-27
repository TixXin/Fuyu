use std::cell::Cell;

use app_shell_core::{
    desktop::{cards::Cards, frame::Frame, ground::Ground, plan::plan},
    place::Rect,
};
use app_shell_native::{Pixels, Seen};
use gpui::TestAppContext;

use super::*;

fn main_screen() -> Screen {
    Screen {
        id: "main".into(),
        area: Pixels::new(0, 0, 1440, 900),
        work: Pixels::new(0, 24, 1440, 812),
        scale: 1.0,
        primary: true,
        notch: None,
    }
}

fn external() -> Screen {
    Screen {
        id: "external".into(),
        area: Pixels::new(-1600, -180, 1600, 1000),
        work: Pixels::new(-1536, -156, 1536, 976),
        primary: false,
        ..main_screen()
    }
}

fn desk(screen: &Screen, seen: Seen) -> Desk {
    Desk { screen: Screen { work: screen.area, ..screen.clone() }, seen }
}

fn ground(desk: &Desk) -> Ground {
    let screen = &desk.screen;
    let rect = |p: Pixels| Rect::new(p.left, p.top, p.width(), p.height());
    Ground { id: screen.id.clone(), area: rect(screen.area), work: rect(screen.work), primary: screen.primary, unit: 1.0 }
}

#[test]
fn two_copies_use_their_own_menu_and_dock_offsets_once() {
    let (main, left) = (main_screen(), external());
    let desks = vec![desk(&left, Seen::Open), desk(&main, Seen::Open)];
    let screens = with_work(desks.clone(), vec![main.clone(), left]);
    let grounds = screens.iter().map(ground).collect::<Vec<_>>();
    let mut cards = Cards::default();
    let near = Frame::new(16.0, 16.0, 320.0, 176.0);
    let far = near.at(1104.0, 704.0);
    cards.add("one", "clock", grounds[0].home(), near);
    cards.add("one", "clock", grounds[1].home(), far);
    let both = plan(&cards, &grounds);
    assert_eq!(grounds[both[0].ground].pixels(&both[0].frame), Rect::new(-1520, -140, 320, 176));
    let bottom = grounds[both[1].ground].pixels(&both[1].frame);
    assert!(bottom.bottom() < main.work.bottom);
    assert_eq!((bottom.width, bottom.height), (320, 176));

    let right = Screen { work: Pixels::new(0, 24, 1376, 876), ..main };
    let alone = with_work(vec![desks[1].clone()], vec![right.clone()]);
    let primary = ground(&alone[0]);
    let moved = plan(&cards, std::slice::from_ref(&primary));
    assert_eq!(moved.len(), 2);
    for spot in moved {
        let at = primary.pixels(&spot.frame);
        assert!(at.right() < right.work.right && at.bottom() < right.work.bottom);
    }
    assert_eq!(plan(&cards, &grounds), both);
    assert_eq!((cards.items[0].home.id.as_str(), cards.items[1].frame), ("external", far));
}

#[test]
fn identical_frames_do_not_share_insets_or_visibility() {
    let first = main_screen();
    let second = Screen { id: "second".into(), work: Pixels::new(60, 24, 1380, 876), ..first.clone() };
    let desks = vec![desk(&second, Seen::Fullscreen), desk(&first, Seen::Covered)];
    let got = with_work(desks, vec![first.clone(), second.clone()]);
    assert_eq!(got, [Desk { screen: second, seen: Seen::Fullscreen }, Desk { screen: first, seen: Seen::Covered }]);
}

#[test]
fn an_injected_work_area_is_not_adjusted_again() {
    let given = Desk { screen: main_screen(), seen: Seen::Open };
    let visible = Screen { work: Pixels::new(64, 24, 1376, 876), ..main_screen() };
    assert_eq!(with_work(vec![given.clone()], vec![visible]), [given]);
}

#[test]
fn a_partial_or_ambiguous_change_waits_for_a_consistent_pair() {
    let main = main_screen();
    let desks = vec![desk(&main, Seen::Open)];
    let moved = Pixels::new(20, 0, 1440, 900);
    for screens in [
        vec![],
        vec![Screen { id: "replacement".into(), ..main.clone() }],
        vec![Screen { area: moved, work: moved, ..main.clone() }],
        vec![Screen { primary: false, ..main.clone() }],
        vec![Screen { work: Pixels::default(), ..main.clone() }],
        vec![Screen { work: moved, ..main.clone() }],
        vec![main.clone(), external()],
    ] {
        assert!(with_work(desks.clone(), screens).is_empty());
    }
    let doubled = [desks.clone(), desks].concat();
    assert!(with_work(doubled, vec![main.clone(), main]).is_empty());
    assert!(with_work(Vec::new(), vec![external()]).is_empty());
}

#[test]
fn a_late_window_list_cannot_cross_a_disconnect_and_reconnect() {
    let (changed, current) = watch::channel(vec![main_screen()]);
    let (check, _checks) = mpsc::channel(1);
    let read = Arc::new(move || {
        changed.send_replace(Vec::new());
        changed.send_replace(vec![main_screen()]);
        vec![desk(&main_screen(), Seen::Fullscreen)]
    });
    assert!(corrected(read, current, check)().is_empty());
}

#[gpui::test]
fn event_refresh_and_silent_dock_changes_reuse_the_injected_eyes(cx: &mut TestAppContext) {
    let main = main_screen();
    let eyes = Eyes {
        desks: Arc::new(|| vec![desk(&main_screen(), Seen::Covered)]),
        points: true,
        ..Eyes::default()
    };
    let visible = Rc::new(Cell::new(main.work));
    let read = Rc::clone(&visible);
    let screens = move || vec![Screen { work: read.get(), ..main_screen() }];
    let changes = Rc::new(Cell::new(0));
    let heard = Rc::clone(&changes);
    let (eyes, work) = cx.update(|cx| attach(eyes, screens, move |_| heard.set(heard.get() + 1), cx));
    let work = work.unwrap();
    assert_eq!((eyes.desks)(), [Desk { screen: main.clone(), seen: Seen::Covered }]);
    let right = Pixels::new(0, 24, 1376, 876);
    visible.set(right);
    work.refresh();
    assert_eq!((eyes.desks)()[0].screen.work, right);
    cx.run_until_parked();
    assert_eq!(changes.get(), 0);
    visible.set(main.area);
    let _ = (eyes.desks)();
    cx.run_until_parked();
    assert_eq!((eyes.desks)()[0].screen.work, main.area);
    cx.run_until_parked();
    assert_eq!(changes.get(), 1);
}

#[gpui::test]
fn pixel_desks_keep_their_work_area_and_dpi(cx: &mut TestAppContext) {
    let supplied = Desk { screen: Screen { scale: 1.5, ..main_screen() }, seen: Seen::Open };
    let expected = supplied.clone();
    let eyes = Eyes { desks: Arc::new(move || vec![supplied.clone()]), points: false, ..Eyes::default() };
    let (eyes, _) = cx.update(|cx| attach(eyes, || panic!("not a point display"), |_| panic!("no refresh"), cx));
    assert_eq!((eyes.desks)(), [expected]);
}
