use std::sync::Arc;

use fuyu_plugin::api::{BoxFuture, Caller, Failure, MESSAGE_LIMIT};
use fuyu_plugin::fake::{Fake, LOCALES, assert_texts};
use fuyu_plugin::view::Tone;
use fuyu_plugin::{Plugin, Point, Surface};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_capture::screen::{Display, Displays, FakeScreen, Rect, ScreenV1};
use fuyu_system_desktop::apps::App;
use fuyu_system_desktop::windows::{Bounds, FakeWindows, Focus, Place, Window, Windows, WindowsV1};
use serde_json::json;
use window_snap::model::{SnapCommand, SnapLayout};
use window_snap::{BANNER, NOTICE_TTL_MS, WindowSnap};

const CARGO: &str = include_str!("../Cargo.toml");
const FIXED_NOW_MS: u64 = 1_800_000_000_000;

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

fn three_displays() -> Vec<Display> {
    vec![
        display("D1", rect(0, 0, 2560, 1440), rect(0, 0, 2560, 1392), 1.0, true),
        display("D2", rect(2560, 0, 3840, 2160), rect(2560, 0, 3840, 2088), 1.5, false),
        display("D3", rect(-1920, 0, 1920, 1080), rect(-1920, 0, 1920, 1040), 1.0, false),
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

    fn place(&self, _caller: Caller, _request: Place) -> BoxFuture<'_, Result<Bounds, Failure>> {
        let err = self.failure.clone();
        Box::pin(async move { Err(err) })
    }

    fn covered(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Vec<Bounds>, Failure>> {
        let err = self.failure.clone();
        Box::pin(async move { Err(err) })
    }
}

struct SplitFrontWindows {
    front: Option<Window>,
    ordinary: Vec<Window>,
}

impl Windows for SplitFrontWindows {
    fn list(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Vec<Window>, Failure>> {
        let list = self.ordinary.clone();
        Box::pin(async move { Ok(list) })
    }

    fn front(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Option<Window>, Failure>> {
        let front = self.front.clone();
        Box::pin(async move { Ok(front) })
    }

    fn focus(&self, _caller: Caller, _request: Focus) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Ok(()) })
    }

    fn place(&self, _caller: Caller, request: Place) -> BoxFuture<'_, Result<Bounds, Failure>> {
        Box::pin(async move { Ok(request.bounds) })
    }

    fn covered(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Vec<Bounds>, Failure>> {
        Box::pin(async { Ok(Vec::new()) })
    }
}

fn setup(locale: &str, system: &str) -> (Fake<WindowSnap>, Arc<FakeWindows>, Arc<FakeScreen>, Arc<FakeTimer>) {
    let windows = Arc::new(FakeWindows::default());
    let screen = Arc::new(FakeScreen::default());
    let timer = Arc::new(FakeTimer::default());
    let fake = Fake::<WindowSnap>::new()
        .manifest(CARGO)
        .at(FIXED_NOW_MS)
        .utc_offset(480)
        .locale(locale)
        .system(system)
        .serve::<WindowsV1>(windows.clone())
        .serve::<ScreenV1>(screen.clone())
        .serve::<TimerV1>(timer.clone())
        .start();
    (fake, windows, screen, timer)
}

