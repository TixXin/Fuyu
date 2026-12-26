use fuyu_plugin::api::UserAct;
use fuyu_plugin::fake::{Fake, LOCALES, assert_texts};
use fuyu_plugin::view::{IconSource, Level, Node, Tone};
use fuyu_plugin::{Plugin, Point, Surface};
use fuyu_system_capture::screen::{Brightness, BrightnessState, ScreenV1};
use fuyu_system_desktop::accessibility::{AccessibilityV1, Focused, Kind};
use fuyu_system_machine::device::{Cause, DeviceV1, InUse, LockState};
use fuyu_system_sound::audio::{AudioV1, Volume};
use serde_json::Value;
use system_indicators::{CAPS_BADGE, CAPS_BANNER, CAPS_PASSWORD, DEVICE_USE, Indicators, LEVELS};

const CARGO: &str = include_str!("../Cargo.toml");

fn start() -> Fake<Indicators> {
    Fake::<Indicators>::new().manifest(CARGO).start()
}

fn with_caps() -> Fake<Indicators> {
    Fake::<Indicators>::new().manifest(CARGO).setting("capsLock", true).start()
}

fn banner() -> Surface {
    Surface::new(Point::Banner, LEVELS)
}

fn widget() -> Surface {
    Surface::new(Point::Widget, LEVELS)
}

fn volume(level: f32, muted: bool) -> Volume {
    Volume {
        level,
        muted,
        unavailable: false,
    }
}

fn brightness(level: f32, settable: bool) -> BrightnessState {
    BrightnessState { now: Some(Brightness { level, settable }), problem: None }
}

fn lock(on: bool, cause: Option<Cause>) -> LockState {
    LockState { on, cause }
}

fn asked(fake: &Fake<Indicators>, method: &str) -> Vec<Value> {
    fake.calls().iter().filter(|call| call.method == method).map(|call| call.body.clone()).collect()
}

fn icon_name(icon: Option<&IconSource>) -> Option<&str> {
    match icon {
        Some(IconSource::Name(name)) => Some(name.as_str()),
        _ => None,
    }
}

fn find_slider(node: &Node, name: &str) -> Option<f64> {
    match node {
        Node::Slider(slider) if slider.name == name => Some(slider.value),
        Node::Stack(stack) => stack.children.iter().find_map(|child| find_slider(child, name)),
        _ => None,
    }
}

fn widget_icons(node: &Node) -> Vec<String> {
    let mut found = Vec::new();
    match node {
        Node::Icon(icon) => {
            if let IconSource::Name(name) = &icon.source {
                found.push(name.clone());
            }
        }
        Node::Stack(stack) => {
            for child in &stack.children {
                found.extend(widget_icons(child));
            }
        }
        _ => {}
    }
    found
}

#[test]
fn a_change_of_volume_pops_up_but_the_first_reading_does_not() {
    assert_texts(Indicators::TEXT);
    let mut fake = start();
    fake.emit(AudioV1::volume(), &volume(0.4, false));
    assert!(fake.banner(LEVELS).is_none());
    fake.emit(AudioV1::volume(), &volume(0.55, false));
    let shown = fake.banner(LEVELS).unwrap();
    assert_eq!((shown.title.as_str(), shown.ttl_ms), ("音量 55%", 1500));
    fake.emit(AudioV1::volume(), &volume(0.55, true));
    assert_eq!(fake.banner(LEVELS).unwrap().title, "已静音");
}

#[test]
fn level_banner_uses_expected_icons_and_duration() {
    let mut fake = start();
    fake.emit(AudioV1::volume(), &volume(0.6, false));
    for (reading, title, symbol) in [
        (volume(0.0, false), "音量 0%", "volume-x"),
        (volume(0.49, false), "音量 49%", "volume-1"),
        (volume(0.5, false), "音量 50%", "volume-2"),
        (volume(0.8, true), "已静音", "volume-x"),
    ] {
        fake.emit(AudioV1::volume(), &reading);
        let shown = fake.banner(LEVELS).unwrap();
        assert_eq!((shown.title.as_str(), icon_name(shown.icon.as_ref()), shown.ttl_ms), (title, Some(symbol), 1500));
    }
    fake.emit(ScreenV1::brightness(), &brightness(0.5, true));
    fake.emit(ScreenV1::brightness(), &brightness(0.65, true));
    let shown = fake.banner(LEVELS).unwrap();
    assert_eq!((shown.title.as_str(), icon_name(shown.icon.as_ref()), shown.ttl_ms), ("亮度 65%", Some("sun"), 1500));
}

