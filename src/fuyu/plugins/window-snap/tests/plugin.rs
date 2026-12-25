use std::sync::Arc;

use fuyu_plugin::api::{BoxFuture, Caller, Failure};
use fuyu_plugin::fake::{Fake, LOCALES, assert_texts};
use fuyu_plugin::view::Tone;
use fuyu_plugin::{Plugin, Point, Surface};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_capture::screen::{Display, Displays, FakeScreen, Rect, ScreenV1};
use fuyu_system_desktop::apps::App;
use fuyu_system_desktop::windows::{Bounds, FakeWindows, Focus, Window, Windows, WindowsV1};
use serde_json::json;
use window_snap::model::{SnapCommand, SnapLayout};
use window_snap::{BANNER, NOTICE_TTL_MS, WindowSnap};

const CARGO: &str = include_str!("../Cargo.toml");

fn banner_surface() -> Surface {
    Surface::new(Point::Banner, BANNER)
}

fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect { x, y, width, height }
}

fn bounds(x: i32, y: i32, width: i32, height: i32) -> Bounds {
    Bounds { x, y, width, height }
}

fn display(id: &str, whole: Rect, work: Rect, scale: f32, primary: bool) -> Display {
    Display { id: id.to_owned(), bounds: whole, work_area: work, scale, primary }
}

fn sample_window(id: u64, frame: Bounds) -> Window {
    Window {
        id,
        title: "Editor".to_owned(),
        app: Some(App {
            name: "Code".to_owned(),
            file: "Code.exe".to_owned(),
            path: "C:\\Users\\demo\\Code.exe".to_owned(),
            own: false,
        }),
        pid: 100,
        bounds: frame,
        minimized: false,
        maximized: false,
    }
}

fn two_displays() -> Vec<Display> {
    vec![
        display("D1", rect(0, 0, 2560, 1440), rect(0, 0, 2560, 1392), 1.0, true),
        display("D2", rect(2560, 0, 3840, 2160), rect(2560, 0, 3840, 2088), 1.5, false),
    ]
}

struct FailingWindows {
    failure: Failure,
}

