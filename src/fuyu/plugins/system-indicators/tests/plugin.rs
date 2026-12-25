use fuyu_plugin::api::UserAct;
use fuyu_plugin::fake::{Fake, assert_texts};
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
    Volume { level, muted }
}

fn lock(on: bool, cause: Option<Cause>) -> LockState {
    LockState { on, cause }
}

fn asked(fake: &Fake<Indicators>, method: &str) -> Vec<Value> {
    fake.calls().iter().filter(|call| call.method == method).map(|call| call.body.clone()).collect()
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
fn dragging_in_the_banner_keeps_it_up_and_brightness_that_cannot_be_set_is_only_shown() {
    let mut fake = start();
    let state = |level, settable| BrightnessState { now: Some(Brightness { level, settable }), problem: None };
    fake.emit(ScreenV1::brightness(), &state(0.5, true));
    fake.emit(ScreenV1::brightness(), &state(0.6, true));
    fake.slide(&banner(), "亮度", 80.0);
    assert_eq!(fake.banner(LEVELS).unwrap().title, "亮度 80%");
    assert_eq!(asked(&fake, "set_brightness").len(), 1);

    fake.pass(1_000);
    fake.emit(ScreenV1::brightness(), &state(0.3, false));
    let shown = fake.banner(LEVELS).unwrap();
    assert!(matches!(shown.content.as_deref(), Some(fuyu_plugin::view::Node::Progress(_))));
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
    fake.emit(DeviceV1::caps_lock(), &lock(true, Some(Cause::Key)));
    assert_eq!(fake.banner(CAPS_BANNER).unwrap().ttl_ms, 1500);
    fake.emit(DeviceV1::caps_lock(), &lock(false, Some(Cause::Key)));
    assert_eq!(fake.banner(CAPS_BANNER).unwrap().ttl_ms, 900);
}

#[test]
fn caps_lock_is_not_watched_until_it_is_turned_on_and_stops_when_turned_off() {
    let mut fake = start();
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
    let held = InUse { camera: vec!["Zoom".into()], microphone: vec![String::new()] };
    fake.emit(DeviceV1::in_use(), &held);
    let name = fake.trail(DEVICE_USE).unwrap().name;
    assert_eq!(name, "Zoom 正在使用摄像头，点击打开隐私设置 · 麦克风正在使用，点击打开隐私设置");
    fake.emit(DeviceV1::in_use(), &InUse::default());
    assert!(fake.trail(DEVICE_USE).is_none());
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
        let state = BrightnessState { now: None, problem: Some("no display offers its brightness to be read".to_owned()) };
        fake.emit(ScreenV1::brightness(), &state);
        let said = fake.texts(&widget());
        assert!(said.iter().any(|one| one == words), "{said:?}");
        assert!(said.iter().all(|one| !one.contains("display offers")), "{said:?}");
        let fits = words.split(' ').all(|word| room_for(word) <= 72) && room_for(words) <= 144;
        assert!(fits, "{words} does not fit two lines of the smallest card");
    }
}