#[test]
fn level_popup_off_hides_banner_and_never_sends_system_notification() {
    let mut fake = start();
    fake.emit(AudioV1::volume(), &volume(0.3, false));
    fake.emit(AudioV1::volume(), &volume(0.6, false));
    assert!(fake.banner(LEVELS).is_some());
    fake.change_settings([("levelPopup".to_owned(), false.into())].into());
    assert!(fake.banner(LEVELS).is_none());
    assert_eq!(fake.emit(AudioV1::volume(), &volume(0.7, false)), 0);
    assert_eq!(fake.emit(ScreenV1::brightness(), &brightness(0.7, true)), 0);
    assert!(fake.banner(LEVELS).is_none());
    assert!(fake.calls().iter().all(|call| call.service != "notify/v1"));
}

#[test]
fn a_dragged_slider_is_not_pulled_back_by_a_late_report() {
    let mut fake = start();
    fake.show(&widget());
    fake.emit(AudioV1::volume(), &volume(0.4, false));
    fake.slide(&widget(), "音量", 70.0);
    fake.pass(100);
    fake.emit(AudioV1::volume(), &volume(0.45, false));
    fake.slide(&widget(), "音量", 90.0);
    let sent = asked(&fake, "set_volume");
    assert_eq!(sent.len(), 2);
    for (request, level) in sent.iter().zip([0.7, 0.9]) {
        assert!((request["level"].as_f64().unwrap() - level).abs() < 1e-6);
        assert!((request["from"].as_f64().unwrap() - 0.4).abs() < 1e-6);
    }
    assert!(fake.banner(LEVELS).is_none());
}

#[test]
fn settle_windows_ignore_late_reports_while_mute_still_updates() {
    let mut fake = start();
    fake.show(&widget());
    fake.emit(AudioV1::volume(), &volume(0.4, false));
    fake.emit(ScreenV1::brightness(), &brightness(0.5, true));

    fake.slide(&widget(), "音量", 70.0);
    fake.pass(299);
    fake.emit(AudioV1::volume(), &volume(0.2, true));
    let tree = fake.render(&widget());
    assert_eq!(find_slider(&tree, "音量"), Some(70.0));
    assert_eq!(widget_icons(&tree)[0], "volume-x");

    fake.pass(1);
    fake.emit(AudioV1::volume(), &volume(0.25, false));
    let tree = fake.render(&widget());
    assert_eq!(find_slider(&tree, "音量"), Some(25.0));
    assert_eq!(widget_icons(&tree)[0], "volume-1");

    fake.slide(&widget(), "亮度", 80.0);
    assert_eq!(asked(&fake, "set_brightness").len(), 1);
    fake.pass(799);
    fake.emit(ScreenV1::brightness(), &brightness(0.3, true));
    assert_eq!(find_slider(&fake.render(&widget()), "亮度"), Some(80.0));

    fake.pass(1);
    fake.emit(ScreenV1::brightness(), &brightness(0.35, true));
    assert_eq!(find_slider(&fake.render(&widget()), "亮度"), Some(35.0));
}