impl Windows for FailingWindows {
    fn list(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Vec<Window>, Failure>> {
        let err = self.failure.clone();
        Box::pin(async move { Err(err) })
    }

    fn front(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Option<Window>, Failure>> {
        let err = self.failure.clone();
        Box::pin(async move { Err(err) })
    }

    fn focus(&self, _caller: Caller, _request: Focus) -> BoxFuture<'_, Result<(), Failure>> {
        let err = self.failure.clone();
        Box::pin(async move { Err(err) })
    }

    fn covered(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Vec<Bounds>, Failure>> {
        let err = self.failure.clone();
        Box::pin(async move { Err(err) })
    }
}

fn setup(locale: &str, system: &str) -> (Fake<WindowSnap>, Arc<FakeWindows>, Arc<FakeScreen>, Arc<FakeTimer>) {
    let windows = Arc::new(FakeWindows::default());
    let screen = Arc::new(FakeScreen::default());
    let timer = Arc::new(FakeTimer::default());
    let fake = Fake::<WindowSnap>::new()
        .manifest(CARGO)
        .locale(locale)
        .system(system)
        .serve::<WindowsV1>(windows.clone())
        .serve::<ScreenV1>(screen.clone())
        .serve::<TimerV1>(timer.clone())
        .start();
    (fake, windows, screen, timer)
}

#[test]
fn texts_and_manifest_commands_match_every_declared_shortcut() {
    assert_texts(WindowSnap::TEXT);
    let doc: toml::Table = toml::from_str(CARGO).expect("Cargo.toml");
    let fuyu = &doc["package"]["metadata"]["fuyu"];
    let commands = fuyu["commands"].as_array().expect("commands");
    let declared: Vec<(&str, &str)> = commands
        .iter()
        .map(|entry| {
            (
                entry["id"].as_str().expect("id"),
                entry["key"].as_str().expect("key"),
            )
        })
        .collect();
    let expected: Vec<(&str, &str)> = SnapCommand::ALL
        .into_iter()
        .map(|command| (command.id(), command.default_key()))
        .collect();
    assert_eq!(declared, expected);
    assert!(fuyu.get("settings").is_none());
}

#[test]
fn all_twelve_commands_compute_expected_plans_and_never_persist_state() {
    let (mut fake, windows, screen, _) = setup("zh-CN", "windows");
    screen.set_displays(two_displays());
    windows.set_windows(vec![sample_window(7, bounds(100, 100, 800, 600))]);

    for command in SnapCommand::ALL {
        fake.command(command.id());
        let plan = fake.plugin().last_plan().expect("plan");
        assert_eq!(plan.window_id, 7);
        match command {
            SnapCommand::Layout(layout) => {
                assert_eq!(plan.layout, layout);
                assert_eq!(plan.target_display_id, "D1");
            }
            SnapCommand::NextDisplay | SnapCommand::PreviousDisplay => {
                assert_eq!(plan.layout, SnapLayout::Center);
                assert_eq!(plan.target_display_id, "D2");
            }
        }
        let banner = fake.banner(BANNER).expect("banner");
        assert_eq!(banner.ttl_ms, NOTICE_TTL_MS);
        assert_eq!(banner.tone, Tone::Warn);
        assert!(banner.body.contains("移动窗口"));
    }

    assert_eq!(fake.saved().cloned().unwrap_or_else(|| json!({})), json!({}));
    assert_eq!(fake.stop(), json!({}));
}

#[test]
fn empty_protected_and_minimized_front_windows_show_no_window_banner() {
    let (mut fake, windows, screen, _) = setup("zh-CN", "windows");
    screen.set_displays(two_displays());

    fake.command("left-half");
    assert!(fake.plugin().last_plan().is_none());
    assert_eq!(
        fake.banner(BANNER).expect("banner").body,
        "最前面没有能摆的窗口：浮屿自己和系统的窗口不会被移动。"
    );

    let mut own = sample_window(1, bounds(100, 100, 800, 600));
    own.app.as_mut().expect("app").own = true;
    windows.set_windows(vec![own]);
    fake.command("right-half");
    assert!(fake.plugin().last_plan().is_none());
    assert_eq!(fake.banner(BANNER).expect("banner").tone, Tone::Plain);

    let mut minimized = sample_window(2, bounds(100, 100, 800, 600));
    minimized.minimized = true;
    windows.set_windows(vec![minimized]);
    fake.command("maximize");
    assert!(fake.plugin().last_plan().is_none());
}

#[test]
fn single_display_and_zero_displays_show_localized_banners() {
    let (mut fake, windows, screen, _) = setup("zh-CN", "windows");
    windows.set_windows(vec![sample_window(9, bounds(50, 50, 700, 500))]);

    screen.set_displays(Vec::new());
    fake.command("left-half");
    assert_eq!(fake.banner(BANNER).expect("banner").body, "没有检测到可用屏幕。");

    screen.set_displays(vec![display("D1", rect(0, 0, 1920, 1080), rect(0, 0, 1920, 1040), 1.0, true)]);
    fake.command("next-display");
    assert_eq!(
        fake.banner(BANNER).expect("banner").body,
        "只连着一块屏幕，没有别的屏可以搬。"
    );
}

#[test]
fn failure_codes_map_to_quiet_or_localized_banners() {
    for quiet in ["protected", "not-found", "gone", "rate-limited"] {
        let mut fake = Fake::<WindowSnap>::new()
            .manifest(CARGO)
            .serve::<WindowsV1>(Arc::new(FailingWindows { failure: Failure::new(quiet, "quiet") }))
            .serve::<ScreenV1>(Arc::new(FakeScreen::default()))
            .serve::<TimerV1>(Arc::new(FakeTimer::default()))
            .start();
        fake.command("left-half");
        assert!(fake.banner(BANNER).is_none(), "{quiet} should not show a banner");
    }

    let cases = [
        ("os-permission", "Accessibility", Tone::Warn),
        ("not-ready", "unavailable", Tone::Warn),
        ("unsupported", "unavailable", Tone::Warn),
        ("timeout", "timed out", Tone::Warn),
        ("too-large", "too large", Tone::Warn),
        ("failed", "driver refused", Tone::Danger),
    ];
    for (code, expected_fragment, tone) in cases {
        let mut fake = Fake::<WindowSnap>::new()
            .manifest(CARGO)
            .locale("en")
            .serve::<WindowsV1>(Arc::new(FailingWindows {
                failure: Failure::new(code, "driver refused"),
            }))
            .serve::<ScreenV1>(Arc::new(FakeScreen::default()))
            .serve::<TimerV1>(Arc::new(FakeTimer::default()))
            .start();
        fake.command("center");
        let banner = fake.banner(BANNER).expect("banner");
        assert_eq!(banner.tone, tone, "code={code}");
        assert!(
            banner.body.contains(expected_fragment),
            "code={code} body={}",
            banner.body
        );
        fake.audit(&banner_surface());
    }
}

#[test]
fn stale_in_flight_command_is_ignored_when_a_newer_command_finishes() {
    let mut fake = Fake::<WindowSnap>::new()
        .manifest(CARGO)
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .start();

    fake.command("left-half");
    let first_call = fake.calls()[0].id;
    fake.command("right-half");
    let second_call = fake.calls()[1].id;

    fake.reply(second_call, &Some(sample_window(20, bounds(10, 10, 600, 400))));
    let displays_call = fake.calls().iter().find(|c| c.service == "screen/v1").expect("displays").id;
    fake.reply(
        displays_call,
        &Displays {
            displays: vec![display("D1", rect(0, 0, 1920, 1080), rect(0, 0, 1920, 1040), 1.0, true)],
        },
    );
    assert_eq!(fake.plugin().last_plan().expect("plan").layout, SnapLayout::RightHalf);

    fake.fail(first_call, "failed", "stale failure");
    assert_eq!(fake.plugin().last_plan().expect("plan").layout, SnapLayout::RightHalf);
    assert_eq!(fake.banner(BANNER).expect("banner").tone, Tone::Warn);
}

#[test]
fn large_display_list_is_processed_in_paced_chunks_without_failing() {
    let (mut fake, windows, screen, timer) = setup("en", "windows");
    let displays: Vec<Display> = (0..5_000)
        .map(|i| {
            let x = i * 1920;
            display(
                &format!("D{i}"),
                rect(x, 0, 1920, 1080),
                rect(x, 0, 1920, 1040),
                1.0,
                i == 0,
            )
        })
        .collect();
    screen.set_displays(displays);
    windows.set_windows(vec![sample_window(55, bounds(100, 100, 800, 600))]);

    fake.command("next-display");
    let plan = fake.plugin().last_plan().expect("plan");
    assert_eq!(plan.source_display_id, "D0");
    assert_eq!(plan.target_display_id, "D1");
    assert_eq!(plan.layout, SnapLayout::Center);
    assert!(
        !timer.waits().is_empty(),
        "5,000 displays must yield turns via timer/v1::wait"
    );
    fake.audit(&banner_surface());
}

#[test]
fn oversized_displays_reply_fails_gracefully_with_too_large_banner() {
    let (mut fake, windows, screen, _) = setup("zh-CN", "windows");
    let huge: Vec<Display> = (0..30_000)
        .map(|i| {
            let x = i * 1920;
            display(&format!("DISPLAY-{i:06}"), rect(x, 0, 1920, 1080), rect(x, 0, 1920, 1040), 1.0, i == 0)
        })
        .collect();
    screen.set_displays(huge);
    windows.set_windows(vec![sample_window(56, bounds(100, 100, 800, 600))]);

    fake.command("left-half");
    assert!(fake.plugin().last_plan().is_none());
    let banner = fake.banner(BANNER).expect("banner");
    assert_eq!(banner.tone, Tone::Warn);
    assert_eq!(banner.body, "返回的数据过大，无法处理这次分屏。");
    fake.audit(&banner_surface());
}

#[test]
fn every_banner_and_fallback_view_pass_shared_ui_audit_in_both_locales() {
    for locale in LOCALES {
        let (mut fake, windows, screen, _) = setup(locale, "windows");
        fake.audit(&Surface::page("fallback"));

        screen.set_displays(Vec::new());
        fake.command("left-half");
        fake.audit(&banner_surface());

        windows.set_windows(vec![sample_window(1, bounds(10, 10, 800, 600))]);
        fake.command("left-half");
        fake.audit(&banner_surface());

        screen.set_displays(vec![display("D1", rect(0, 0, 1920, 1080), rect(0, 0, 1920, 1040), 1.0, true)]);
        fake.command("next-display");
        fake.audit(&banner_surface());

        fake.command("left-half");
        fake.audit(&banner_surface());

        let mut err_fake = Fake::<WindowSnap>::new()
            .manifest(CARGO)
            .locale(locale)
            .serve::<WindowsV1>(Arc::new(FailingWindows {
                failure: Failure::new("failed", ""),
            }))
            .serve::<ScreenV1>(Arc::new(FakeScreen::default()))
            .serve::<TimerV1>(Arc::new(FakeTimer::default()))
            .start();
        err_fake.command("center");
        err_fake.audit(&banner_surface());
    }
}
