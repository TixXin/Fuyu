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
    fn CFDictionaryCreate(
        allocator: Ref,
        keys: *const Ref,
        values: *const Ref,
        count: isize,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> Ref;
    fn CFDataCreate(allocator: Ref, bytes: *const u8, length: isize) -> Ref;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGBitmapContextCreateImage(context: Ref) -> Ref;
    static kCGColorSpaceDisplayP3: Ref;
    fn CGDataProviderCreateWithCFData(data: Ref) -> Ref;
    fn CGImageCreate(
        width: usize,
        height: usize,
        bits: usize,
        dot: usize,
        row: usize,
        space: Ref,
        info: u32,
        provider: Ref,
        decode: Ref,
        smooth: bool,
        intent: i32,
    ) -> Ref;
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
        rgba: pixel.repeat((width * height) as usize).into(),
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
    assert_eq!(slice.native_pixels, (2, 2));
    assert_eq!(slice.native_crop_offset, (1, 1));
    assert_eq!(slice.native_crop_pixels, (1, 1));
    assert_eq!(slice.target_pixels, (1, 1));

    let sampled = Picture {
        width: 2,
        height: 2,
        rgba: vec![
            1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, 11, 22, 33, 255,
        ]
        .into(),
    };
    let cut = compose::finish_slice(slice, sampled).unwrap();
    assert_eq!((cut.width, cut.height), (1, 1));
    assert_eq!(cut.rgba, [11, 22, 33, 255]);

    let retina = [display(1, rect(0, 0, 1440, 900), 2.0)];
    let retina_plan = compose::plan_region(rect(1439, 899, 1, 1), &retina).unwrap();
    assert_eq!((retina_plan.width, retina_plan.height), (2, 2));
    let rslice = &retina_plan.slices[0];
    assert_eq!(rslice.sample_rect, rect(1438, 898, 2, 2));
    assert_eq!(rslice.native_pixels, (4, 4));
    assert_eq!(rslice.native_crop_offset, (2, 2));
    assert_eq!(rslice.native_crop_pixels, (2, 2));
    assert_eq!(rslice.target_pixels, (2, 2));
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
    assert_eq!(plan.slices[0].native_pixels, (4, 4));
    assert_eq!(plan.slices[0].target_pixels, (4, 4));
    assert_eq!(plan.slices[1].canvas_pos, (4, 2));
    assert_eq!(plan.slices[1].native_pixels, (2, 2));
    assert_eq!(plan.slices[1].native_crop_pixels, (2, 2));
    assert_eq!(plan.slices[1].target_pixels, (4, 4));

    let left_cut = compose::finish_slice(&plan.slices[0], solid(4, 4, [200, 10, 20, 255])).unwrap();
    let right_cut =
        compose::finish_slice(&plan.slices[1], solid(2, 2, [10, 200, 20, 255])).unwrap();
    assert_eq!((right_cut.width, right_cut.height), (4, 4));

    let patches = vec![
        (plan.slices[0].canvas_pos, left_cut),
        (plan.slices[1].canvas_pos, right_cut),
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
fn mixed_scale_one_point_edge_crops_native_before_scaling_without_neighbor_bleed() {
    let displays = [
        display(1, rect(0, 0, 1440, 900), 2.0),
        display(2, rect(1440, 0, 1920, 1080), 1.0),
    ];
    let plan = compose::plan_region(rect(1439, 100, 2, 1), &displays).unwrap();
    assert_eq!((plan.width, plan.height), (4, 2));
    assert_eq!(plan.slices.len(), 2);
    let right = &plan.slices[1];
    assert_eq!(right.sample_rect, rect(1440, 100, 2, 2));
    assert_eq!(right.native_pixels, (2, 2));
    assert_eq!(right.native_crop_offset, (0, 0));
    assert_eq!(right.native_crop_pixels, (1, 1));
    assert_eq!(right.target_pixels, (2, 2));

    let sampled = Picture {
        width: 2,
        height: 2,
        rgba: vec![
            255, 0, 0, 255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255,
        ]
        .into(),
    };
    let scaled = compose::finish_slice(right, sampled).unwrap();
    assert_eq!((scaled.width, scaled.height), (2, 2));
    assert_eq!(scaled.rgba, [255, 0, 0, 255].repeat(4));
}

#[test]
fn fractional_scale_multi_display_tiles_edge_to_edge_without_seams() {
    let displays = [
        display(1, rect(0, 0, 1, 10), 1.4),
        display(2, rect(1, 0, 1, 10), 1.4),
        display(3, rect(2, 0, 1, 10), 1.4),
    ];
    let plan = compose::plan_region(rect(0, 0, 3, 2), &displays).unwrap();
    assert_eq!(plan.width, 4);
    assert_eq!(plan.slices.len(), 3);
    assert_eq!(plan.slices[0].canvas_pos.0, 0);
    assert_eq!(
        plan.slices[0].canvas_pos.0 + plan.slices[0].target_pixels.0,
        plan.slices[1].canvas_pos.0
    );
    assert_eq!(
        plan.slices[1].canvas_pos.0 + plan.slices[1].target_pixels.0,
        plan.slices[2].canvas_pos.0
    );
    assert_eq!(
        plan.slices[2].canvas_pos.0 + plan.slices[2].target_pixels.0,
        plan.width
    );

    let weird = [
        display(1, rect(0, 0, 100, 100), f32::NAN),
        display(2, rect(100, 0, 100, 100), f32::INFINITY),
    ];
    let safe_plan = compose::plan_region(rect(50, 10, 100, 20), &weird).unwrap();
    assert_eq!(safe_plan.scale, 1.0);
    assert_eq!((safe_plan.width, safe_plan.height), (100, 20));
}

#[test]
fn window_capture_area_preserves_desktop_origin_from_sc_window_frame() {
    let fallback = rect(300, 200, 800, 600);
    assert_eq!(
        sck::window_capture_area(
            cg(300.0, 200.0, 800.0, 600.0),
            cg(0.0, 0.0, 800.0, 600.0),
            fallback,
        ),
        rect(300, 200, 800, 600)
    );
    assert_eq!(
        sck::window_capture_area(
            cg(-1200.0, 100.0, 640.0, 480.0),
            cg(0.0, 0.0, 640.0, 480.0),
            rect(-1200, 100, 640, 480),
        ),
        rect(-1200, 100, 640, 480)
    );
    assert_eq!(
        sck::window_capture_area(
            cg(0.0, 0.0, 0.0, 0.0),
            cg(0.0, 0.0, 700.0, 500.0),
            fallback,
        ),
        rect(300, 200, 700, 500)
    );
    assert_eq!(
        sck::window_capture_area(
            cg(f64::NAN, 0.0, 800.0, 600.0),
            cg(0.0, 0.0, 0.0, 0.0),
            fallback,
        ),
        fallback
    );
}

#[test]
fn source_rect_clamps_fractional_display_frames_without_negative_origin() {
    let clamped = sck::source_rect_in_display(
        rect(1440, 0, 1920, 1080),
        cg(1440.4, 0.0, 1920.0, 1080.0),
    )
    .unwrap();
    assert_eq!(clamped.x, 0.0);
    assert_eq!(clamped.y, 0.0);
    assert!(clamped.width > 1919.0 && clamped.width <= 1920.0);
    assert_eq!(clamped.height, 1080.0);
    assert_eq!(
        sck::source_rect_in_display(rect(0, 0, 10, 10), cg(100.0, 0.0, 50.0, 50.0)),
        None
    );
    assert_eq!(
        sck::source_rect_in_display(rect(0, 0, 10, 10), cg(0.0, 0.0, f64::NAN, 50.0)),
        None
    );
}

const PREMULTIPLIED_BGRA: u32 = 2 | (2 << 12);
const SKIPPED_BGRA: u32 = 6 | (2 << 12);

fn system_image(space: Ref, info: u32, dots: [[u8; 4]; 4]) -> Owned {
    const ROW: usize = 24;
    let mut bytes = [77u8; ROW * 2];
    for (index, [red, green, blue, alpha]) in dots.into_iter().enumerate() {
        let at = index / 2 * ROW + index % 2 * 4;
        bytes[at..at + 4].copy_from_slice(&[blue, green, red, alpha]);
    }
    let space = Owned(unsafe { CGColorSpaceCreateWithName(space) });
    let length = isize::try_from(bytes.len()).unwrap();
    let data = Owned(unsafe { CFDataCreate(std::ptr::null(), bytes.as_ptr(), length) });
    let provider = Owned(unsafe { CGDataProviderCreateWithCFData(data.0) });
    let image = Owned(unsafe {
        CGImageCreate(2, 2, 8, 32, ROW, space.0, info, provider.0, std::ptr::null(), false, 0)
    });
    assert!(!image.0.is_null());
    image
}

#[test]
fn a_wide_gamut_picture_is_converted_to_srgb() {
    let red = [234, 51, 35, 255];
    let green = [101, 196, 102, 255];
    let dots = [red, green, [0, 0, 0, 255], red];
    let image = system_image(unsafe { kCGColorSpaceDisplayP3 }, PREMULTIPLIED_BGRA, dots);
    assert_eq!(straight::copy(image.0, 2, 2, true), None);
    let picture = draw_cg_image(image.0, None, true).unwrap();
    let wanted = [
        [255, 0, 0, 255],
        [52, 199, 89, 255],
        [0, 0, 0, 255],
        [255, 0, 0, 255],
    ];
    for (found, wanted) in picture.rgba.iter().zip(wanted.as_flattened()) {
        assert!(found.abs_diff(*wanted) <= 1, "{:?}", picture.rgba);
    }
}

#[test]
fn a_picture_that_is_already_srgb_is_copied_without_drawing() {
    let dots = [
        [200, 50, 10, 255],
        [64, 32, 16, 128],
        [0, 0, 0, 0],
        [10, 20, 240, 255],
    ];
    let srgb = unsafe { kCGColorSpaceSRGB };
    let image = system_image(srgb, PREMULTIPLIED_BGRA, dots);
    let clear = [200, 50, 10, 255, 128, 64, 32, 128, 0, 0, 0, 0, 10, 20, 240, 255];
    let solid = [200, 50, 10, 255, 64, 32, 16, 255, 0, 0, 0, 255, 10, 20, 240, 255];
    assert_eq!(straight::copy(image.0, 2, 2, false).as_deref(), Some(&clear[..]));
    assert_eq!(straight::copy(image.0, 2, 2, true).as_deref(), Some(&solid[..]));
    assert_eq!(draw_cg_image(image.0, None, false).unwrap().rgba, clear);
    assert_eq!(draw_cg_image(image.0, None, true).unwrap().rgba, solid);

    let skipped = system_image(srgb, SKIPPED_BGRA, dots);
    assert_eq!(straight::copy(skipped.0, 2, 2, false).as_deref(), Some(&solid[..]));

    let resized = draw_cg_image(image.0, Some((1, 1)), true).unwrap();
    assert_eq!((resized.width, resized.height, resized.rgba.len()), (1, 1, 4));
}

#[test]
fn draw_cg_image_preserves_row_order_handles_alpha_and_guards_size() {
    let mut src: Vec<u8> = vec![
        200, 50, 10, 255, 64, 32, 16, 128, 0, 0, 0, 0, 10, 20, 240, 255,
    ];
    let space = srgb_space();
    assert!(!space.0.is_null());
    let ctx = Owned(unsafe {
        CGBitmapContextCreate(
            src.as_mut_ptr().cast(),
            2,
            2,
            8,
            8,
            space.0,
            RGBA_PREMULTIPLIED_BIG,
        )
    });
    assert!(!ctx.0.is_null());
    let img = Owned(unsafe { CGBitmapContextCreateImage(ctx.0) });
    assert!(!img.0.is_null());

    let alpha_pic = draw_cg_image(img.0, None, false).unwrap();
    assert_eq!((alpha_pic.width, alpha_pic.height), (2, 2));
    assert_eq!(&alpha_pic.rgba[0..4], &[200, 50, 10, 255]);
    assert_eq!(&alpha_pic.rgba[4..8], &[128, 64, 32, 128]);
    assert_eq!(&alpha_pic.rgba[8..12], &[0, 0, 0, 0]);
    assert_eq!(&alpha_pic.rgba[12..16], &[10, 20, 240, 255]);

    let opaque_pic = draw_cg_image(img.0, None, true).unwrap();
    assert_eq!((opaque_pic.width, opaque_pic.height), (2, 2));
    assert_eq!(&opaque_pic.rgba[0..4], &[200, 50, 10, 255]);
    assert_eq!(&opaque_pic.rgba[4..8], &[64, 32, 16, 255]);
    assert_eq!(&opaque_pic.rgba[8..12], &[0, 0, 0, 255]);
    assert_eq!(&opaque_pic.rgba[12..16], &[10, 20, 240, 255]);

    assert_eq!(
        draw_cg_image(img.0, Some((40_000, 10)), true)
            .unwrap_err()
            .code,
        Code::Invalid
    );
    assert_eq!(
        draw_cg_image(std::ptr::null(), None, true)
            .unwrap_err()
            .code,
        Code::Failed
    );
}

#[test]
fn screen_capture_kit_selectors_exist_when_framework_is_present() {
    assert!(sck::selectors_available());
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
    assert_eq!(
        controls::filter_control(cg(-1e15, 80.0, 2e15, 24.0), window),
        Some(Some(rect(100, 80, 800, 24)))
    );
    assert_eq!(
        controls::filter_control(cg(-1e15, -1e15, 2e15, 2e15), window),
        Some(None)
    );
    assert_eq!(
        controls::filter_control(cg(f64::NAN, 80.0, 40.0, 20.0), window),
        None
    );

    let text = Owned(unsafe {
        CFStringCreateWithCString(std::ptr::null(), c"not-ax-value".as_ptr(), 0x0800_0100)
    });
    assert!(!controls::is_ax_value(text.0));
    assert!(!controls::is_ax_value(std::ptr::null()));
    assert!(!controls::is_ax_element(text.0));
    assert!(!controls::is_ax_element(std::ptr::null()));

    let key = Owned(unsafe {
        CFStringCreateWithCString(std::ptr::null(), c"k".as_ptr(), 0x0800_0100)
    });
    let keys = [key.0];
    let values = [text.0];
    let dict = Owned(unsafe {
        CFDictionaryCreate(
            std::ptr::null(),
            keys.as_ptr(),
            values.as_ptr(),
            1,
            &raw const kCFTypeDictionaryKeyCallBacks,
            &raw const kCFTypeDictionaryValueCallBacks,
        )
    });
    assert!(!dict.0.is_null());
    assert_eq!(number_i64(dict.0, key.0), None);
    assert_eq!(number_f64(dict.0, key.0), None);
}

#[test]
fn invalid_and_missing_window_ids_return_contract_errors_without_prompting() {
    let system = System {
        poller: Default::default(),
    };
    assert_eq!(system.window("x").unwrap_err().code, Code::Invalid);
    assert_eq!(system.window("-1").unwrap_err().code, Code::Invalid);
    assert_eq!(system.window("0").unwrap_err().code, Code::Gone);
    assert!(!system.has_parts("-1") && !system.has_parts("0") && !system.has_parts("4294967295"));
    assert_eq!(system.window("4294967295").unwrap_err().code, Code::Gone);
    let listed = system.windows().unwrap();
    for (id, bounds) in listed {
        assert!(id.parse::<u32>().is_ok_and(|value| value > 0));
        assert!(bounds.width >= 8 && bounds.height >= 8);
    }
}

#[test]
fn controls_are_never_read_from_our_own_windows() {
    let own = i32::try_from(std::process::id()).unwrap();
    assert!(!controls::answers_elsewhere(own));
    assert!(!controls::answers_elsewhere(0));
    assert!(!controls::answers_elsewhere(-1));
    assert!(controls::answers_elsewhere(1));
}

#[test]
fn a_missing_permission_is_asked_for_once_and_later_attempts_open_the_settings() {
    let mut asking = permission::Asking::default();
    let first = Instant::now();
    let after = |millis: u64| first + Duration::from_millis(millis);
    assert_eq!(asking.refused(first), permission::Step::Ask);
    assert_eq!(asking.refused(after(5)), permission::Step::Nothing);
    assert_eq!(asking.refused(after(1900)), permission::Step::Nothing);
    assert_eq!(asking.refused(after(5000)), permission::Step::OpenSettings);
    assert_eq!(asking.refused(after(5010)), permission::Step::Nothing);
    assert_eq!(asking.refused(after(9000)), permission::Step::OpenSettings);
}

#[test]
fn a_silent_capture_service_is_waited_for_once_and_then_left_alone_for_a_moment() {
    let patience = Patience::new();
    let started = Instant::now();
    let deadline = started + Duration::from_secs(4);
    assert_eq!(patience.begin(started), Ok(deadline));

    let (refusing, refused) = mpsc::channel::<Option<u32>>();
    refusing.send(None).unwrap();
    assert!(matches!(patience.wait(&refused, deadline), Err(Missed::Failed(_))));
    let (answering, answered) = mpsc::channel();
    answering.send(Some(7)).unwrap();
    assert_eq!(patience.wait(&answered, started), Ok(7));
    assert!(patience.begin(Instant::now()).is_ok());

    let (_silent, silence) = mpsc::channel::<Option<u32>>();
    let asked = Instant::now();
    let deadline = asked + Duration::from_millis(60);
    assert_eq!(patience.wait(&silence, deadline), Err(Missed::Silent));
    assert_eq!(patience.wait(&silence, deadline), Err(Missed::Silent));
    assert!(asked.elapsed() >= Duration::from_millis(60));
    assert!(asked.elapsed() < Duration::from_secs(3));
    let now = Instant::now();
    assert_eq!(patience.begin(now), Err(Missed::Silent));
    let soon = now + Duration::from_millis(1500);
    assert_eq!(patience.begin(soon), Err(Missed::Silent));
    assert!(patience.begin(now + Duration::from_secs(3)).is_ok());
}

#[test]
fn a_silent_capture_service_is_not_asked_again_through_the_older_interface() {
    let patience = Patience::new();
    let (_silent, silence) = mpsc::channel::<Option<u32>>();
    assert_eq!(patience.wait(&silence, Instant::now()), Err(Missed::Silent));

    let screen = display(1, rect(0, 0, 100, 100), 2.0);
    let plan = compose::plan_region(screen.bounds, &[screen]).unwrap();
    let asked_again = AtomicUsize::new(0);
    let older = || {
        asked_again.fetch_add(1, Ordering::SeqCst);
        Err(Error::failed("asked again"))
    };
    if sck::selectors_available() {
        let slices = or_older(sck::capture_slices(&patience, &plan.slices), older);
        assert_eq!(slices.unwrap_err().code, Code::Timeout);
        let window = sck::capture_window(&patience, 1, 2.0, rect(0, 0, 10, 10));
        let older = || Err(Error::failed("asked again"));
        assert_eq!(or_older(window, older).unwrap_err().code, Code::Timeout);
    }
    let refused = Err(Missed::Failed(Error::failed("no such display")));
    let refused = or_older::<u32>(refused, || Err(Error::failed("asked again")));
    assert_eq!(refused.unwrap_err().message, "no such display");
    assert_eq!(asked_again.load(Ordering::SeqCst), 0);
    assert_eq!(or_older(Err(Missed::NotHere), || Ok(7)), Ok(7));
    assert_eq!(or_older(Ok(8), || Ok(7)), Ok(8));
}

#[test]
fn our_own_pins_and_popups_can_be_picked_but_not_the_island_or_a_cover() {
    let displays = [
        display(1, rect(0, 0, 1440, 900), 2.0),
        display(2, rect(1440, 0, 1920, 1080), 1.0),
    ];
    let small = cg(200.0, 100.0, 400.0, 300.0);
    let shown = |layer: i64, area: CGRect| WindowEntry {
        id: 9,
        pid: 1,
        layer,
        sharing: 1,
        alpha: 1.0,
        on_screen: true,
        area,
    };
    let offered = |entry: &WindowEntry, own: bool| pickable(entry, own, &displays);
    assert!(offered(&shown(0, small), true) && offered(&shown(0, small), false));
    assert!(offered(&shown(3, small), true) && !offered(&shown(3, small), false));
    assert!(offered(&shown(28, small), true) && !offered(&shown(28, small), false));
    assert!(!offered(&shown(27, small), true));
    assert!(!offered(&shown(24, small), true));

    let second = cg(1440.0, 0.0, 1920.0, 1080.0);
    assert!(!offered(&shown(28, second), true));
    assert!(offered(&shown(0, second), false));

    let hidden = WindowEntry {
        alpha: 0.0,
        ..shown(3, small)
    };
    let kept_out = WindowEntry {
        sharing: 0,
        ..shown(3, small)
    };
    assert!(!offered(&hidden, true) && !offered(&kept_out, true));
    assert!(is_private(&kept_out, 1) && !is_private(&kept_out, 2));
    assert!(!is_private(&shown(3, small), 1));
    assert!(!offered(&shown(3, cg(0.0, 0.0, 7.0, 300.0)), true));
}

type Told = std::result::Result<mpsc::Receiver<Option<u32>>, Missed>;

fn told(answer: Option<u32>) -> Told {
    let (sender, receiver) = mpsc::channel();
    sender.send(answer).unwrap();
    Ok(receiver)
}

#[test]
fn answers_of_several_displays_are_gathered_in_order_by_one_deadline() {
    let patience = Patience::new();
    let (_first, silent) = mpsc::channel();
    let (_second, silent_too) = mpsc::channel();
    let (late, answers_late) = mpsc::channel();
    let answering = thread::spawn(move || {
        thread::sleep(Duration::from_millis(100));
        late.send(Some(5)).unwrap();
    });
    let asked = vec![
        Ok(silent),
        told(Some(2)),
        told(None),
        Err(Missed::NotHere),
        Ok(silent_too),
        Ok(answers_late),
    ];
    let started = Instant::now();
    let deadline = started + Duration::from_millis(600);
    let gathered = patience.gather(asked, deadline, |index, answer| Ok((index, answer)));
    let took = started.elapsed();
    answering.join().unwrap();
    assert_eq!(gathered[0], Err(Missed::Silent));
    assert_eq!(gathered[1], Ok((1, 2)));
    assert!(matches!(gathered[2], Err(Missed::Failed(_))));
    assert_eq!(gathered[3], Err(Missed::NotHere));
    assert_eq!(gathered[4], Err(Missed::Silent));
    assert_eq!(gathered[5], Ok((5, 5)));
    assert_eq!(gathered.len(), 6);
    assert!(took >= Duration::from_millis(600) && took < Duration::from_millis(1100), "{took:?}");
    assert_eq!(patience.begin(Instant::now()), Err(Missed::Silent));
}

#[test]
fn pictures_of_several_displays_are_finished_side_by_side() {
    let patience = Patience::new();
    let (active, peak) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let deadline = Instant::now() + Duration::from_secs(4);
    let gathered = patience.gather(vec![told(Some(1)), told(Some(2))], deadline, |_, answer| {
        peak.fetch_max(active.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
        let until = Instant::now() + Duration::from_secs(5);
        while peak.load(Ordering::SeqCst) < 2 && Instant::now() < until {
            thread::sleep(Duration::from_millis(2));
        }
        active.fetch_sub(1, Ordering::SeqCst);
        Ok(answer * 10)
    });
    assert_eq!(gathered, [Ok(10), Ok(20)]);
    assert_eq!(peak.load(Ordering::SeqCst), 2);

    let here = thread::current().id();
    let alone = patience.gather(vec![told(Some(1))], deadline, |_, _| Ok(thread::current().id()));
    assert_eq!(alone, [Ok(here)]);
    let none = patience.gather(Vec::<Told>::new(), deadline, |_, answer| Ok(answer));
    assert!(none.is_empty());
}

fn two_plans() -> Vec<compose::RegionPlan> {
    let displays = [
        display(1, rect(0, 0, 4, 2), 1.0),
        display(2, rect(4, 0, 2, 2), 1.0),
        display(3, rect(6, 0, 3, 2), 1.0),
    ];
    let across = compose::plan_region(rect(0, 0, 6, 2), &displays[..2]).unwrap();
    let alone = compose::plan_region(displays[2].bounds, &displays[2..]).unwrap();
    assert_eq!((across.slices.len(), alone.slices.len()), (2, 1));
    vec![across, alone]
}

#[test]
fn one_failed_display_leaves_the_pictures_of_the_others_where_they_belong() {
    let plans = two_plans();
    let (red, green, blue) = ([255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]);
    let unasked = |_: &compose::RegionPlan| panic!("the older interface is not wanted");
    let all = vec![Ok(solid(4, 2, red)), Ok(solid(2, 2, green)), Ok(solid(3, 2, blue))];
    let taken = finish_plans(&plans, Ok(all), unasked);
    let across = taken[0].as_ref().unwrap();
    assert_eq!((across.width, across.height), (6, 2));
    assert_eq!((&across.rgba[..4], &across.rgba[16..20]), (&red[..], &green[..]));
    assert_eq!(taken[1], Ok(solid(3, 2, blue)));

    let gone = || Err(Missed::Failed(Error::failed("no such display")));
    let one_gone = vec![gone(), Ok(solid(2, 2, green)), Ok(solid(3, 2, blue))];
    let taken = finish_plans(&plans, Ok(one_gone), unasked);
    assert_eq!(taken[0].as_ref().unwrap_err().message, "no such display");
    assert_eq!(taken[1], Ok(solid(3, 2, blue)));

    let quiet = vec![Ok(solid(4, 2, red)), Ok(solid(2, 2, green)), Err(Missed::Silent)];
    let taken = finish_plans(&plans, Ok(quiet), unasked);
    assert!(taken[0].is_ok());
    assert_eq!(taken[1].as_ref().unwrap_err().code, Code::Timeout);

    let taken = finish_plans(&plans, Err(Missed::Silent), unasked);
    assert!(taken.iter().all(|one| one.as_ref().unwrap_err().code == Code::Timeout));
}

#[test]
fn without_the_capture_service_each_display_goes_through_the_older_interface() {
    let plans = two_plans();
    let asked = std::cell::RefCell::new(Vec::new());
    let older = |plan: &compose::RegionPlan| {
        asked.borrow_mut().push(plan.slices.len());
        let slices = plan.slices.iter();
        Ok(slices.map(|slice| solid(slice.target_pixels.0, slice.target_pixels.1, [9; 4])).collect())
    };
    let taken = finish_plans(&plans, Err(Missed::NotHere), older);
    assert_eq!(taken.iter().map(|one| one.as_ref().unwrap().width).collect::<Vec<_>>(), [6, 3]);
    assert_eq!(asked.take(), [2, 1]);
    let here = vec![Ok(solid(4, 2, [9; 4])), Ok(solid(2, 2, [9; 4])), Err(Missed::NotHere)];
    assert!(finish_plans(&plans, Ok(here), older).iter().all(Result::is_ok));
    assert_eq!(asked.take(), [1]);
}

#[test]
fn the_permission_is_asked_for_once_and_only_for_displays_that_can_be_taken() {
    let one = || two_plans().remove(1);
    let bad = || Err(Error::invalid("the rectangle is empty"));
    let asked = AtomicUsize::new(0);
    let allow = || {
        asked.fetch_add(1, Ordering::SeqCst);
        Ok(())
    };
    let taken = capture_each(vec![Ok(one()), bad(), Ok(one())], allow, |plans| {
        assert_eq!(plans.len(), 2);
        vec![Ok(solid(1, 1, [1; 4])), Ok(solid(2, 1, [2; 4]))]
    });
    let widths: Vec<_> = taken.iter().map(|one| one.as_ref().map(|one| one.width)).collect();
    assert_eq!((widths[0], widths[2]), (Ok(1), Ok(2)));
    assert_eq!(widths[1].unwrap_err().code, Code::Invalid);
    assert_eq!(asked.load(Ordering::SeqCst), 1);

    let untaken = |_: &[compose::RegionPlan]| panic!("nothing may be taken");
    let refuse = || Err(Error::os_permission("screen-recording", "not allowed"));
    let refused = capture_each(vec![Ok(one()), bad(), Ok(one())], refuse, untaken);
    let codes: Vec<_> = refused.iter().map(|one| one.as_ref().unwrap_err().code).collect();
    assert_eq!(codes, [Code::OsPermission, Code::Invalid, Code::OsPermission]);
    let unasked = || panic!("nothing to ask for");
    assert_eq!(capture_each(vec![bad()], unasked, untaken)[0].as_ref().unwrap_err().code, Code::Invalid);
    assert!(capture_each(Vec::new(), unasked, untaken).is_empty());
}
