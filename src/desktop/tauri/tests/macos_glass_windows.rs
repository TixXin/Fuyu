#[cfg(target_os = "macos")]
#[allow(dead_code, unused_imports)]
#[path = "../src/macos/island_glass.rs"]
mod island_glass;

#[cfg(target_os = "macos")]
#[allow(dead_code, unused_imports)]
#[path = "../src/macos/island_panel.rs"]
mod island_panel;

#[cfg(target_os = "macos")]
#[allow(dead_code, unused_imports)]
#[path = "../src/macos/preview_panel.rs"]
mod preview_panel;

#[cfg(target_os = "macos")]
use fuyu_platform::macos::{top_space, window_pointer};

#[cfg(target_os = "macos")]
mod windows {
    use super::{
        island_glass::{
            detach_window_glass, has_glass_effect_view, should_reduce_transparency, sync_webview_window, sync_window_glass, GlassCornerShape,
            NativeGlassDecision, NativeGlassSpec,
        },
        island_panel::{forget_panel, make_panel, make_side_dock_panel},
    };
    use objc2::rc::{autoreleasepool, Retained};
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2::{define_class, msg_send, ClassType, MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSPanel, NSWindow, NSWindowStyleMask};
    use objc2_foundation::{NSDate, NSPoint, NSProcessInfo, NSRect, NSRunLoop, NSSize};
    use std::time::{Duration, Instant};
    use tauri::{
        test::{mock_context, noop_assets},
        ActivationPolicy, App, Manager, RunEvent, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    };

    define_class!(
        #[unsafe(super(NSWindow))]
        #[thread_kind = MainThreadOnly]
        #[name = "FuyuTestPlainWindow"]
        struct PlainWindow;
    );

    define_class!(
        #[unsafe(super(NSPanel))]
        #[thread_kind = MainThreadOnly]
        #[name = "FuyuTestPanelWindow"]
        struct PanelWindow;
    );

    const SPEC: NativeGlassSpec = NativeGlassSpec {
        enabled: true,
        notch_collapsed: false,
        tucked_hidden: false,
        stage_height: 200.0,
        left: 20.0,
        top: 0.0,
        width: 200.0,
        height: 40.0,
        top_radius: 20.0,
        bottom_radius: 20.0,
        fillet_radius: 0.0,
        corner_shape: GlassCornerShape::Round,
        edge: None,
        light: false,
        tint_rgba: None,
    };