#[test]
fn an_interrupted_drag_keeps_the_last_value() {
    let mut fake = start();
    fake.show(&widget());
    fake.emit(AudioV1::volume(), &volume(0.4, false));
    fake.emit(ScreenV1::brightness(), &brightness(0.5, true));

    fake.slide(&widget(), "音量", 55.0);
    fake.pass(50);
    fake.slide(&widget(), "音量", 72.0);
    fake.pass(100);
    fake.emit(AudioV1::volume(), &volume(0.4, false));
    assert_eq!(find_slider(&fake.render(&widget()), "音量"), Some(72.0));
    let sent = asked(&fake, "set_volume");
    let last = sent.last().unwrap();
    assert!((last["level"].as_f64().unwrap() - 0.72).abs() < 1e-6);
    assert!((last["from"].as_f64().unwrap() - 0.4).abs() < 1e-6);

    fake.slide(&widget(), "亮度", 60.0);
    fake.pass(100);
    fake.slide(&widget(), "亮度", 85.0);
    fake.pass(400);
    fake.emit(ScreenV1::brightness(), &brightness(0.5, true));
    assert_eq!(find_slider(&fake.render(&widget()), "亮度"), Some(85.0));
    let last = asked(&fake, "set_brightness").pop().unwrap();
    assert!((last["level"].as_f64().unwrap() - 0.85).abs() < 1e-6);
}

#[test]
fn dragging_in_the_banner_keeps_it_up_and_brightness_that_cannot_be_set_is_only_shown() {
    let mut fake = start();
    fake.emit(ScreenV1::brightness(), &brightness(0.5, true));
    fake.emit(ScreenV1::brightness(), &brightness(0.6, true));
    fake.slide(&banner(), "亮度", 80.0);
    assert_eq!(fake.banner(LEVELS).unwrap().title, "亮度 80%");
    assert_eq!(asked(&fake, "set_brightness").len(), 1);

    fake.pass(1_000);
    fake.emit(ScreenV1::brightness(), &brightness(0.3, false));
    let shown = fake.banner(LEVELS).unwrap();
    assert!(matches!(shown.content.as_deref(), Some(Node::Progress(_))));
}

#[test]
fn only_a_key_press_flashes_caps_lock_while_the_badge_follows_the_state() {
    let mut fake = with_caps();
    fake.emit(DeviceV1::caps_lock(), &lock(true, None));
    assert!(fake.trail(CAPS_BADGE).is_some());
    assert!(fake.banner(CAPS_BANNER).is_none());
    fake.emit(DeviceV1::caps_lock(), &lock(false, Some(Cause::Wake)));
    assert!(fake.trail(CAPS_BADGE).is_none());
    assert!(fake.banner(CAPS_BANNER).is_none());
    fake.emit(DeviceV1::caps_lock(), &lock(true, Some(Cause::Wake)));
    assert!(fake.trail(CAPS_BADGE).is_some());
    assert!(fake.banner(CAPS_BANNER).is_none());
    fake.emit(DeviceV1::caps_lock(), &lock(false, Some(Cause::Key)));
    assert_eq!(fake.banner(CAPS_BANNER).unwrap().ttl_ms, 900);
    fake.emit(DeviceV1::caps_lock(), &lock(true, Some(Cause::Key)));
    assert_eq!(fake.banner(CAPS_BANNER).unwrap().ttl_ms, 1500);
}

#[test]
fn caps_lock_modes_and_off_alert_control_flash_and_badge() {
    let mut badge_only = Fake::<Indicators>::new()
        .manifest(CARGO)
        .setting("capsLock", true)
        .setting("mode", "badge")
        .start();
    badge_only.emit(DeviceV1::caps_lock(), &lock(true, Some(Cause::Key)));
    assert!(badge_only.trail(CAPS_BADGE).is_some());
    assert!(badge_only.banner(CAPS_BANNER).is_none());
    badge_only.emit(DeviceV1::caps_lock(), &lock(false, Some(Cause::Key)));
    assert!(badge_only.trail(CAPS_BADGE).is_none());
    assert!(badge_only.banner(CAPS_BANNER).is_none());

    let mut flash_only = Fake::<Indicators>::new()
        .manifest(CARGO)
        .setting("capsLock", true)
        .setting("mode", "flash")
        .start();
    flash_only.emit(DeviceV1::caps_lock(), &lock(true, Some(Cause::Key)));
    assert!(flash_only.trail(CAPS_BADGE).is_none());
    assert_eq!(flash_only.banner(CAPS_BANNER).unwrap().ttl_ms, 1500);
    flash_only.emit(DeviceV1::caps_lock(), &lock(false, Some(Cause::Key)));
    assert_eq!(flash_only.banner(CAPS_BANNER).unwrap().ttl_ms, 900);

    let mut no_off = Fake::<Indicators>::new()
        .manifest(CARGO)
        .setting("capsLock", true)
        .setting("offAlert", false)
        .start();
    no_off.emit(DeviceV1::caps_lock(), &lock(true, Some(Cause::Key)));
    assert_eq!(no_off.banner(CAPS_BANNER).unwrap().title, "大写锁定已开启");
    no_off.emit(DeviceV1::caps_lock(), &lock(false, Some(Cause::Key)));
    assert!(no_off.trail(CAPS_BADGE).is_none());
    assert_eq!(no_off.banner(CAPS_BANNER).unwrap().title, "大写锁定已开启");
}

