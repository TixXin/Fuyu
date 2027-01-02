use std::fs;

use futures::channel::mpsc::unbounded;

use super::*;

#[test]
fn the_last_page_is_there_the_next_time() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("settings.json");
    let last = Tastes::open(path.clone(), unbounded().0).last_page();
    assert_eq!(last.read(), None);
    last.save();
    last.note("one".into());
    last.clone().note("two".into());
    last.save();
    assert_eq!(Tastes::open(path, unbounded().0).last_page().read().as_deref(), Some("two"));
}

#[test]
fn a_position_is_kept_and_can_be_forgotten() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("settings.json");
    let place = Position { x: 40, y: 90, edge: None, along: None, taskbar: false, screen: None };
    let position = Tastes::open(path.clone(), unbounded().0).position();
    position.note(Some(place));
    position.save();
    assert_eq!(Tastes::open(path.clone(), unbounded().0).position().read().flatten(), Some(place));
    position.note(None);
    position.save();
    assert_eq!(Tastes::open(path, unbounded().0).position().read().flatten(), None);
}

#[test]
fn dismissed_taskbar_strips_persist_across_restarts() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("settings.json");
    let dismissed = Tastes::open(path.clone(), unbounded().0).taskbar_dismissed();
    assert_eq!(dismissed.read(), None);
    dismissed.note(["@a/one#strip".into()].into());
    dismissed.save();
    assert_eq!(
        Tastes::open(path, unbounded().0).taskbar_dismissed().read(),
        Some(["@a/one#strip".into()].into())
    );
}

#[test]
fn what_was_chosen_is_there_the_next_time_and_tells_the_island() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("settings.json");
    let (events, mut inbox) = unbounded();
    let tastes = Tastes::open(path.clone(), events.clone());
    assert_eq!(tastes.island(), IslandSettings::default());
    let chosen = IslandSettings { arrows: !IslandSettings::default().arrows, ..IslandSettings::default() };
    tastes.0.set(ISLAND, &chosen).unwrap();
    assert!(matches!(inbox.try_recv(), Ok(Event::Tastes)));
    tastes.0.set(LOOK, &LookSettings { accent: Some(1), ..LookSettings::default() }).unwrap();
    assert!(matches!(inbox.try_recv(), Ok(Event::Look)));
    assert_eq!(tastes.look().accent, Some(1));
    tastes.0.set("other", &1).unwrap();
    assert!(inbox.try_recv().is_err());
    assert_eq!(Tastes::open(path, events).island(), chosen);
}

#[test]
fn what_the_settings_window_writes_reaches_the_island() {
    let folder = tempfile::tempdir().unwrap();
    let (events, mut inbox) = unbounded();
    let tastes = Tastes::open(folder.path().join("settings.json"), events);
    let chosen = IslandSettings { arrows: !IslandSettings::default().arrows, ..IslandSettings::default() };
    app_shell_settings::Source::set_island(&app_shell_settings::Desk::new(tastes.kept()), &chosen).unwrap();
    assert!(matches!(inbox.try_recv(), Ok(Event::Tastes)));
    assert_eq!(tastes.island(), chosen);
}

#[test]
fn the_language_is_known_before_anything_else_is_open() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("settings.json");
    assert_eq!(language_in(&path), Language::System);
    let (events, mut inbox) = unbounded();
    let tastes = Tastes::open(path.clone(), events);
    app_shell_settings::Source::set_language(&app_shell_settings::Desk::new(tastes.kept()), Language::English).unwrap();
    assert!(matches!(inbox.try_recv(), Ok(Event::Language)));
    assert_eq!((tastes.language(), language_in(&path)), (Language::English, Language::English));
    for odd in [r#"{"language":"klingon"}"#, r#"{"language":5}"#, "{", "[]"] {
        fs::write(&path, odd).unwrap();
        assert_eq!(language_in(&path), Language::System, "{odd}");
    }
}

#[test]
fn a_part_that_makes_no_sense_is_left_alone() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("settings.json");
    let odd = r#"{"island":{"arrows":"perhaps"}}"#;
    fs::write(&path, odd).unwrap();
    assert_eq!(Tastes::open(path.clone(), unbounded().0).island(), IslandSettings::default());
    assert_eq!(fs::read_to_string(&path).unwrap(), odd);
}

#[test]
fn tray_settings_persist_clean_up_and_notify_on_change() {
    use app_shell_core::tray::TrayStyle;

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("settings.json");
    let (events, mut inbox) = unbounded();
    let tastes = Tastes::open(path.clone(), events);
    assert_eq!(tastes.tray(), TraySettings::default());

    let chosen = TraySettings {
        visible: false,
        style: TrayStyle::Compact,
        cards: vec!["one".into(), " ".into(), "one".into(), "two".into()],
    };
    app_shell_settings::Source::set_tray(&app_shell_settings::Desk::new(tastes.kept()), &chosen).unwrap();
    assert!(matches!(inbox.try_recv(), Ok(Event::TraySettings)));
    let expected = TraySettings { visible: false, style: TrayStyle::Compact, cards: vec!["one".into(), "two".into()] };
    assert_eq!(tastes.tray(), expected);
    assert_eq!(Tastes::open(path, unbounded().0).tray(), expected);

    let odd_path = folder.path().join("odd.json");
    let odd = r#"{"tray":"broken"}"#;
    fs::write(&odd_path, odd).unwrap();
    assert_eq!(Tastes::open(odd_path.clone(), unbounded().0).tray(), TraySettings::default());
    assert_eq!(fs::read_to_string(&odd_path).unwrap(), odd);
}

#[cfg(target_os = "macos")]
#[test]
fn mac_settings_saved_by_the_settings_window_reach_the_island() {
    use app_shell_core::open::haptic::Strength;
    let folder = tempfile::tempdir().unwrap();
    let (events, mut inbox) = unbounded();
    let tastes = Tastes::open(folder.path().join("settings.json"), events);
    assert_eq!(tastes.mac(), app_shell_settings::MacSettings::default());
    let chosen = app_shell_settings::MacSettings {
        hover_haptic: true,
        hover_haptic_strength: Strength::Strong,
        space_sweep: false,
        space_number: false,
    };
    app_shell_settings::Source::set_mac(&app_shell_settings::Desk::new(tastes.kept()), &chosen).unwrap();
    assert!(matches!(inbox.try_recv(), Ok(Event::Mac)));
    assert_eq!(tastes.mac(), chosen);
}
