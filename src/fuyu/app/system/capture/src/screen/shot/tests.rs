use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use app_system_base::{
    Code,
    blob::Blobs,
    place::Places,
    test_dir::TestDir,
    trace::What,
    trace::{Trace, Tracer},
};
use fuyu_system_capture::screen::Display;

use super::*;
use crate::screen::tests::Fake as FakeMonitors;

#[derive(Default)]
pub struct State {
    pub windows: Vec<(String, Rect)>,
    pub parts: Vec<Rect>,
    pub without_parts: Vec<String>,
    pub asked: Vec<String>,
    pub broken: bool,
}

#[derive(Default, Clone)]
pub struct FakeCamera(Arc<Mutex<State>>);

impl FakeCamera {
    pub fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn take(&self, what: String, area: Rect) -> Result<Picture> {
        let mut state = self.state();
        state.asked.push(what);
        if state.broken {
            return Err(Error::failed("the screen is locked"));
        }
        let dots = (area.width * area.height) as usize;
        Ok(Picture {
            width: area.width as u32,
            height: area.height as u32,
            rgba: [10u8, 20, 30, 255].repeat(dots).into(),
        })
    }
}

impl Camera for FakeCamera {
    fn region(&self, area: Rect) -> Result<Picture> {
        self.take(format!("region {} {}", area.x, area.y), area)
    }

    fn display(&self, display: &Display) -> Result<Picture> {
        self.take(format!("display {}", display.id), display.bounds)
    }

    fn window(&self, window: &str) -> Result<(Rect, Picture)> {
        let found = self
            .state()
            .windows
            .iter()
            .find(|one| one.0 == window)
            .map(|one| one.1);
        let area = found.ok_or_else(|| Error::gone("the window is closed"))?;
        Ok((area, self.take(format!("window {window}"), area)?))
    }

    fn windows(&self) -> Result<Vec<(String, Rect)>> {
        let state = self.state();
        if state.broken {
            return Err(Error::failed("no desktop"));
        }
        Ok(state.windows.clone())
    }

    fn parts(&self, window: &str, _limit: usize) -> Vec<Rect> {
        let mut state = self.state();
        state.asked.push(format!("parts {window}"));
        state.parts.clone()
    }

    fn has_parts(&self, window: &str) -> bool {
        !self.state().without_parts.iter().any(|one| one == window)
    }
}

fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

struct Rig {
    screens: Screens,
    camera: FakeCamera,
    blobs: Blobs,
    traces: Arc<Mutex<Vec<Trace>>>,
    dir: TestDir,
}

fn rig(kept: bool) -> Rig {
    let monitors = FakeMonitors::default();
    monitors.set_displays(vec![
        Display {
            id: "left".into(),
            bounds: rect(-8, 0, 8, 6),
            work_area: rect(-8, 0, 8, 5),
            scale: 1.0,
            primary: false,
        },
        Display {
            id: "main".into(),
            bounds: rect(0, 0, 10, 8),
            work_area: rect(0, 0, 10, 7),
            scale: 1.5,
            primary: true,
        },
    ]);
    let camera = FakeCamera::default();
    camera.state().windows = vec![("7".into(), rect(1, 1, 4, 3))];
    let dir = TestDir::new("shot");
    let traces = Arc::new(Mutex::new(Vec::new()));
    let heard = Arc::clone(&traces);
    let trace: Tracer = Arc::new(move |trace| {
        heard
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(trace)
    });
    let data = dir.join("data");
    let places = Places::new(Arc::new(move |_| data.clone()), Arc::clone(&trace));
    let blobs = Blobs::new(dir.join("held"), places);
    let screens =
        Screens::new(Arc::new(monitors), Arc::new(camera.clone())).traced(Arc::clone(&trace));
    let screens = if kept {
        screens.keeping(blobs.clone())
    } else {
        screens
    };
    Rig {
        screens,
        camera,
        blobs,
        traces,
        dir,
    }
}

impl Rig {
    fn to(&self, name: &str) -> String {
        to_slash(&self.dir.join(name))
    }

    fn shoot(&self, source: Source, to: Option<String>) -> Result<Captured> {
        self.screens.capture("@a/b", Capture { source, to })
    }

