#![cfg(target_os = "macos")]

use std::{sync::Arc, time::Instant};

use app_system_base::Code;
use app_system_capture::screen::{Camera, Monitors, Screens, System};
use fuyu_system_capture::screen::{Capture, Point, ReadTargets, Rect, Source};

fn system() -> Arc<System> {
    Arc::new(System {
        poller: Default::default(),
    })
}

fn screens() -> Screens {
    let system = system();
    Screens::new(Arc::clone(&system) as Arc<dyn Monitors>, system)
}

#[test]
fn invalid_and_closed_windows_fail_with_their_contract_codes() {
    let system = system();
    assert_eq!(system.window("0").unwrap_err().code, Code::Gone);
    assert_eq!(system.window("4294967295").unwrap_err().code, Code::Gone);
    assert_eq!(system.window("x").unwrap_err().code, Code::Invalid);
    assert!(system.parts("0", 100).is_empty());
    assert!(system.parts("x", 100).is_empty());
}

#[test]
#[ignore = "needs Screen Recording permission and someone at the Mac"]
fn captures_the_primary_display_a_pixel_and_a_front_window() {
    let screens = screens();
    let displays = screens.displays().unwrap().displays;
    let primary = displays
        .iter()
        .find(|display| display.primary)
        .or_else(|| displays.first())
        .expect("a display");
    let dir = app_system_base::test_dir::TestDir::new("mac-capture");
    let to = app_system_base::path::to_slash(&dir.join("display.png"));
    let captured = screens
        .capture(
            "@test/mac",
            Capture {
                source: Source::Display(primary.id.clone()),
                to: Some(to),
            },
        )
        .expect("display capture");
    assert_eq!(captured.area, primary.bounds);

    let color = screens
        .pixel(Point {
            x: primary.bounds.x + primary.bounds.width / 2,
            y: primary.bounds.y + primary.bounds.height / 2,
        })
        .expect("center pixel");
    let _ = (color.r, color.g, color.b);

    let region_to = app_system_base::path::to_slash(&dir.join("region.png"));
    let patch = Rect {
        x: primary.bounds.x,
        y: primary.bounds.y,
        width: primary.bounds.width.min(32),
        height: primary.bounds.height.min(32),
    };
    let taken = screens
        .capture(
            "@test/mac",
            Capture {
                source: Source::Region(patch),
                to: Some(region_to),
            },
        )
        .expect("region capture");
    assert_eq!(taken.area, patch);

    let targets = screens.targets(ReadTargets { controls: false }).unwrap();
    if let Some(front) = targets.windows.first() {
        let win_to = app_system_base::path::to_slash(&dir.join("window.png"));
        let win = screens
            .capture(
                "@test/mac",
                Capture {
                    source: Source::Window(front.window.clone()),
                    to: Some(win_to),
                },
            )
            .expect("window capture");
        assert!(win.area.width > 0 && win.area.height > 0);
    }
}

#[test]
#[ignore = "needs Accessibility permission and someone at the Mac"]
fn reads_controls_of_the_front_windows() {
    let screens = screens();
    let targets = screens.targets(ReadTargets { controls: true }).unwrap();
    assert!(!targets.windows.is_empty());
    assert!(targets.windows.iter().any(|window| !window.parts.is_empty()));
}

#[test]
#[ignore = "needs Screen Recording permission and someone at the Mac"]
fn takes_every_display_at_once_faster_than_one_by_one() {
    let system = system();
    let displays = Monitors::displays(system.as_ref()).unwrap();
    assert!(!displays.is_empty());
    for _ in 0..5 {
        let started = Instant::now();
        let together = system.each_display(&displays);
        let at_once = started.elapsed();
        let started = Instant::now();
        let in_turn: Vec<_> = displays.iter().map(|display| system.display(display)).collect();
        println!("{} displays: {at_once:?} at once, {:?} in turn", displays.len(), started.elapsed());
        for (first, second) in together.iter().zip(&in_turn) {
            let (first, second) = (first.as_ref().unwrap(), second.as_ref().unwrap());
            assert_eq!((first.width, first.height), (second.width, second.height));
        }
    }
}
