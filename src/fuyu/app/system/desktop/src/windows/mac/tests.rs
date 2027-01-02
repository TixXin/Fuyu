use std::{cell::RefCell, collections::HashMap, process::Command};

use app_system_base::Code;
use fuyu_system_desktop::windows::{Bounds, Window};
use objc2_core_foundation::{CFRetained, CFString, CFType};

use super::{
    Desk, Element, PlainBook, System, application, bundle_to_reopen,
    forward::{Reach, WindowStep, activate_window, bring_forward, lift_window, may_reopen},
    has_a_dock_icon, on_screen,
    sight::{Found, Known, in_order, in_sight, out_of_sight},
};

const ORDINARY: u32 = 7;
const HELPER: u32 = 8;

fn window(id: u64, pid: u32, width: i32, height: i32) -> Window {
    Window::new(id, String::new(), pid, Bounds::new(40, 60, width, height), false, false).with_app(None)
}

fn found(window: Window) -> Found {
    Found {
        window,
        layer: 0,
        alpha: 1.0,
    }
}

fn ids(windows: &[Window]) -> Vec<u64> {
    windows.iter().map(|window| window.id).collect()
}

fn everything() -> Vec<Found> {
    let ordinary = |id, width, height| found(window(id, ORDINARY, width, height));
    let mut transparent = ordinary(5, 800, 600);
    transparent.alpha = 0.0;
    let mut floating = ordinary(6, 800, 600);
    floating.layer = 25;
    let mut unplaced = ordinary(8, 500, 500);
    unplaced.window.bounds.x = 0;
    vec![
        ordinary(2, 800, 600),
        ordinary(1, 800, 600),
        ordinary(3, 800, 600),
        ordinary(4, 2560, 30),
        transparent,
        floating,
        found(window(7, HELPER, 800, 600)),
        unplaced,
        ordinary(9, 64, 64),
        ordinary(10, 30, 900),
        ordinary(11, 500, 500),
    ]
}

#[test]
fn windows_out_of_sight_follow_those_in_sight_and_helpers_stay_out() {
    let seen = vec![window(1, ORDINARY, 800, 600)];
    let unseen = out_of_sight(&seen, everything(), |pid| pid == ORDINARY);
    assert_eq!(ids(&unseen), [2, 3, 11]);
    let all = in_order(seen, unseen, |_| HashMap::new());
    assert_eq!(ids(&all), [1, 2, 3, 11]);
    assert!(all.iter().all(|window| !window.minimized));
}

#[test]
fn transparent_windows_are_not_in_sight() {
    let mut invisible_bar = found(window(1, ORDINARY, 2560, 32));
    invisible_bar.alpha = 0.0;
    let real = found(window(2, ORDINARY, 2560, 1440));
    let seen = in_sight(vec![invisible_bar, real]);
    assert_eq!(ids(&seen), [2]);
}

#[test]
fn what_accessibility_knows_goes_ahead_and_says_which_is_minimized() {
    let seen = vec![window(1, ORDINARY, 800, 600)];
    let unseen = vec![
        window(2, ORDINARY, 800, 600),
        window(3, ORDINARY, 800, 600),
        window(4, ORDINARY, 800, 600),
    ];
    let mut asked = Vec::new();
    let all = in_order(seen, unseen, |pid| {
        asked.push(pid);
        let known = |title: &str, minimized| Known {
            title: Some(title.to_owned()),
            minimized,
        };
        HashMap::from([
            (1, known("front", false)),
            (3, known("hidden", false)),
            (4, known("put away", true)),
        ])
    });
    assert_eq!(asked, [ORDINARY]);
    assert_eq!(ids(&all), [1, 3, 4, 2]);
    let told: Vec<(&str, bool)> = all
        .iter()
        .map(|window| (window.title.as_str(), window.minimized))
        .collect();
    assert_eq!(
        told,
        [("front", false), ("hidden", false), ("put away", true), ("", false)]
    );
}

#[derive(Default)]
struct Fake {
    trusted: bool,
    exposed: Option<bool>,
    activates: bool,
    reopens: bool,
    did: Vec<&'static str>,
}

impl Reach for Fake {
    fn trusted(&mut self) -> bool {
        self.trusted
    }

    fn raise(&mut self) -> Option<bool> {
        self.did.push("raise");
        self.exposed
    }

    fn activate(&mut self) -> bool {
        self.did.push("activate");
        self.activates
    }

    fn reopen(&mut self) -> bool {
        self.did.push("reopen");
        self.reopens
    }
}

#[test]
fn without_accessibility_the_program_still_comes_forward() {
    let mut fake = Fake {
        activates: true,
        ..Fake::default()
    };
    bring_forward(true, &mut fake).unwrap();
    assert_eq!(fake.did, ["activate"]);

    let mut away = Fake {
        activates: true,
        ..Fake::default()
    };
    bring_forward(false, &mut away).unwrap();
    assert_eq!(away.did, ["activate", "reopen"]);

    let error = bring_forward(true, &mut Fake::default()).unwrap_err();
    assert_eq!(error.code, Code::OsPermission);
}

#[test]
fn a_window_that_is_not_exposed_is_reached_through_its_program() {
    let trusted = || Fake {
        trusted: true,
        activates: true,
        ..Fake::default()
    };
    let mut near = trusted();
    bring_forward(true, &mut near).unwrap();
    assert_eq!(near.did, ["raise", "activate"]);

    let mut away = trusted();
    bring_forward(false, &mut away).unwrap();
    assert_eq!(away.did, ["raise", "activate", "reopen"]);

    let mut exposed = Fake {
        exposed: Some(true),
        ..trusted()
    };
    bring_forward(false, &mut exposed).unwrap();
    assert_eq!(exposed.did, ["raise", "activate"]);

    let mut refused = Fake {
        trusted: true,
        ..Fake::default()
    };
    assert_eq!(
        bring_forward(false, &mut refused).unwrap_err().code,
        Code::Failed
    );
}