    fn settle() {
        NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.05));
    }

    fn turn_into(window: &NSWindow, class: &AnyClass) -> &'static AnyClass {
        let object: &AnyObject = window.as_ref();
        unsafe { AnyObject::set_class(object, class) }
    }

    fn views(window: &NSWindow) -> usize {
        window.contentView().map_or(0, |content| content.subviews().len())
    }

    fn with_panel(mtm: MainThreadMarker, run: impl FnOnce(&NSWindow)) {
        NSApplication::sharedApplication(mtm).setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
        autoreleasepool(|_| {
            let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(300.0, 200.0));
            let window: Retained<PlainWindow> = unsafe {
                msg_send![
                    PlainWindow::alloc(mtm),
                    initWithContentRect: frame,
                    styleMask: NSWindowStyleMask::Borderless,
                    backing: NSBackingStoreType::Buffered,
                    defer: false,
                ]
            };
            unsafe { window.setReleasedWhenClosed(false) };
            let plain = turn_into(&window, PanelWindow::class());
            run(&window);
            turn_into(&window, plain);
            window.close();
        });
        settle();
    }

    fn mount(window: &NSWindow, mtm: MainThreadMarker) {
        assert_eq!(sync_window_glass(window, &SPEC, mtm), NativeGlassDecision::GlassEffectView);
        settle();
        assert_eq!(views(window), 1);
    }

    fn pump(app: &mut App, is_done: impl Fn(&App) -> bool) {
        let started = Instant::now();
        loop {
            autoreleasepool(|_| {
                #[allow(deprecated)]
                app.run_iteration(|_, event| {
                    if let RunEvent::ExitRequested { api, .. } = event {
                        api.prevent_exit();
                    }
                });
            });
            if is_done(app) {
                return;
            }
            assert!(started.elapsed() < Duration::from_secs(20), "the window did not close in time");
            settle();
        }
    }

    fn open(app: &App, label: &str) -> WebviewWindow {
        let page = WebviewUrl::External("about:blank".parse().expect("a page"));
        WebviewWindowBuilder::new(app, label, page).visible(false).decorations(false).inner_size(300.0, 200.0).build().expect("a window")
    }

    fn real_windows_give_up_their_glass_in_forget_panel(mtm: MainThreadMarker) {
        let mut app = tauri::Builder::default().plugin(tauri_nspanel::init()).build(mock_context(noop_assets())).expect("an app");
        app.set_activation_policy(ActivationPolicy::Prohibited);
        for (label, make) in [("island", make_panel as fn(&WebviewWindow) -> Result<(), String>), ("side-dock", make_side_dock_panel), ("island", make_panel)] {
            let window = open(&app, label);
            assert_eq!(sync_webview_window(&window, &SPEC, mtm), NativeGlassDecision::CssFallback, "{label} is no panel yet");
            make(&window).expect("a panel");
            assert_eq!(sync_webview_window(&window, &SPEC, mtm), NativeGlassDecision::GlassEffectView, "{label}");
            settle();
            forget_panel(app.handle(), label);
            assert_eq!(sync_webview_window(&window, &SPEC, mtm), NativeGlassDecision::CssFallback, "{label} is a plain window again");
            forget_panel(app.handle(), label);
            window.destroy().expect("destroyed");
            drop(window);
            pump(&mut app, |app| app.get_webview_window(label).is_none());
            pump(&mut app, |_| true);
        }
    }

    fn a_panel_with_glass_closes_without_an_exception(mtm: MainThreadMarker) {
        with_panel(mtm, |window| {
            mount(window, mtm);
            detach_window_glass(window, mtm);
            assert_eq!(views(window), 0);
            detach_window_glass(window, mtm);
        });
    }

    fn glass_can_be_taken_off_and_put_back_ten_times(mtm: MainThreadMarker) {
        with_panel(mtm, |window| {
            for _ in 0..10 {
                mount(window, mtm);
                sync_window_glass(window, &NativeGlassSpec { tucked_hidden: true, ..SPEC }, mtm);
                mount(window, mtm);
                detach_window_glass(window, mtm);
                assert_eq!(views(window), 0);
            }
        });
    }

    fn a_window_that_is_no_panel_gets_no_glass(mtm: MainThreadMarker) {
        with_panel(mtm, |window| {
            let panel = turn_into(window, PlainWindow::class());
            assert_eq!(sync_window_glass(window, &SPEC, mtm), NativeGlassDecision::CssFallback);
            assert_eq!(views(window), 0);
            turn_into(window, panel);
        });
    }

    fn only_the_window_that_closes_loses_its_glass(mtm: MainThreadMarker) {
        with_panel(mtm, |kept| {
            mount(kept, mtm);
            let before = views(kept);
            with_panel(mtm, |closed| {
                mount(closed, mtm);
                detach_window_glass(closed, mtm);
                assert_eq!(views(closed), 0);
            });
            assert_eq!(views(kept), before);
            detach_window_glass(kept, mtm);
        });
    }

    type Case = (&'static str, fn(MainThreadMarker));

    const CASES: [Case; 5] = [
        ("real_windows_give_up_their_glass_in_forget_panel", real_windows_give_up_their_glass_in_forget_panel),
        ("a_panel_with_glass_closes_without_an_exception", a_panel_with_glass_closes_without_an_exception),
        ("glass_can_be_taken_off_and_put_back_ten_times", glass_can_be_taken_off_and_put_back_ten_times),
        ("a_window_that_is_no_panel_gets_no_glass", a_window_that_is_no_panel_gets_no_glass),
        ("only_the_window_that_closes_loses_its_glass", only_the_window_that_closes_loses_its_glass),
    ];

    fn skip_reason() -> Option<&'static str> {
        let version = NSProcessInfo::processInfo().operatingSystemVersion().majorVersion;
        if version < 26 {
            return Some("macOS before 26 has no NSGlassEffectView, so there is nothing to crash");
        }
        assert!(has_glass_effect_view(), "macOS {version} should have NSGlassEffectView");
        should_reduce_transparency().then_some("Reduce transparency is on, so no native glass is put on a window")
    }

    pub fn main() {
        let arguments: Vec<String> = std::env::args().skip(1).collect();
        let is_asked = |name: &str| arguments.iter().any(|argument| argument == name);
        let skipped = skip_reason();
        if let Some(reason) = skipped {
            eprintln!("macos_glass_windows is skipped: {reason}");
        }
        if is_asked("--list") {
            if skipped.is_some() || !is_asked("--ignored") {
                CASES.iter().for_each(|(name, _)| println!("{name}: test"));
            }
            return;
        }
        let wanted: Vec<&String> = arguments.iter().filter(|argument| !argument.starts_with('-')).collect();
        let mtm = MainThreadMarker::new().expect("the main thread");
        for (name, run) in CASES.iter().filter(|(name, _)| wanted.is_empty() || wanted.iter().any(|wanted| name.contains(wanted.as_str()))) {
            if let Some(reason) = skipped {
                println!("test {name} ... ignored, {reason}");
                continue;
            }
            run(mtm);
            println!("test {name} ... ok");
        }
    }
}

#[cfg(target_os = "macos")]
fn main() {
    windows::main();
}

#[cfg(not(target_os = "macos"))]
fn main() {}
