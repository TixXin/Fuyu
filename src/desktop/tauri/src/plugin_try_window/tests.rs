use super::placement::{fit, place, Rect};
use super::{clean_title, valid_id, window_url};

const WORK: Rect = Rect { x: 0.0, y: 0.0, width: 1920.0, height: 1040.0 };

#[test]
fn only_a_64_character_lowercase_hex_id_opens_a_try_window() {
    assert!(valid_id(&"ab".repeat(32)));
    assert!(!valid_id(&"AB".repeat(32)));
    assert!(!valid_id(&"ab".repeat(31)));
    assert!(!valid_id(&format!("{}/x", "a".repeat(62))));
    assert!(!valid_id("../../data/plugins.yml"));
}

#[test]
fn the_window_url_carries_the_package_and_a_known_theme_only() {
    let id = "0f".repeat(32);
    assert_eq!(window_url(&id, "light", "天气"), format!("index.html?window=plugin-try&id={id}&theme=light&title=%E5%A4%A9%E6%B0%94"));
    assert_eq!(window_url(&id, "dark&x=1", "a&window=settings"), format!("index.html?window=plugin-try&id={id}&theme=dark&title=a%26window%3Dsettings"));
}

#[test]
fn titles_drop_control_characters_and_are_capped() {
    assert_eq!(clean_title("  试用 天气\n"), "试用 天气");
    assert_eq!(clean_title("\u{7}"), "Fuyu");
    assert_eq!(clean_title(&"a".repeat(500)).chars().count(), 120);
}

#[test]
fn the_window_fits_the_screen_but_never_below_its_minimum() {
    assert_eq!(fit((440.0, 640.0), (320.0, 360.0), WORK, 1.0), (440.0, 640.0));
    assert_eq!(fit((440.0, 640.0), (320.0, 360.0), Rect { height: 600.0, ..WORK }, 1.0), (440.0, 552.0));
    assert_eq!(fit((440.0, 640.0), (320.0, 360.0), Rect { height: 1300.0, ..WORK }, 2.0), (440.0, 602.0));
    assert_eq!(fit((440.0, 640.0), (320.0, 360.0), Rect { width: 300.0, height: 300.0, ..WORK }, 1.0), (320.0, 360.0));
}

#[test]
fn the_window_sits_centred_over_the_settings_window_and_stays_on_its_screen() {
    let settings = Rect { x: 400.0, y: 100.0, width: 1000.0, height: 800.0 };
    assert_eq!(place(settings, WORK, (440.0, 640.0)), (680, 180));
    let off_right = Rect { x: 1700.0, ..settings };
    assert_eq!(place(off_right, WORK, (440.0, 640.0)), (1480, 180));
    let second_screen = Rect { x: 1920.0, y: -200.0, width: 1280.0, height: 1000.0 };
    assert_eq!(place(Rect { x: 1900.0, y: -300.0, ..settings }, second_screen, (440.0, 640.0)), (2180, -200));
    assert_eq!(place(settings, Rect { width: 300.0, ..WORK }, (440.0, 640.0)), (0, 180));
}
