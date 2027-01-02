use std::sync::{Arc, Mutex};

use app_kernel::Preferences;
use app_kit::{Lang, Spec, Theme, Tone, form::Control, form::Field, install};
use fuyu_system_desktop::permission::{
    ACCESSIBILITY, AUTOMATION, KEYCHAIN, MICROPHONE, NAMES, PASTEBOARD, SCREEN_RECORDING, State,
};
use gpui::{Role, TestAppContext};

use super::{
    lock,
    source::{Said, facts},
    screen::{has, press, show_with, wait},
};
use crate::{
    Desk, Facts, Grants, News, Source, Target, Tell, Updater, Watching, pages::PERMISSIONS,
    permissions,
};

const PAGE: &str = "System permissions";
const OPEN: &str = "Open System Settings";

fn with(granted: &[(&'static str, State)]) -> Facts {
    Facts {
        permissions: permissions::heard(granted.to_vec()),
        ..facts()
    }
}

fn rows(granted: &[(&'static str, State)], lang: Lang) -> Vec<Field> {
    permissions::sections(&permissions::heard(granted.to_vec()), lang)
        .into_iter()
        .flat_map(|section| section.fields)
        .filter(|field| field.key.starts_with(permissions::PREFIX))
        .collect()
}

fn says(field: &Field) -> (String, Option<Tone>) {
    match &field.control {
        Control::Status { text, tone } => (text.to_string(), Some(*tone)),
        Control::Button { label, .. } => (label.to_string(), None),
        _ => panic!("neither words nor a button"),
    }
}

#[test]
fn only_a_missing_permission_has_a_button_and_every_row_says_how_it_stands() {
    let granted = [
        (ACCESSIBILITY, State::Granted),
        (SCREEN_RECORDING, State::Missing),
        (AUTOMATION, State::Unknown),
    ];
    for (lang, allowed, open, asks, lacking, reopen) in [
        (
            Lang::Zh,
            "已允许",
            "去系统设置",
            "用到时系统会问",
            "现在没有允许。没有它用不了：截图",
            "重开浮屿",
        ),
        (
            Lang::En,
            "Allowed",
            OPEN,
            "macOS asks when needed",
            "Not allowed. Needed for screenshots",
            "reopen Fuyu",
        ),
    ] {
        let rows = rows(&granted, lang);
        let said: Vec<_> = rows.iter().map(says).collect();
        assert_eq!(
            said,
            [
                (allowed.to_owned(), Some(Tone::Good)),
                (open.to_owned(), None),
                (asks.to_owned(), Some(Tone::Dim)),
            ]
        );
        assert!(rows[1].help.starts_with(lacking), "{}", rows[1].help);
        assert!(rows[1].help.contains(reopen), "{}", rows[1].help);
        assert!(!rows[0].help.is_empty() && !rows[0].help.contains(reopen));
        assert!(rows.iter().all(|row| !row.changed()));
    }
}

#[test]
fn nothing_is_claimed_about_a_permission_before_the_system_answers() {
    for (lang, checking, again) in [
        (Lang::Zh, "正在检查…", "重新检查"),
        (Lang::En, "Checking...", "Check again"),
    ] {
        let waiting = permissions::unasked();
        let said = |standing: &[crate::Standing]| -> Vec<_> {
            let sections = permissions::sections(standing, lang);
            sections.iter().flat_map(|section| &section.fields).map(says).collect()
        };
        let before = said(&waiting);
        assert_eq!(before.len(), NAMES.len() + 1);
        assert!(before.iter().all(|(text, tone)| text == checking && *tone == Some(Tone::Dim)));
        let after = said(&permissions::heard(vec![(ACCESSIBILITY, State::Granted)]));
        assert_eq!(after.last(), Some(&(again.to_owned(), None)));
    }
}

#[test]
fn every_permission_has_a_row_of_its_own_in_both_languages() {
    let all: Vec<_> = NAMES.map(|name| (name, State::Missing)).to_vec();
    let (zh, en) = (rows(&all, Lang::Zh), rows(&all, Lang::En));
    assert_eq!((zh.len(), en.len()), (NAMES.len(), NAMES.len()));
    for ((zh, en), name) in zh.iter().zip(&en).zip(NAMES) {
        assert_eq!(zh.key, format!("permission/{name}"));
        assert_ne!(zh.title, en.title);
        assert_ne!(zh.help, en.help);
    }
    assert!(permissions::sections(&[], Lang::Zh).is_empty());
}

#[test]
fn a_missing_permission_says_what_to_do_when_fuyu_is_not_on_the_list() {
    let missing = [ACCESSIBILITY, SCREEN_RECORDING, PASTEBOARD, MICROPHONE].map(|name| (name, State::Missing));
    let granted = missing.map(|(name, _)| (name, State::Granted));
    for (lang, not_listed) in [
        (Lang::Zh, "列表里没有浮屿"),
        (Lang::En, "If Fuyu is not on the list"),
    ] {
        for row in rows(&missing, lang) {
            assert!(row.help.contains(not_listed), "{}", row.help);
        }
        for row in rows(&granted, lang) {
            assert!(!row.help.contains(not_listed), "{}", row.help);
        }
    }
}

#[test]
fn microphone_row_names_who_needs_it_in_both_languages() {
    for (lang, title, needed) in [
        (Lang::Zh, "麦克风", "录音"),
        (Lang::En, "Microphone", "microphone"),
    ] {
        let found = rows(&[(MICROPHONE, State::Missing)], lang);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].key, "permission/microphone");
        assert_eq!(found[0].title, title);
        assert!(found[0].help.contains(needed), "{}", found[0].help);
    }
}

struct System(Mutex<Vec<String>>, State);

impl Grants for System {
    fn state(&self, name: &str) -> State {
        match name {
            PASTEBOARD => State::NotNeeded,
            KEYCHAIN => State::Unknown,
            _ => self.1,
        }
    }

    fn open(&self, name: &str) -> Result<(), String> {
        lock(&self.0).push(name.to_owned());
        Ok(())
    }

    fn watch(&self, tell: Tell) -> Watching {
        tell();
        Box::new(())
    }
}

#[test]
fn the_desk_lists_what_this_system_has_and_nothing_where_none_is_needed() {
    let path = std::env::temp_dir().join(format!("fuyu-permissions-{}.json", std::process::id()));
    let kept = || Preferences::open(path.clone()).0;
    let desk = Desk::new(kept());
    assert!(desk.facts().permissions.is_empty());
    assert!(desk.open_permission(ACCESSIBILITY).is_err());
    let heard = Arc::new(Mutex::new(0));
    let tell = || -> Tell {
        let heard = Arc::clone(&heard);
        Box::new(move || *lock(&heard) += 1)
    };
    assert!(desk.watch_permissions(tell()).is_none());
    let system = Arc::new(System(Mutex::default(), State::Missing));
    desk.permissions_ready(system.clone());
    let listed = desk.facts().permissions;
    assert_eq!(listed.len(), NAMES.len() - 1);
    assert!(listed.iter().all(|(name, _)| *name != PASTEBOARD));
    #[cfg(target_os = "macos")]
    {
        let told = || desk.fresh_facts().facts.permissions;
        assert!(told().iter().all(|(_, state)| state.is_none()));
        assert!(desk.slow_permissions().is_some());
        assert!(told().iter().all(|(_, state)| state.is_some()));
    }
    desk.open_permission(ACCESSIBILITY).unwrap();
    assert_eq!(*lock(&system.0), [ACCESSIBILITY]);
    assert!(desk.watch_permissions(tell()).is_some());
    assert_eq!(*lock(&heard), 1);

    struct Windows;
    impl Grants for Windows {
        fn state(&self, _: &str) -> State {
            State::NotNeeded
        }

        fn open(&self, _: &str) -> Result<(), String> {
            Err("no such page".into())
        }

        fn watch(&self, _: Tell) -> Watching {
            Box::new(())
        }
    }
    let desk = Desk::new(kept());
    desk.permissions_ready(Arc::new(Windows));
    assert!(desk.facts().permissions.is_empty());
}

#[test]
fn the_news_of_updates_is_read_without_asking_about_permissions() {
    struct Beta;
    impl Updater for Beta {
        fn news(&self) -> News {
            News { beta: true, ..News::default() }
        }

        fn pick(&self, _: Option<String>) {}

        fn take_betas(&self, _: bool) -> Result<(), String> {
            Ok(())
        }
    }

    struct Unasked;
    impl Grants for Unasked {
        fn state(&self, name: &str) -> State {
            panic!("{name} was asked about")
        }

        fn open(&self, _: &str) -> Result<(), String> {
            Ok(())
        }

        fn watch(&self, _: Tell) -> Watching {
            Box::new(())
        }
    }

    let path = std::env::temp_dir().join(format!("fuyu-news-{}.json", std::process::id()));
    let desk = Desk::new(Preferences::open(path).0);
    desk.permissions_ready(Arc::new(Unasked));
    assert_eq!(desk.news(), None);
    desk.updates_ready(Arc::new(Beta));
    assert_eq!(desk.news(), Some(News { beta: true, ..News::default() }));
}

#[gpui::test]
fn the_button_opens_the_page_of_the_permission_that_is_missing(cx: &mut TestAppContext) {
    let granted = [
        (ACCESSIBILITY, State::Granted),
        (SCREEN_RECORDING, State::Missing),
    ];
    let (told, _, cx) = show_with(cx, with(&granted), Target::Page(PERMISSIONS), 980.0);
    assert!(has(cx, "Allowed"));
    press(cx, Role::Button, OPEN);
    assert_eq!(told.take(), [Said::Permission(SCREEN_RECORDING.into())]);
    *lock(&told.refuses) = true;
    wait(cx);
    press(cx, Role::Button, OPEN);
    assert!(has(cx, "It did not work. The disk is full"));
}

#[gpui::test]
fn the_state_can_be_asked_for_again_without_leaving_the_page(cx: &mut TestAppContext) {
    let granted = [(ACCESSIBILITY, State::Missing)];
    let (told, _, cx) = show_with(cx, with(&granted), Target::Page(PERMISSIONS), 980.0);
    lock(&told.facts).permissions = vec![(ACCESSIBILITY, Some(State::Granted))];
    assert!(has(cx, OPEN) && !has(cx, "Allowed"));
    press(cx, Role::Button, "Check again");
    assert!(has(cx, "Allowed") && has(cx, "Check again") && !has(cx, "Checking..."));
}

#[gpui::test]
fn coming_back_from_the_system_settings_shows_the_new_state(cx: &mut TestAppContext) {
    let granted = [(ACCESSIBILITY, State::Missing)];
    let (told, _, cx) = show_with(cx, with(&granted), Target::Page(PERMISSIONS), 980.0);
    assert!(has(cx, OPEN) && !has(cx, "Allowed"));
    lock(&told.facts).permissions = vec![(ACCESSIBILITY, Some(State::Granted))];
    cx.deactivate_window();
    cx.run_until_parked();
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    assert!(!has(cx, OPEN) && has(cx, "Allowed"));
}

#[gpui::test]
fn the_open_page_speaks_the_language_that_was_just_chosen(cx: &mut TestAppContext) {
    let granted = [
        (ACCESSIBILITY, State::Granted),
        (SCREEN_RECORDING, State::Missing),
    ];
    let (told, _, cx) = show_with(cx, with(&granted), Target::Page(PERMISSIONS), 980.0);
    assert!(has(cx, OPEN) && has(cx, "Allowed"));
    let spec = Spec {
        lang: Lang::Zh,
        ..Spec::default()
    };
    cx.update(|window, cx| {
        install(Theme::new(&spec), cx);
        window.refresh();
    });
    cx.run_until_parked();
    assert!(has(cx, "系统权限") && has(cx, "已允许") && !has(cx, OPEN) && !has(cx, "Allowed"));
    press(cx, Role::Button, "去系统设置");
    assert_eq!(told.take(), [Said::Permission(SCREEN_RECORDING.into())]);
}

#[gpui::test]
fn a_change_is_shown_while_the_window_stays_behind_the_system_settings(cx: &mut TestAppContext) {
    let granted = [(ACCESSIBILITY, State::Missing)];
    let (told, _, cx) = show_with(cx, with(&granted), Target::Page(PERMISSIONS), 980.0);
    cx.deactivate_window();
    cx.run_until_parked();
    lock(&told.facts).permissions = vec![(ACCESSIBILITY, Some(State::Granted))];
    lock(&told.listener).as_ref().expect("somebody listens")();
    cx.run_until_parked();
    assert!(!has(cx, OPEN) && has(cx, "Allowed"));
}

#[gpui::test]
fn only_the_page_of_the_permissions_listens_for_changes(cx: &mut TestAppContext) {
    let granted = [(ACCESSIBILITY, State::Missing)];
    let (told, _, cx) = show_with(cx, with(&granted), Target::Overview, 980.0);
    let listens = || lock(&told.listener).is_some();
    assert!(!listens());
    press(cx, Role::Tab, "General");
    for _ in 0..2 {
        press(cx, Role::Tab, PAGE);
        assert!(listens());
        press(cx, Role::Tab, "Network");
        assert!(!listens());
    }
    press(cx, Role::Tab, PAGE);
    assert!(listens());
    cx.update(|window, _| window.remove_window());
    cx.run_until_parked();
    assert!(!listens());
}

#[gpui::test]
fn where_nothing_has_to_be_granted_the_page_says_so_and_search_finds_no_permission(cx: &mut TestAppContext) {
    let (told, shown, cx) = show_with(cx, with(&[]), Target::Page(PERMISSIONS), 980.0);
    assert!(has(cx, "This computer needs no extra permissions"));
    let found = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| shown.update(cx, |shown, _| {
            shown.finds("accessibility").iter().any(|(page, _, _)| page == PERMISSIONS)
        }))
    };
    assert!(!found(cx));
    lock(&told.facts).permissions = vec![(ACCESSIBILITY, Some(State::Missing))];
    cx.update(|_, cx| shown.update(cx, |shown, cx| shown.reload(cx)));
    cx.run_until_parked();
    assert!(found(cx) && has(cx, "Open System Settings"));
}