    fn files(&self) -> usize {
        std::fs::read_dir(self.dir.path()).unwrap().count()
    }
}

fn read(png: &[u8]) -> (u32, u32, Vec<u8>) {
    let picture = image::load_from_memory(png).expect("a png").to_rgba8();
    let (width, height) = picture.dimensions();
    (width, height, picture.into_raw())
}

fn sources() -> [(Source, Rect); 3] {
    [
        (Source::Display("left".into()), rect(-8, 0, 8, 6)),
        (Source::Region(rect(-2, 1, 4, 3)), rect(-2, 1, 4, 3)),
        (Source::Window("7".into()), rect(1, 1, 4, 3)),
    ]
}

#[test]
fn a_display_a_region_and_a_window_become_blobs_the_plugin_owns() {
    let rig = rig(true);
    for (source, area) in sources() {
        let taken = rig.shoot(source, None).unwrap();
        assert_eq!((taken.area, taken.path), (area, None));
        let png = rig.blobs.bytes("@a/b", taken.blob.unwrap()).unwrap();
        let (width, height, rgba) = read(&png);
        assert_eq!((width, height), (area.width as u32, area.height as u32));
        assert_eq!(rgba[..4], [10, 20, 30, 255]);
        assert!(rig.blobs.bytes("@c/d", taken.blob.unwrap()).is_err());
    }
    assert_eq!(
        rig.camera.state().asked,
        ["display left", "region -2 1", "window 7"]
    );
    assert!(rig.traces.lock().unwrap().is_empty());
}

#[test]
fn a_picture_can_also_be_saved_and_a_file_outside_is_noted() {
    for kept in [true, false] {
        let rig = rig(kept);
        let to = rig.to("图 a.png");
        let taken = rig
            .shoot(Source::Display("main".into()), Some(to.clone()))
            .unwrap();
        assert_eq!(taken.blob.is_some(), kept);
        assert_eq!(
            taken
                .path
                .as_deref()
                .map(|path| path.ends_with("/图 a.png")),
            Some(true)
        );
        assert_eq!(
            read(&std::fs::read(rig.dir.join("图 a.png")).unwrap()).0,
            10
        );
        let traces = rig.traces.lock().unwrap();
        assert_eq!(traces.len(), 1);
        assert_eq!(
            (traces[0].plugin.as_str(), traces[0].what),
            ("@a/b", What::OutsideFile)
        );
        assert!(traces[0].detail.starts_with("write ") && traces[0].detail.ends_with("/图 a.png"));
    }
}

#[test]
fn a_bad_request_takes_no_picture_and_writes_nothing() {
    let rig = rig(false);
    let whole = || Source::Display("main".into());
    let nowhere = rig.shoot(whole(), None);
    assert_eq!(nowhere.unwrap_err().code, Code::Unsupported);
    let folder = to_slash(rig.dir.path());
    for (to, code) in [
        ("a.png".to_owned(), Code::Invalid),
        (folder, Code::Invalid),
        (rig.to("no/a.png"), Code::NotFound),
    ] {
        let error = rig.shoot(whole(), Some(to.clone())).unwrap_err();
        assert_eq!(error.code, code, "{to}");
    }
    let refused = [
        (Source::Display("gone".into()), Code::NotFound),
        (Source::Window("8".into()), Code::Gone),
        (Source::Region(rect(0, 0, 0, 5)), Code::Invalid),
        (Source::Region(rect(0, 0, 9000, 9000)), Code::Invalid),
        (Source::Region(rect(0, 0, 40_000, 1)), Code::Invalid),
        (Source::Region(rect(100, 100, 5, 5)), Code::NotFound),
    ];
    for (source, code) in refused {
        let error = rig
            .shoot(source.clone(), Some(rig.to("a.png")))
            .unwrap_err();
        assert_eq!(error.code, code, "{source:?}");
    }
    assert!(rig.camera.state().asked.is_empty());
    assert!(rig.traces.lock().unwrap().is_empty());
    assert_eq!(rig.files(), 0);
}