#[test]
fn texts_and_manifest_commands_match_every_declared_shortcut_and_shape_constraints() {
    assert_texts(WindowSnap::TEXT);
    let doc: toml::Table = toml::from_str(CARGO).expect("Cargo.toml");
    let fuyu = &doc["package"]["metadata"]["fuyu"];
    let commands = fuyu["commands"].as_array().expect("commands");
    let declared: Vec<(&str, &str)> = commands
        .iter()
        .map(|entry| {
            assert_ne!(entry.get("opens_island").and_then(toml::Value::as_bool), Some(true));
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

    let points = fuyu["points"].as_array().expect("points");
    assert_eq!(points.len(), 1);
    assert_eq!(points[0]["kind"].as_str(), Some("island.banner/v2"));
    assert_eq!(points[0]["id"].as_str(), Some(BANNER));
    assert!(fuyu.get("settings").is_none());
    assert!(fuyu.get("provides").is_none());

    let uses: Vec<&str> = fuyu["uses"]
        .as_array()
        .expect("uses")
        .iter()
        .filter_map(toml::Value::as_str)
        .collect();
    for forbidden in ["net/v1", "db/v1", "fs/v1"] {
        assert!(!uses.contains(&forbidden), "{forbidden} must not be used");
    }
}

#[test]
fn all_twelve_commands_put_the_window_in_its_exact_place_and_never_persist_state() {
    let (mut fake, windows, screen, _) = setup("zh-CN", "windows");
    screen.set_displays(three_displays());
    windows.set_windows(vec![sample_window(7, bounds(100, 100, 800, 600))]);

    let expected_frames = [
        ("left-half", SnapLayout::LeftHalf, "D1", bounds(0, 0, 1280, 1392)),
        ("right-half", SnapLayout::RightHalf, "D1", bounds(1280, 0, 1280, 1392)),
        ("top-half", SnapLayout::TopHalf, "D1", bounds(0, 0, 2560, 696)),
        ("bottom-half", SnapLayout::BottomHalf, "D1", bounds(0, 696, 2560, 696)),
        ("top-left", SnapLayout::TopLeft, "D1", bounds(0, 0, 1280, 696)),
        ("top-right", SnapLayout::TopRight, "D1", bounds(1280, 0, 1280, 696)),
        ("bottom-left", SnapLayout::BottomLeft, "D1", bounds(0, 696, 1280, 696)),
        ("bottom-right", SnapLayout::BottomRight, "D1", bounds(1280, 696, 1280, 696)),
        ("maximize", SnapLayout::Maximize, "D1", bounds(0, 0, 2560, 1392)),
        ("center", SnapLayout::Center, "D1", bounds(880, 396, 800, 600)),
        ("next-display", SnapLayout::Center, "D2", bounds(2560 + 1320, 594, 1200, 900)),
        ("previous-display", SnapLayout::Center, "D3", bounds(-1920 + 560, 220, 800, 600)),
    ];

    for (id, layout, target_id, frame) in expected_frames {
        windows.set_windows(vec![sample_window(7, bounds(100, 100, 800, 600))]);
        fake.command(id);
        let plan = fake.plugin().last_plan().expect("plan");
        assert_eq!(plan.window_id, 7, "cmd={id}");
        assert_eq!(plan.layout, layout, "cmd={id}");
        assert_eq!(plan.target_display_id, target_id, "cmd={id}");
        assert_eq!(plan.native_frame, frame, "cmd={id}");
        assert_eq!(windows.places().last(), Some(&Place { id: 7, bounds: frame }), "cmd={id}");
        assert!(fake.banner(BANNER).is_none(), "cmd={id}");
    }
    assert_eq!(windows.places().len(), 12);

    assert!(!fake.wants_afresh());
    assert_eq!(fake.saved().cloned().unwrap_or_else(|| json!({})), json!({}));
    assert_eq!(fake.stop(), json!({}));
}

#[test]
fn a_window_that_cannot_be_moved_is_told_about_and_leaves_no_plan() {
    for (locale, code, word) in [("zh-CN", "os-permission", "辅助功能"), ("en", "failed", "refused to move")] {
        let (mut fake, windows, screen, _) = setup(locale, "macos");
        screen.set_displays(three_displays());
        windows.set_windows(vec![sample_window(7, bounds(100, 100, 800, 600))]);
        windows.refuse_places(Some(Failure::new(code, "the program refused to move")));
        fake.command("left-half");
        let banner = fake.banner(BANNER).expect("banner");
        assert_eq!(banner.ttl_ms, NOTICE_TTL_MS);
        assert!(banner.body.contains(word), "{}", banner.body);
        assert!(fake.plugin().last_plan().is_none() && windows.places().is_empty());
    }
}

#[test]
fn empty_protected_and_minimized_front_windows_show_no_window_banner() {
    let (mut fake, windows, screen, _) = setup("zh-CN", "windows");
    screen.set_displays(three_displays());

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
fn windows_rejects_non_ordinary_or_untitled_front_window_and_paces_large_window_lists() {
    let screen = Arc::new(FakeScreen::default());
    screen.set_displays(vec![display("D1", rect(0, 0, 1920, 1080), rect(0, 0, 1920, 1040), 1.0, true)]);

    let popup = sample_window(99, bounds(200, 200, 400, 240));
    let main_window = sample_window(1, bounds(0, 0, 1200, 800));
    let mut modal_fake = Fake::<WindowSnap>::new()
        .manifest(CARGO)
        .at(FIXED_NOW_MS)
        .system("windows")
        .serve::<WindowsV1>(Arc::new(SplitFrontWindows {
            front: Some(popup),
            ordinary: vec![main_window],
        }))
        .serve::<ScreenV1>(screen.clone())
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .start();
    modal_fake.command("left-half");
    assert!(modal_fake.plugin().last_plan().is_none());
    assert_eq!(
        modal_fake.banner(BANNER).expect("banner").body,
        "最前面没有能摆的窗口：浮屿自己和系统的窗口不会被移动。"
    );

    let mut untitled = sample_window(3, bounds(40, 40, 800, 600));
    untitled.title = "   ".to_owned();

    let (mut win_fake, win_windows, win_screen, _) = setup("zh-CN", "windows");
    win_screen.set_displays(vec![display("D1", rect(0, 0, 1920, 1080), rect(0, 0, 1920, 1040), 1.0, true)]);
    win_windows.set_windows(vec![untitled.clone()]);
    win_fake.command("left-half");
    assert!(win_fake.plugin().last_plan().is_none());

    let (mut mac_fake, mac_windows, mac_screen, _) = setup("en", "macos");
    mac_screen.set_displays(vec![display("D1", rect(0, 0, 1512, 982), rect(0, 25, 1512, 957), 2.0, true)]);
    mac_windows.set_windows(vec![untitled]);
    mac_fake.command("left-half");
    assert_eq!(mac_fake.plugin().last_plan().expect("plan").native_frame, bounds(0, 25, 756, 957));

    let timer = Arc::new(FakeTimer::default());
    let ordinary: Vec<Window> = (0..5_000).map(|i| sample_window(i, bounds(10, 10, 800, 600))).collect();
    let target = sample_window(4_999, bounds(10, 10, 800, 600));
    let mut many_win_fake = Fake::<WindowSnap>::new()
        .manifest(CARGO)
        .at(FIXED_NOW_MS)
        .system("windows")
        .serve::<WindowsV1>(Arc::new(SplitFrontWindows {
            front: Some(target),
            ordinary,
        }))
        .serve::<ScreenV1>(screen)
        .serve::<TimerV1>(timer.clone())
        .start();
    many_win_fake.command("left-half");
    assert_eq!(many_win_fake.plugin().last_plan().expect("plan").window_id, 4_999);
    assert!(!timer.waits().is_empty());
    assert!(many_win_fake.wants_afresh());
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
fn failure_codes_map_to_quiet_or_localized_banners_in_both_locales() {
    for quiet in ["protected", "not-found", "gone", "rate-limited", "cancelled"] {
        let mut fake = Fake::<WindowSnap>::new()
            .manifest(CARGO)
            .at(FIXED_NOW_MS)
            .serve::<WindowsV1>(Arc::new(FailingWindows { failure: Failure::new(quiet, "quiet") }))
            .serve::<ScreenV1>(Arc::new(FakeScreen::default()))
            .serve::<TimerV1>(Arc::new(FakeTimer::default()))
            .start();
        fake.command("left-half");
        assert!(fake.banner(BANNER).is_none(), "{quiet} should not show a banner");
    }

    let cases = [
        ("os-permission", "辅助功能", "Accessibility", Tone::Warn),
        ("not-ready", "暂时不可用", "unavailable", Tone::Warn),
        ("unsupported", "暂时不可用", "unavailable", Tone::Warn),
        ("no-method", "暂时不可用", "unavailable", Tone::Warn),
        ("peer-gone", "暂时不可用", "unavailable", Tone::Warn),
        ("busy", "稍后再试", "still in progress", Tone::Warn),
        ("timeout", "超时", "timed out", Tone::Warn),
        ("too-large", "过大", "too large", Tone::Warn),
        ("failed", "driver refused", "driver refused", Tone::Danger),
    ];
    for locale in LOCALES {
        for (code, zh_fragment, en_fragment, tone) in cases {
            let expected_fragment = if locale.starts_with("zh") { zh_fragment } else { en_fragment };
            let mut fake = Fake::<WindowSnap>::new()
                .manifest(CARGO)
                .at(FIXED_NOW_MS)
                .locale(locale)
                .serve::<WindowsV1>(Arc::new(FailingWindows {
                    failure: Failure::new(code, "driver refused"),
                }))
                .serve::<ScreenV1>(Arc::new(FakeScreen::default()))
                .serve::<TimerV1>(Arc::new(FakeTimer::default()))
                .start();
            fake.command("center");
            let banner = fake.banner(BANNER).expect("banner");
            assert_eq!(banner.tone, tone, "locale={locale} code={code}");
            assert!(
                banner.body.contains(expected_fragment),
                "locale={locale} code={code} body={}",
                banner.body
            );
            fake.audit(&banner_surface());
        }
    }
}

#[test]
fn overlong_multiline_error_message_is_truncated_cleanly_within_message_limit() {
    let huge_reason = format!("  first line\n\tsecond line   {}", "x".repeat(MESSAGE_LIMIT - 120));
    for locale in LOCALES {
        let mut fake = Fake::<WindowSnap>::new()
            .manifest(CARGO)
            .at(FIXED_NOW_MS)
            .locale(locale)
            .serve::<WindowsV1>(Arc::new(FailingWindows {
                failure: Failure::new("failed", huge_reason.clone()),
            }))
            .serve::<ScreenV1>(Arc::new(FakeScreen::default()))
            .serve::<TimerV1>(Arc::new(FakeTimer::default()))
            .start();
        fake.command("left-half");
        let banner = fake.banner(BANNER).expect("banner");
        assert_eq!(banner.tone, Tone::Danger);
        assert!(banner.body.contains("first line second line "));
        assert!(banner.body.ends_with('…'));
        assert!(banner.body.chars().count() <= 210);
        fake.audit(&banner_surface());
    }
}

#[test]
fn stale_in_flight_command_aborts_early_when_a_newer_command_is_issued() {
    let mut fake = Fake::<WindowSnap>::new()
        .manifest(CARGO)
        .at(FIXED_NOW_MS)
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .start();

    fake.command("left-half");
    let first_front = fake.calls()[0].id;
    fake.command("right-half");
    let second_front = fake.calls()[1].id;
    fake.command("top-left");
    let third_front = fake.calls()[2].id;

    let win = sample_window(20, bounds(10, 10, 600, 400));
    fake.reply(third_front, &Some(win.clone()));
    let list_call = fake
        .calls()
        .iter()
        .find(|c| c.service == "windows/v1" && c.method == "list")
        .expect("list")
        .id;
    fake.reply(list_call, &vec![win]);
    let displays_call = fake.calls().iter().find(|c| c.service == "screen/v1").expect("displays").id;
    fake.reply(
        displays_call,
        &Displays {
            displays: vec![display("D1", rect(0, 0, 1920, 1080), rect(0, 0, 1920, 1040), 1.0, true)],
        },
    );
    let place_call = fake.calls().iter().find(|c| c.method == "place").expect("place").id;
    fake.reply(place_call, &bounds(0, 0, 960, 520));
    assert_eq!(fake.plugin().last_plan().expect("plan").layout, SnapLayout::TopLeft);

    fake.reply(first_front, &Some(sample_window(19, bounds(10, 10, 600, 400))));
    assert!(
        fake.calls().iter().all(|c| c.id == second_front),
        "stale command must abort without issuing list or displays calls"
    );
    assert_eq!(fake.plugin().last_plan().expect("plan").layout, SnapLayout::TopLeft);

    fake.fail(second_front, "failed", "stale failure");
    assert_eq!(fake.plugin().last_plan().expect("plan").layout, SnapLayout::TopLeft);
    assert!(fake.banner(BANNER).is_none());
}

#[test]
fn large_display_list_is_processed_in_paced_chunks_and_asks_for_afresh_recycle() {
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
    assert!(fake.wants_afresh());
    assert!(fake.banner(BANNER).is_none());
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
            .at(FIXED_NOW_MS)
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
