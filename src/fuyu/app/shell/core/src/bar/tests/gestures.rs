use crate::bar::gestures::{BarGestures, Gesture, WHEEL_GAP_MS, WheelGesture};

fn command(plugin: &str, command: &str) -> Gesture {
    Gesture::Command {
        plugin: plugin.to_owned(),
        command: command.to_owned(),
    }
}

#[test]
fn nothing_is_bound_at_first_and_what_makes_no_sense_does_nothing() {
    let read = |text: &str| serde_json::from_str::<BarGestures>(text).unwrap();
    assert_eq!(read("{}"), BarGestures::default());
    let given = read(
        r#"{"double_click":"toggle-expand","middle_click":"command:@alice/demo:ping",
            "wheel_up":"command:bad-no-colon","wheel_down":"unknown-builtin"}"#,
    );
    let meant = BarGestures {
        double_click: Gesture::Toggle,
        middle_click: command("@alice/demo", "ping"),
        ..BarGestures::default()
    };
    assert_eq!(given, meant);
    let nested = Gesture::from_name("command:@a/b:run:nested");
    assert_eq!(nested, command("@a/b", "run:nested"));
    assert_eq!(Gesture::from_name("command::empty"), Gesture::Nothing);
    assert_eq!(command("@a/b", "go").name(), "command:@a/b:go");
}

#[test]
fn every_choice_is_kept_as_it_was_written() {
    let names = [
        "none",
        "toggle-expand",
        "media-play-pause",
        "media-previous",
        "media-next",
        "open-search",
        "screenshot",
        "volume-up",
        "volume-down",
        "command:@fuyu/weather:refresh",
    ];
    for name in names {
        assert_eq!(Gesture::from_name(name).name(), name);
    }
}

#[test]
fn the_wheel_ignores_a_tremble_and_does_not_repeat_at_once() {
    let gestures = BarGestures {
        wheel_up: Gesture::VolumeUp,
        wheel_down: Gesture::VolumeDown,
        ..BarGestures::default()
    };
    let mut wheel = WheelGesture::default();
    let mut turn = |down, now| wheel.turned(down, &gestures, now).cloned();
    assert_eq!(turn(1.5, 1_000.0), None);
    assert_eq!(turn(-2.0, 1_010.0), None);
    assert_eq!(turn(-24.0, 1_020.0), Some(Gesture::VolumeUp));
    assert_eq!(turn(-24.0, 1_100.0), None);
    assert_eq!(turn(30.0, 1_200.0), None);
    let later = 1_020.0 + WHEEL_GAP_MS;
    assert_eq!(turn(30.0, later), Some(Gesture::VolumeDown));
    wheel.reset();
    let again = wheel.turned(-10.0, &gestures, 1_250.0);
    assert_eq!(again, Some(&Gesture::VolumeUp));
}
