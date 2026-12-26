use system_indicators::model::caps::{self, Config, Mode, Source};
use system_indicators::model::device::{self, Device, Holders};
use system_indicators::model::levels::{self, Change, Hold, Icon, Island, Levels};

#[test]
fn the_icon_says_silent_at_zero_or_muted_and_small_under_half() {
    let volume = |percent, muted| levels::icon(Change::Volume { percent, muted });
    assert_eq!(volume(0, false), Icon::Muted);
    assert_eq!(volume(80, true), Icon::Muted);
    assert_eq!(volume(49, false), Icon::Quiet);
    assert_eq!(volume(50, false), Icon::Loud);
    assert_eq!(levels::icon(Change::Brightness { percent: 0 }), Icon::Brightness);
}

#[test]
fn nothing_pops_up_over_an_open_tucked_or_quiet_island() {
    let resting = Island {
        collapsed: true,
        tucked: false,
        quiet: false,
    };
    assert!(levels::pops_up(resting));
    assert!(!levels::pops_up(Island { collapsed: false, ..resting }));
    assert!(!levels::pops_up(Island { tucked: true, ..resting }));
    assert!(!levels::pops_up(Island { quiet: true, ..resting }));
}

#[test]
fn a_late_system_report_does_not_pull_a_dragged_slider_back() {
    let mut volume = Hold::new(levels::VOLUME_SETTLE_MS);
    volume.drag(true, 1_000);
    assert!(volume.held(60_000));
    volume.drag(false, 60_000);
    assert!(volume.held(60_299));
    assert!(!volume.held(60_300));

    let mut brightness = Hold::new(levels::BRIGHTNESS_SETTLE_MS);
    brightness.drag(true, 1_000);
    assert!(brightness.held(60_000));
    brightness.drag(false, 60_000);
    assert!(brightness.held(60_799));
    assert!(!brightness.held(60_800));

    let current = Levels {
        volume: Some(70),
        muted: false,
        brightness: Some(40),
    };
    let report = Change::Volume {
        percent: 10,
        muted: true,
    };
    assert_eq!(levels::apply(current, report, true, false), Levels { muted: true, ..current });
    assert_eq!(
        levels::apply(current, report, false, false),
        Levels {
            volume: Some(10),
            muted: true,
            ..current
        }
    );
    assert_eq!(levels::apply(current, Change::Brightness { percent: 5 }, false, true), current);
}

#[test]
fn caps_lock_only_flashes_for_a_real_key_press() {
    let config = Config::default();
    assert!(caps::flashes(true, Source::Key, config));
    assert!(!caps::flashes(true, Source::Wake, config));
    assert!(!caps::flashes(true, Source::Key, Config { mode: Mode::Badge, ..config }));
    assert!(!caps::flashes(false, Source::Key, Config { off_alert: false, ..config }));
    assert!(!caps::shows_badge(true, Config { mode: Mode::Flash, ..config }));
    assert_eq!((caps::alert_ms(true), caps::alert_ms(false)), (1500, 900));
}

#[test]
fn a_mac_never_gets_the_windows_only_reminders() {
    let config = Config {
        num_lock: true,
        ..Config::default()
    };
    assert!(caps::flashes_num_lock(true, Source::Key, config, false));
    assert!(!caps::flashes_num_lock(true, Source::Key, config, true));
    assert!(caps::warns_password(true, true, config, false));
    assert!(!caps::warns_password(true, true, config, true));
    assert!(levels::hides_native_osd(true, false, false));
    assert!(!levels::hides_native_osd(true, true, false));
}

#[test]
fn camera_and_microphone_are_marked_while_any_app_holds_them_even_unnamed() {
    assert!(device::in_use(&Holders::default()).is_empty());
    let holders = Holders {
        camera: vec![String::new()],
        microphone: Vec::new(),
    };
    assert_eq!(device::in_use(&holders), vec![Device::Camera]);
}
