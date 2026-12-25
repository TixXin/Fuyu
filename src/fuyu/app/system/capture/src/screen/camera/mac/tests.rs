use std::{
    ffi::{c_char, c_void},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use app_system_base::Code;
use block2::{RcBlock, StackBlock};
use fuyu_system_capture::screen::{Display, Rect};

use super::*;
use crate::screen::mac::CGRect;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithCString(allocator: Ref, text: *const c_char, encoding: u32) -> Ref;
}

unsafe extern "C" {
    fn dispatch_get_global_queue(identifier: isize, flags: usize) -> *const c_void;
    fn dispatch_async(queue: *const c_void, block: *const c_void);
}

fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

fn cg(x: f64, y: f64, width: f64, height: f64) -> CGRect {
    CGRect {
        x,
        y,
        width,
        height,
    }
}

fn display(id: u32, bounds: Rect, scale: f32) -> Display {
    Display {
        id: id.to_string(),
        bounds,
        work_area: bounds,
        scale,
        primary: id == 1,
    }
}

fn solid(width: u32, height: u32, pixel: [u8; 4]) -> Picture {
    Picture {
        width,
        height,
        rgba: pixel.repeat((width * height) as usize),
    }
}

#[test]
fn single_pixel_plan_expands_sample_inside_display_and_crops_exact_corner() {
    let displays = [display(1, rect(0, 0, 1920, 1080), 1.0)];
    let plan = compose::plan_region(rect(1919, 1079, 1, 1), &displays).unwrap();
    assert_eq!((plan.width, plan.height), (1, 1));
    assert_eq!(plan.slices.len(), 1);
    let slice = &plan.slices[0];
    assert_eq!(slice.sample_rect, rect(1918, 1078, 2, 2));
    assert_eq!(slice.sample_pixels, (2, 2));
    assert_eq!(slice.crop_offset, (1, 1));
    assert_eq!(slice.target_pixels, (1, 1));

    let sampled = Picture {
        width: 2,
        height: 2,
        rgba: vec![
            1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, 11, 22, 33, 255,
        ],
    };
    let cut = compose::crop_slice(slice, sampled).unwrap();
    assert_eq!((cut.width, cut.height), (1, 1));
    assert_eq!(cut.rgba, [11, 22, 33, 255]);
}

#[test]
fn cross_display_mixed_scale_region_composites_at_highest_scale_with_black_outside() {
    let displays = [
        display(1, rect(0, 0, 1440, 900), 2.0),
        display(2, rect(1440, 0, 1920, 1080), 1.0),
    ];
    let asked = rect(1438, -1, 4, 3);
    let plan = compose::plan_region(asked, &displays).unwrap();
    assert_eq!((plan.width, plan.height, plan.scale), (8, 6, 2.0));
    assert!(!plan.single_whole);
    assert_eq!(plan.slices.len(), 2);
    assert_eq!(plan.slices[0].canvas_pos, (0, 2));
    assert_eq!(plan.slices[0].target_pixels, (4, 4));
    assert_eq!(plan.slices[1].canvas_pos, (4, 2));
    assert_eq!(plan.slices[1].target_pixels, (4, 4));

    let patches = vec![
        (plan.slices[0].canvas_pos, solid(4, 4, [200, 10, 20, 255])),
        (plan.slices[1].canvas_pos, solid(4, 4, [10, 200, 20, 255])),
    ];
    let out = compose::finish_region(&plan, patches).unwrap();
    assert_eq!((out.width, out.height), (8, 6));
    assert_eq!(&out.rgba[0..4], &[0, 0, 0, 255]);
    let left_on_screen = (2 * 8 + 1) * 4;
    let right_on_screen = (2 * 8 + 5) * 4;
    assert_eq!(&out.rgba[left_on_screen..left_on_screen + 4], &[200, 10, 20, 255]);
    assert_eq!(&out.rgba[right_on_screen..right_on_screen + 4], &[10, 200, 20, 255]);
}

#[test]
fn retina_regions_exceeding_physical_pixel_limits_are_refused() {
    let displays = [display(1, rect(0, 0, 30_000, 30_000), 2.0)];
    let too_wide = compose::plan_region(rect(0, 0, 20_000, 10), &displays);
    assert_eq!(too_wide.unwrap_err().code, Code::Invalid);
    let outside = compose::plan_region(rect(-500, -500, 10, 10), &displays);
    assert_eq!(outside.unwrap_err().code, Code::NotFound);
}

#[test]
fn unpremultiply_restores_straight_rgba_and_make_opaque_fills_alpha() {
    let mut rgba = vec![128, 64, 32, 128, 9, 8, 7, 0, 10, 20, 30, 255];
    compose::unpremultiply_rgba(&mut rgba);
    assert_eq!(&rgba[0..4], &[255, 128, 64, 128]);
    assert_eq!(&rgba[4..8], &[0, 0, 0, 0]);
    assert_eq!(&rgba[8..12], &[10, 20, 30, 255]);

    compose::make_opaque(&mut rgba);
    assert_eq!(rgba[3], 255);
    assert_eq!(rgba[7], 255);
    assert_eq!(rgba[11], 255);
}