#[test]
fn num_lock_defaults_off_and_only_flashes_on_windows() {
    let mut default_win = with_caps();
    assert_eq!(default_win.emit(DeviceV1::num_lock(), &lock(true, Some(Cause::Key))), 0);
    assert!(default_win.banner(CAPS_BANNER).is_none());

    let mut win = Fake::<Indicators>::new()
        .manifest(CARGO)
        .setting("capsLock", true)
        .setting("numLock", true)
        .start();
    assert_eq!(win.emit(DeviceV1::num_lock(), &lock(true, Some(Cause::Wake))), 1);
    assert!(win.banner(CAPS_BANNER).is_none());
    win.emit(DeviceV1::num_lock(), &lock(true, Some(Cause::Key)));
    let on = win.banner(CAPS_BANNER).unwrap();
    assert_eq!((on.title.as_str(), icon_name(on.icon.as_ref()), on.ttl_ms), ("数字锁定已开启", Some("hash"), 1500));
    win.emit(DeviceV1::num_lock(), &lock(false, Some(Cause::Key)));
    let off = win.banner(CAPS_BANNER).unwrap();
    assert_eq!((off.title.as_str(), off.ttl_ms), ("数字锁定已关闭", 900));

    let mut mac = Fake::<Indicators>::new()
        .manifest(CARGO)
        .system("macos")
        .setting("capsLock", true)
        .setting("numLock", true)
        .start();
    assert_eq!(mac.emit(DeviceV1::num_lock(), &lock(true, Some(Cause::Key))), 0);
    assert!(mac.banner(CAPS_BANNER).is_none());
}

#[test]
fn caps_lock_is_watched_from_the_start_and_only_while_it_is_on() {
    assert_eq!(start().emit(DeviceV1::caps_lock(), &lock(true, Some(Cause::Key))), 1);
    let mut fake = Fake::<Indicators>::new().manifest(CARGO).setting("capsLock", false).start();
    assert_eq!(fake.emit(DeviceV1::caps_lock(), &lock(true, Some(Cause::Key))), 0);
    fake.change_settings([("capsLock".to_owned(), true.into())].into());
    assert_eq!(fake.emit(DeviceV1::caps_lock(), &lock(true, Some(Cause::Key))), 1);
    fake.change_settings([("capsLock".to_owned(), false.into())].into());
    assert!(fake.trail(CAPS_BADGE).is_none() && fake.banner(CAPS_BANNER).is_none());
    assert_eq!(fake.emit(DeviceV1::caps_lock(), &lock(false, Some(Cause::Key))), 0);
}