#[test]
fn a_failed_capture_keeps_the_file_that_was_there_and_holds_nothing() {
    let rig = rig(true);
    std::fs::write(rig.dir.join("a.png"), b"old").unwrap();
    rig.camera.state().broken = true;
    let to = Some(rig.to("a.png"));
    let error = rig.shoot(Source::Display("main".into()), to);
    assert_eq!(error.unwrap_err().code, Code::Failed);
    assert_eq!(std::fs::read(rig.dir.join("a.png")).unwrap(), b"old");
    rig.camera.state().broken = false;
    let nowhere = rig.shoot(Source::Display("main".into()), Some(rig.to("no/a.png")));
    assert!(nowhere.is_err());
    let next = rig
        .shoot(Source::Display("main".into()), None)
        .unwrap()
        .blob
        .unwrap();
    assert!(rig.blobs.size("@a/b", next - 1).is_err());
}

#[test]
fn a_pixel_is_read_from_the_screen_and_not_from_outside_it() {
    let rig = rig(false);
    let color = rig.screens.pixel(Point { x: -1, y: 0 });
    assert_eq!(
        color,
        Ok(Color {
            r: 10,
            g: 20,
            b: 30
        })
    );
    let outside = rig.screens.pixel(Point { x: 10, y: 0 });
    assert_eq!(outside.unwrap_err().code, Code::NotFound);
    rig.camera.state().broken = true;
    let locked = rig.screens.pixel(Point { x: 0, y: 0 });
    assert_eq!(locked.unwrap_err().code, Code::Failed);
}

#[test]
fn controls_are_read_only_when_asked_and_only_for_the_front_windows() {
    let rig = rig(false);
    let many: Vec<_> = (0..10)
        .map(|n| (n.to_string(), rect(0, 0, 10, 10)))
        .collect();
    rig.camera.state().windows = many;
    rig.camera.state().parts = vec![rect(5, 5, 20, 2), rect(30, 30, 2, 2)];
    let plain = rig
        .screens
        .targets(ReadTargets { controls: false })
        .unwrap();
    assert_eq!(plain.windows.len(), 10);
    assert!(plain.windows.iter().all(|target| target.parts.is_empty()));
    assert!(rig.camera.state().asked.is_empty());
    let full = rig.screens.targets(ReadTargets { controls: true }).unwrap();
    assert_eq!(full.windows[0].parts, [rect(5, 5, 5, 2)]);
    assert!(full.windows[8].parts.is_empty());
    assert_eq!(rig.camera.state().asked.len(), WINDOWS_WITH_CONTROLS);
    rig.camera.state().broken = true;
    let none = rig.screens.targets(ReadTargets::default());
    assert_eq!(none.unwrap_err().code, Code::Failed);
}

#[test]
fn a_window_whose_controls_cannot_be_read_takes_no_place_from_the_others() {
    let rig = rig(false);
    let many: Vec<_> = (0..12)
        .map(|n| (n.to_string(), rect(0, 0, 10, 10)))
        .collect();
    let mut state = rig.camera.state();
    state.windows = many;
    state.parts = vec![rect(1, 1, 2, 2)];
    state.without_parts = vec!["0".into(), "1".into(), "4".into()];
    drop(state);
    let read = rig.screens.targets(ReadTargets { controls: true }).unwrap();
    let with_parts: Vec<_> = read
        .windows
        .iter()
        .filter(|target| !target.parts.is_empty())
        .map(|target| target.window.as_str())
        .collect();
    assert_eq!(with_parts, ["2", "3", "5", "6", "7", "8", "9", "10"]);
    assert_eq!(rig.camera.state().asked.len(), WINDOWS_WITH_CONTROLS);
}

#[test]
fn rectangles_share_only_what_both_cover() {
    assert_eq!(
        overlap(rect(0, 0, 4, 4), rect(2, -2, 4, 4)),
        Some(rect(2, 0, 2, 2))
    );
    assert_eq!(overlap(rect(0, 0, 4, 4), rect(4, 0, 4, 4)), None);
    let huge = rect(i32::MAX - 1, 0, i32::MAX, 1);
    assert_eq!(overlap(huge, huge), Some(huge));
}
