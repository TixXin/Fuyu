use crate::open::apps::{
    APPS_MAX, AppAction, AppName, AppRule, CannotAdd, Listed, add, cannot_add, cleaned, find,
};

fn rule(process: &str, name: &str, action: AppAction) -> AppRule {
    AppRule {
        action,
        ..AppRule::new(process, name)
    }
}

fn many<T: Listed>(count: usize) -> Vec<T> {
    (0..count)
        .map(|number| T::new(&format!("app{number}.exe"), ""))
        .collect()
}

#[test]
fn a_listed_app_matches_whatever_case_or_ending_the_user_typed() {
    let apps = cleaned(vec![rule("CS2", "Counter-Strike 2", AppAction::Both)]);
    let name = |process| find(&apps, process).map(|app| app.name.as_str());
    assert_eq!(name("cs2.exe"), Some("Counter-Strike 2"));
    assert_eq!(name("cs2.EXE "), Some("Counter-Strike 2"));
    assert_eq!((name("cs"), name("")), (None, None));
}

#[test]
fn a_saved_list_survives_blanks_and_doubles_and_an_unnamed_app_is_called_after_its_file() {
    let apps = cleaned(vec![
        rule("  ", "", AppAction::Both),
        rule("Steam.exe", "", AppAction::Both),
        rule("steam", "Steam 2", AppAction::Quiet),
        rule("obs64.exe", "OBS", AppAction::Tuck),
    ]);
    let kept = vec![
        rule("Steam.exe", "Steam.exe", AppAction::Both),
        rule("obs64.exe", "OBS", AppAction::Tuck),
    ];
    assert_eq!(apps, kept);
    assert_eq!(cleaned(many::<AppRule>(APPS_MAX + 5)).len(), APPS_MAX);
    assert_eq!(cleaned(many::<AppName>(APPS_MAX + 5)).len(), APPS_MAX);
}

#[test]
fn adding_an_app_already_on_the_list_leaves_the_list_as_it_was() {
    let apps: Vec<AppRule> = add(&[], "Valorant-Win64-Shipping.exe", "VALORANT");
    let wanted = rule("Valorant-Win64-Shipping.exe", "VALORANT", AppAction::Both);
    assert_eq!(apps, [wanted]);
    assert_eq!(add(&apps, "valorant-win64-shipping", ""), apps);
    assert_eq!(add(&apps, "   ", ""), apps);
}

#[test]
fn a_pasted_path_is_saved_as_the_name_of_the_program_also_when_it_was_saved_whole_before() {
    let deep = format!(" C:\\deep{}\\Player.exe ", "x".repeat(200));
    let written = [
        "C:\\Apps\\Player.exe",
        "\"C:\\My Apps\\Player.exe\"",
        "D:/Apps/Player.exe",
        "\"C:\\My Apps\\Player.exe\" /open \"D:\\a.mkv\"",
        "Player.exe /fullscreen",
        &deep,
    ];
    for written in written {
        let apps: Vec<AppName> = add(&[], written, "");
        assert_eq!(
            apps,
            [AppName::new("Player.exe", "Player.exe")],
            "{written}"
        );
    }
    let whole = "C:\\Apps\\Player.exe";
    let old = vec![
        AppName::new(whole, whole),
        AppName::new("player", "Again"),
        AppName::new("C:\\Apps\\", "C:\\Apps\\"),
        AppName::new("D:\\notes.exe", "Notes"),
    ];
    let kept = [
        AppName::new("Player.exe", "Player.exe"),
        AppName::new("notes.exe", "Notes"),
    ];
    assert_eq!(cleaned(old), kept);
}

#[test]
fn what_cannot_be_added_is_told_apart() {
    let apps = [AppName::new("player.exe", "")];
    assert_eq!(cannot_add(&apps, "C:\\Apps\\other.exe"), None);
    assert_eq!(cannot_add(&apps, "other"), None);
    for written in [
        "C:\\Apps\\",
        "\"\"",
        "play*.exe",
        "C:\\Desktop\\Player.lnk",
        "/Applications/Player.app",
    ] {
        assert_eq!(
            cannot_add(&apps, written),
            Some(CannotAdd::Unusable),
            "{written}"
        );
    }
    assert_eq!(
        cannot_add(&apps, "C:\\Apps\\PLAYER.exe"),
        Some(CannotAdd::Listed)
    );
    let full = many::<AppName>(APPS_MAX);
    assert_eq!(cannot_add(&full, "other.exe"), Some(CannotAdd::Full));
    assert_eq!(cannot_add(&full, "app3.exe"), Some(CannotAdd::Listed));
}