#[test]
fn a_marker_names_who_holds_the_camera_and_goes_when_they_let_go() {
    let mut fake = start();
    fake.emit(DeviceV1::in_use(), &InUse { camera: vec!["Zoom".into()], microphone: Vec::new() });
    let cam = fake.trail(DEVICE_USE).unwrap();
    assert_eq!((icon_name(cam.icon.as_ref()), cam.tone), (Some("camera"), Tone::Good));

    let held = InUse { camera: vec!["Zoom".into()], microphone: vec![String::new()] };
    fake.emit(DeviceV1::in_use(), &held);
    let both = fake.trail(DEVICE_USE).unwrap();
    assert_eq!((icon_name(both.icon.as_ref()), both.tone), (Some("camera"), Tone::Warn));
    assert_eq!(both.name, "Zoom 正在使用摄像头，点击打开隐私设置 · 麦克风正在使用，点击打开隐私设置");

    fake.emit(DeviceV1::in_use(), &InUse { camera: Vec::new(), microphone: vec!["Teams".into()] });
    let mic = fake.trail(DEVICE_USE).unwrap();
    assert_eq!((icon_name(mic.icon.as_ref()), mic.tone), (Some("mic"), Tone::Warn));

    fake.emit(DeviceV1::in_use(), &InUse::default());
    assert!(fake.trail(DEVICE_USE).is_none());

    fake.emit(DeviceV1::in_use(), &held);
    fake.change_settings([("deviceUseIndicator".to_owned(), false.into())].into());
    assert!(fake.trail(DEVICE_USE).is_none());
    assert_eq!(fake.emit(DeviceV1::in_use(), &held), 0);
}

fn tap_marker(fake: &mut Fake<Indicators>) -> String {
    let marker = fake.trail(DEVICE_USE).unwrap();
    let surface = Surface::new(Point::Collapsed, DEVICE_USE);
    fake.act(&surface, UserAct { action: marker.on, list: None, row: None, value: None });
    asked(fake, "open").last().unwrap()["target"].as_str().unwrap().to_owned()
}

#[test]
fn the_marker_opens_the_privacy_page_of_the_device_on_this_system() {
    for (system, camera, microphone) in
        [("windows", "ms-settings:privacy-webcam", "ms-settings:privacy-microphone"), ("macos", "Privacy_Camera", "Privacy_Microphone")]
    {
        let mut fake = Fake::<Indicators>::new().manifest(CARGO).system(system).start();
        fake.emit(DeviceV1::in_use(), &InUse { camera: vec!["Zoom".into()], microphone: vec![String::new()] });
        assert!(tap_marker(&mut fake).ends_with(camera));
        fake.emit(DeviceV1::in_use(), &InUse { camera: Vec::new(), microphone: vec![String::new()] });
        assert!(tap_marker(&mut fake).ends_with(microphone));
    }
}

#[test]
fn the_system_overlay_is_only_hidden_while_the_setting_is_on() {
    let mut fake = start();
    assert!(asked(&fake, "hide_system_osd").is_empty());
    fake.change_settings([("hideNativeOsd".to_owned(), true.into())].into());
    fake.change_settings([("offAlert".to_owned(), false.into())].into());
    fake.change_settings([("hideNativeOsd".to_owned(), false.into())].into());
    let asked: Vec<bool> = asked(&fake, "hide_system_osd").iter().map(|body| body["hidden"].as_bool().unwrap()).collect();
    assert_eq!(asked, [true, false]);
}

#[test]
fn the_system_overlay_is_never_hidden_on_macos_or_when_level_popup_is_off() {
    let mac = Fake::<Indicators>::new().manifest(CARGO).system("macos").setting("hideNativeOsd", true).start();
    assert!(asked(&mac, "hide_system_osd").is_empty());

    let mut win = Fake::<Indicators>::new().manifest(CARGO).setting("hideNativeOsd", true).start();
    win.change_settings([("levelPopup".to_owned(), false.into())].into());
    win.change_settings([("levelPopup".to_owned(), true.into())].into());
    let asked: Vec<bool> = asked(&win, "hide_system_osd").iter().map(|body| body["hidden"].as_bool().unwrap()).collect();
    assert_eq!(asked, [true, false, true]);
}

fn field(password: bool, own: bool) -> Option<Focused> {
    Some(Focused { kind: Kind::Edit, password, own })
}

