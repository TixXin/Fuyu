use app_kit::image_annotate::{Letters, Mask, compose};
use fuyu_system_capture::screen::Display;

use super::*;

struct Unwritten;

impl Letters for Unwritten {
    fn mask(&self, _: &str, _: f32) -> Option<Mask> {
        None
    }
}

fn frozen(mut picture: Grab, paint: impl Fn(usize) -> [u8; 4]) -> Frozen {
    for (at, dot) in picture.rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        *dot = paint(at);
    }
    let bounds = Area { x: 0, y: 0, width: picture.width as i32 / 2, height: picture.height as i32 / 2 };
    let display = Display { id: "1".into(), bounds, work_area: bounds, scale: 2.0, primary: true };
    Frozen { screen: 1, display, picture, windows: Vec::new(), chosen: Some(Area { x: 0, y: 0, width: bounds.width * 2, height: bounds.height * 2 }) }
}

fn picked(shown: &CoverScreen, marks: Vec<Mark>) -> Picked {
    let shot = &shown.shot;
    let area = shot.chosen.expect("a chosen area");
    let picture = compose(&shot.picture, &marks, area, area, &Unwritten).expect("a picture");
    Picked { screen: shot.id, area, window: None, marks, picture }
}

#[test]
fn a_frozen_screen_comes_back_from_the_cover_dot_for_dot() {
    let paint = |at: usize| [(at % 251) as u8, (at % 13) as u8, (at % 7) as u8, if at.is_multiple_of(5) { 128 } else { 255 }];
    let solid = |at: usize| [(at % 251) as u8, (at % 13) as u8, (at % 7) as u8, 255];
    let shown = cover(frozen(Grab::blank(600, 500), solid), &[], None, false).unwrap();
    let back = selection(None, &picked(&shown, Vec::new())).picture;
    assert_eq!((back.width, back.height), (600, 500));
    assert!(back.rgba.as_chunks::<4>().0.iter().enumerate().all(|(at, dot)| *dot == solid(at)));

    let shown = cover(frozen(Grab::blank(600, 500), paint), &[], None, false).unwrap();
    let back = selection(None, &picked(&shown, Vec::new())).picture;
    for (at, dot) in back.rgba.as_chunks::<4>().0.iter().enumerate() {
        let wanted = paint(at);
        assert!(dot.iter().zip(wanted).all(|(found, wanted)| found.abs_diff(wanted) <= 1), "{at}: {dot:?} {wanted:?}");
    }
}

#[cfg(target_os = "macos")]
fn footprint() -> i64 {
    let mut usage = std::mem::MaybeUninit::<libc::rusage_info_v4>::zeroed();
    let pid = i32::try_from(std::process::id()).unwrap();
    let status = unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V4, usage.as_mut_ptr().cast()) };
    assert_eq!(status, 0);
    unsafe { usage.assume_init() }.ri_phys_footprint as i64
}

#[cfg(target_os = "macos")]
#[test]
fn two_screens_picked_whole_leave_no_picture_behind() {
    const SCREENS: [(u32, u32); 2] = [(6016, 3384), (2560, 1440)];
    const MB: i64 = 1 << 20;
    let whole: i64 = SCREENS.iter().map(|(width, height)| i64::from(width * height * 4)).sum();
    let line = || Mark::redaction(Span { x: 10.0, y: 10.0, width: 400.0, height: 300.0 });
    let before = footprint();
    for round in 1..=4 {
        let shown: Vec<CoverScreen> = SCREENS.iter().filter_map(|(width, height)| cover(frozen(Grab::blank(*width, *height), |_| [9, 8, 7, 255]), &[], None, false)).collect();
        let open = footprint() - before;
        let event = CoversEvent::Picked(PickEvent::Done(Box::new(picked(&shown[0], vec![line()]))));
        let told = event.clone();
        let Heard::Picked(chosen) = heard_of(&told) else { panic!("not picked") };
        let most = footprint() - before;
        assert_eq!(chosen.picture.rgba.len(), 6016 * 3384 * 4);
        drop((event, told, chosen));
        let still = footprint() - before;
        drop(shown);
        let left = footprint() - before;
        println!("round {round}: {} MB open, {} MB with a pick, {} MB after it, {} MB closed", open / MB, most / MB, still / MB, left / MB);
        assert!(open > whole / 2, "{open} bytes were never there");
        assert!(left < whole / 2, "{left} of {whole} bytes are still there");
    }
}