#[test]
fn copied_block_runs_after_stack_frame_ends_and_releases_captured_state() {
    let calls = Arc::new(AtomicUsize::new(0));
    let tracked = Arc::new(());
    let copied = {
        let seen = Arc::clone(&calls);
        let held = Arc::clone(&tracked);
        let stack = StackBlock::new(move |a: sck::Id, b: sck::Id| {
            let _ = &held;
            seen.fetch_add(a.addr() + b.addr(), Ordering::SeqCst);
        });
        assert_eq!(Arc::strong_count(&tracked), 2);
        stack.copy()
    };
    assert_eq!(Arc::strong_count(&tracked), 2);
    copied.call((
        std::ptr::without_provenance_mut(3),
        std::ptr::without_provenance_mut(4),
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 7);
    drop(copied);
    assert_eq!(Arc::strong_count(&tracked), 1);
}

#[test]
fn gcd_copies_blocks_to_concurrent_worker_threads_and_once_block_delivers_once() {
    let caller_tid = unsafe { libc::pthread_self() };
    let queue = unsafe { dispatch_get_global_queue(0, 0) };
    assert!(!queue.is_null());

    let active = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let (thread_tx, thread_rx) = mpsc::channel();
    for _ in 0..2 {
        let active = Arc::clone(&active);
        let peak = Arc::clone(&peak);
        let tx = thread_tx.clone();
        let job = RcBlock::new(move || {
            let now = active.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(now, Ordering::SeqCst);
            let until = Instant::now() + Duration::from_millis(500);
            while active.load(Ordering::SeqCst) < 2 && Instant::now() < until {
                thread::sleep(Duration::from_millis(2));
            }
            let tid = unsafe { libc::pthread_self() };
            let on_main = unsafe { libc::pthread_main_np() } != 0;
            active.fetch_sub(1, Ordering::SeqCst);
            let _ = tx.send((tid, on_main));
        });
        unsafe { dispatch_async(queue, RcBlock::as_ptr(&job).cast()) };
    }
    drop(thread_tx);
    let first = thread_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let second = thread_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(!first.1 && !second.1);
    assert_ne!(first.0, caller_tid);
    assert_ne!(second.0, caller_tid);
    assert_ne!(first.0, second.0);
    assert_eq!(peak.load(Ordering::SeqCst), 2);

    let tracked = Arc::new(());
    let runs = Arc::new(AtomicUsize::new(0));
    let receiver = {
        let held = Arc::clone(&tracked);
        let counted = Arc::clone(&runs);
        let (once, receiver) = sck::once_block(move |a: sck::Id, b: sck::Id| {
            let _ = &held;
            counted.fetch_add(1, Ordering::SeqCst);
            a.addr() + b.addr()
        });
        for _ in 0..4 {
            let shared = once.clone();
            let runner = RcBlock::new(move || {
                shared.call((
                    std::ptr::without_provenance_mut(10),
                    std::ptr::without_provenance_mut(25),
                ));
            });
            unsafe { dispatch_async(queue, RcBlock::as_ptr(&runner).cast()) };
        }
        receiver
    };
    assert_eq!(receiver.recv_timeout(Duration::from_secs(5)), Ok(35));
    assert_eq!(receiver.recv(), Err(mpsc::RecvError));
    assert_eq!(runs.load(Ordering::SeqCst), 1);

    let deadline = Instant::now() + Duration::from_secs(5);
    while Arc::strong_count(&tracked) > 1 && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(Arc::strong_count(&tracked), 1);
}

#[test]
fn control_filtering_skips_offscreen_and_window_sized_frames_and_guards_ax_value_types() {
    let window = cg(100.0, 50.0, 800.0, 600.0);
    assert!(controls::same_area(window, cg(101.0, 49.0, 801.5, 600.0)));
    assert!(!controls::same_area(window, cg(100.0, 50.0, 790.0, 600.0)));
    assert_eq!(
        controls::filter_control(cg(120.0, 80.0, 60.0, 24.0), window),
        Some(Some(rect(120, 80, 60, 24)))
    );
    assert_eq!(
        controls::filter_control(cg(101.0, 50.0, 800.0, 600.0), window),
        Some(None)
    );
    assert_eq!(
        controls::filter_control(cg(120.0, 80.0, 2.0, 2.0), window),
        Some(None)
    );
    assert_eq!(
        controls::filter_control(cg(1000.0, 50.0, 40.0, 20.0), window),
        None
    );

    let text = Owned(unsafe {
        CFStringCreateWithCString(std::ptr::null(), c"not-ax-value".as_ptr(), 0x0800_0100)
    });
    assert!(!controls::is_ax_value(text.0));
    assert!(!controls::is_ax_value(std::ptr::null()));
}

#[test]
fn invalid_and_missing_window_ids_return_contract_errors_without_prompting() {
    let system = System {
        poller: Default::default(),
    };
    assert_eq!(system.window("x").unwrap_err().code, Code::Invalid);
    assert_eq!(system.window("-1").unwrap_err().code, Code::Invalid);
    assert_eq!(system.window("0").unwrap_err().code, Code::Gone);
    assert_eq!(system.window("4294967295").unwrap_err().code, Code::Gone);
    let listed = system.windows().unwrap();
    for (id, bounds) in listed {
        assert!(id.parse::<u32>().is_ok_and(|value| value > 0));
        assert!(bounds.width >= 8 && bounds.height >= 8);
    }
}