#[test]
fn caps_lock_in_someone_elses_password_field_keeps_warning_until_either_ends() {
    let mut fake = with_caps();
    assert_eq!(fake.emit(AccessibilityV1::focused(), &field(true, false)), 0);
    fake.emit(DeviceV1::caps_lock(), &lock(true, Some(Cause::Key)));
    for (focused, warns) in [(field(true, false), true), (field(true, true), false), (field(false, false), false), (field(true, false), true), (None, false)] {
        assert_eq!(fake.emit(AccessibilityV1::focused(), &focused), 1);
        assert_eq!(fake.banner(CAPS_PASSWORD).is_some(), warns, "{focused:?}");
        if warns {
            let shown = fake.banner(CAPS_PASSWORD).unwrap();
            assert_eq!((shown.level, shown.tone, shown.ttl_ms), (Level::Urgent, Tone::Warn, 0));
        }
    }
    fake.emit(AccessibilityV1::focused(), &field(true, false));
    fake.emit(DeviceV1::caps_lock(), &lock(false, Some(Cause::Key)));
    assert!(fake.banner(CAPS_PASSWORD).is_none());
    assert_eq!(fake.emit(AccessibilityV1::focused(), &field(true, false)), 0);
}

#[test]
fn the_focus_is_not_watched_on_a_mac_or_with_the_warning_off() {
    for mut fake in [
        Fake::<Indicators>::new().manifest(CARGO).setting("capsLock", true).system("macos").start(),
        Fake::<Indicators>::new().manifest(CARGO).setting("capsLock", true).setting("passwordWarn", false).start(),
    ] {
        fake.emit(DeviceV1::caps_lock(), &lock(true, Some(Cause::Key)));
        assert_eq!(fake.emit(AccessibilityV1::focused(), &field(true, false)), 0);
    }
}

#[test]
fn clicking_the_badge_turns_caps_lock_off_only_when_that_is_allowed() {
    let surface = Surface::new(Point::Collapsed, CAPS_BADGE);
    let mut fake = with_caps();
    fake.emit(DeviceV1::caps_lock(), &lock(true, Some(Cause::Key)));
    let badge = fake.trail(CAPS_BADGE).unwrap();
    fake.act(&surface, UserAct { action: badge.on, list: None, row: None, value: None });
    assert_eq!(asked(&fake, "set_caps_lock")[0]["on"], false);
    fake.change_settings([("badgeClick".to_owned(), false.into())].into());
    assert!(fake.trail(CAPS_BADGE).unwrap().on.is_empty());
}

fn room_for(words: &str) -> u32 {
    words.chars().map(|one| if one.is_ascii() { 7 } else { 14 }).sum()
}

#[test]
fn a_display_that_cannot_be_dimmed_is_said_in_the_users_language() {
    for (locale, words) in [("zh", "调不了亮度"), ("en", "Not adjustable")] {
        let mut fake = Fake::<Indicators>::new().manifest(CARGO).locale(locale).start();
        fake.show(&widget());
        fake.emit(ScreenV1::brightness(), &brightness(0.5, true));
        let state = BrightnessState { now: None, problem: Some("no display offers its brightness to be read".to_owned()) };
        fake.emit(ScreenV1::brightness(), &state);
        let said = fake.texts(&widget());
        assert!(said.iter().any(|one| one == words), "{said:?}");
        assert!(said.iter().all(|one| !one.contains("display offers")), "{said:?}");
        let fits = words.split(' ').all(|word| room_for(word) <= 72) && room_for(words) <= 144;
        assert!(fits, "{words} does not fit two lines of the smallest card");

        fake.emit(ScreenV1::brightness(), &brightness(0.7, true));
        assert!(fake.banner(LEVELS).is_none());
        let slider = if locale == "zh" { "亮度" } else { "Brightness" };
        assert_eq!(find_slider(&fake.render(&widget()), slider), Some(70.0));
    }
}