#[test]
fn only_the_single_running_copy_of_an_app_is_asked_to_show_itself() {
    assert!(may_reopen("/Applications/Ghostty.app", 1));
    assert!(may_reopen("/Applications/Utilities/Terminal.APP/", 1));
    assert!(!may_reopen("/Applications/Ghostty.app", 2));
    assert!(!may_reopen("/Applications/Ghostty.app", 0));
    assert!(!may_reopen("/opt/homebrew/bin/alacritty", 1));
}

#[test]
fn a_running_app_tells_where_it_is_and_that_it_has_a_dock_icon() {
    let found = Command::new("/usr/bin/pgrep")
        .args(["-x", "Finder"])
        .output()
        .unwrap();
    let Some(finder) = String::from_utf8_lossy(&found.stdout)
        .lines()
        .next()
        .and_then(|pid| pid.parse().ok())
    else {
        return;
    };
    assert!(has_a_dock_icon(finder));
    assert!(bundle_to_reopen(finder).is_some_and(|path| path.ends_with("/Finder.app")));
    assert!(!has_a_dock_icon(std::process::id()));
    assert_eq!(bundle_to_reopen(std::process::id()), None);
}

#[test]
fn accessibility_is_never_asked_about_this_program() {
    assert!(application(std::process::id()).is_none());
    assert!(application(std::os::unix::process::parent_id()).is_some());
}

#[test]
fn flashing_watch_is_unsupported_on_macos() {
    let error = System::default()
        .watch_flashes(Box::new(|_| {}))
        .err()
        .expect("unsupported on macOS");
    assert_eq!(error.code, Code::Unsupported);
}

#[test]
fn focusing_window_zero_is_gone() {
    let error = System::default().focus(0).unwrap_err();
    assert_eq!(error.code, Code::Gone);
}

#[test]
fn what_is_not_an_accessibility_element_is_never_asked() {
    let text: CFRetained<CFType> = CFString::from_static_str("not-ax").into();
    assert!(Element::from_retained(text).is_none());
}

#[test]
fn the_chosen_window_is_raised_again_after_its_program_comes_forward() {
    struct FakeWindow {
        minimized: bool,
        unminimize: bool,
        main: bool,
        raise: bool,
        steps: RefCell<Vec<&'static str>>,
    }

    impl WindowStep for FakeWindow {
        fn is_minimized(&self) -> bool {
            self.minimized
        }

        fn unminimize(&self) -> bool {
            self.steps.borrow_mut().push("unminimize");
            self.unminimize
        }

        fn make_main(&self) -> bool {
            self.steps.borrow_mut().push("main");
            self.main
        }

        fn raise(&self) -> bool {
            self.steps.borrow_mut().push("raise");
            self.raise
        }
    }

    let window = FakeWindow {
        minimized: true,
        unminimize: true,
        main: false,
        raise: true,
        steps: RefCell::new(Vec::new()),
    };
    assert!(lift_window(&window));
    assert!(activate_window(Some(&window), true, |raised| {
        assert!(raised);
        window.steps.borrow_mut().push("activate");
        true
    }));
    assert_eq!(
        *window.steps.borrow(),
        ["unminimize", "main", "raise", "activate", "raise"]
    );
}

#[test]
#[ignore = "reads live macOS window list"]
fn windows_on_screen_can_be_listed() {
    assert!(on_screen().iter().all(|w| !w.minimized && !w.maximized));
    let system = System::default();
    let windows = system.list().unwrap();
    assert!(windows.iter().all(|w| !w.maximized));
    assert!(system.front().is_none_or(|w| !w.minimized));
}

#[test]
fn nothing_is_moved_when_there_is_no_such_window() {
    let bounds = Bounds::new(0, 0, 400, 300);
    let system = System::default();
    for id in [0, u64::MAX] {
        assert_eq!(system.place(id, bounds).unwrap_err().code, Code::Gone);
    }
}

#[test]
fn concurrent_places_for_one_pid_restore_screen_reader_flag_only_after_the_last() {
    let book = PlainBook::default();
    let enhanced = RefCell::new(true);
    let toggle = || {
        let was = *enhanced.borrow();
        if was {
            *enhanced.borrow_mut() = false;
        }
        was
    };
    book.acquire(42, toggle);
    assert!(!*enhanced.borrow());
    book.acquire(42, || panic!("second concurrent place should share the active guard"));
    book.release(42, || *enhanced.borrow_mut() = true);
    assert!(!*enhanced.borrow());
    book.release(42, || *enhanced.borrow_mut() = true);
    assert!(*enhanced.borrow());

    let untouched = RefCell::new(false);
    book.acquire(99, || false);
    book.acquire(99, || panic!("already tracked"));
    book.release(99, || *untouched.borrow_mut() = true);
    book.release(99, || *untouched.borrow_mut() = true);
    assert!(!*untouched.borrow());
}

#[test]
fn a_position_goes_into_the_shape_the_system_wants_and_back() {
    let pair = [-800f64, 40.0];
    let mut back = [0f64; 2];
    for kind in [super::POINT, super::SIZE] {
        let value = unsafe { super::AXValueCreate(kind, pair.as_ptr().cast()) };
        let value = unsafe { CFRetained::from_raw(std::ptr::NonNull::new(value).unwrap()) };
        let read = unsafe { super::AXValueGetValue(&*value, kind, back.as_mut_ptr().cast()) };
        assert!(read != 0 && back == pair);
    }
}