#[test]
fn plugin_relies_on_push_watches_without_polling() {
    let mut fake = start();
    fake.pass(120_000);
    assert_eq!(fake.emit(DeviceV1::in_use(), &InUse { camera: vec!["Zoom".into()], microphone: Vec::new() }), 1);
    assert_eq!(fake.emit(AudioV1::volume(), &volume(0.5, false)), 1);
    assert_eq!(fake.emit(ScreenV1::brightness(), &brightness(0.5, true)), 1);
    assert!(fake.calls().is_empty());

    fake.change_settings([("levelPopup".to_owned(), false.into()), ("deviceUseIndicator".to_owned(), false.into())].into());
    assert_eq!(fake.emit(DeviceV1::in_use(), &InUse::default()), 0);
    assert_eq!(fake.emit(AudioV1::volume(), &volume(0.6, false)), 0);
    assert_eq!(fake.emit(ScreenV1::brightness(), &brightness(0.6, true)), 0);
    assert!(fake.calls().is_empty());
}

#[test]
fn every_surface_passes_the_shared_screen_checks() {
    for locale in LOCALES {
        let mut fake = Fake::<Indicators>::new().manifest(CARGO).locale(locale).setting("capsLock", true).start();
        fake.emit(AudioV1::volume(), &volume(0.4, false));
        fake.emit(AudioV1::volume(), &volume(0.6, false));
        fake.audit(&banner());
        fake.emit(ScreenV1::brightness(), &brightness(0.5, true));
        fake.audit(&widget());

        fake.emit(DeviceV1::in_use(), &InUse { camera: vec!["Zoom".into()], microphone: vec!["Teams".into()] });
        fake.audit(&Surface::new(Point::Collapsed, DEVICE_USE));

        fake.emit(DeviceV1::caps_lock(), &lock(true, Some(Cause::Key)));
        fake.audit(&Surface::new(Point::Collapsed, CAPS_BADGE));
        fake.audit(&Surface::new(Point::Banner, CAPS_BANNER));
        fake.emit(AccessibilityV1::focused(), &field(true, false));
        fake.audit(&Surface::new(Point::Banner, CAPS_PASSWORD));
    }
}

#[test]
fn a_mac_says_that_only_its_own_screen_can_be_dimmed() {
    for (locale, words) in [("zh", "只能调自带屏幕"), ("en", "Built-in screen only")] {
        let mut fake = Fake::<Indicators>::new().manifest(CARGO).system("macos").locale(locale).start();
        fake.show(&widget());
        let state = BrightnessState { now: None, problem: Some("no built-in display".to_owned()) };
        fake.emit(ScreenV1::brightness(), &state);
        let said = fake.texts(&widget());
        assert!(said.iter().any(|one| one == words), "{said:?}");
        assert!(room_for(words) <= 144, "{words} does not fit two lines of the smallest card");
        fake.audit(&widget());
    }
}

#[test]
fn the_caps_lock_setting_says_what_it_does_on_both_systems() {
    let manifest = CARGO.lines().find(|line| line.contains("key = \"capsLock\"")).expect("the setting");
    for words in ["切换输入法时不提示", "switching input sources with it shows nothing"] {
        assert!(manifest.contains(words), "{manifest}");
    }
}

#[test]
fn unavailable_volume_clears_slider_without_banner_and_recovers() {
    for (locale, slider, words) in [("zh", "音量", "读不到"), ("en", "Volume", "Not available")] {
        let mut fake = Fake::<Indicators>::new().manifest(CARGO).locale(locale).start();
        fake.show(&widget());
        fake.emit(AudioV1::volume(), &volume(0.6, false));
        assert_eq!(find_slider(&fake.render(&widget()), slider), Some(60.0));

        fake.slide(&widget(), slider, 75.0);
        fake.emit(AudioV1::volume(), &Volume::UNAVAILABLE);
        assert!(fake.banner(LEVELS).is_none());
        let tree = fake.render(&widget());
        assert_eq!(find_slider(&tree, slider), None);
        let said = fake.texts(&widget());
        assert!(said.iter().any(|one| one == words), "{said:?}");
        fake.audit(&widget());

        fake.emit(AudioV1::volume(), &volume(0.45, false));
        assert!(fake.banner(LEVELS).is_none());
        assert_eq!(find_slider(&fake.render(&widget()), slider), Some(45.0));

        fake.emit(AudioV1::volume(), &volume(0.55, false));
        assert!(fake.banner(LEVELS).is_some());
    }
}
