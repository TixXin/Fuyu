use std::sync::{Arc, Mutex};

use app_kernel::Preferences;
use app_kit::{Lang, form::Control};
use gpui::{Role, TestAppContext, VisualTestContext, accesskit::Toggled};

use super::{
    lock,
    source::{Said, facts},
    screen::{has, nodes, press, show_with},
};
use crate::{AtLogin, Desk, Facts, LoginItem, Source, Target, Word, pages::GENERAL, startup};

const ROW: &str = "Open Fuyu when you sign in";

fn with(at_login: Option<AtLogin>) -> Facts {
    Facts {
        at_login,
        ..facts()
    }
}

fn is_on(cx: &mut VisualTestContext) -> bool {
    let all = nodes(cx);
    let switch = all
        .iter()
        .find(|node| node.role() == Role::Switch && node.label() == Some(ROW));
    switch.is_some_and(|switch| switch.toggled() == Some(Toggled::True))
}

#[test]
fn the_switch_is_on_only_when_this_copy_really_opens_at_login() {
    assert!(startup::sections(None, Lang::Zh).is_empty());
    let row = |now| {
        startup::sections(Some(now), Lang::Zh)
            .remove(0)
            .fields
            .remove(0)
    };
    let on = |now| matches!(row(now).control, Control::Toggle(true));
    assert!(on(AtLogin::On));
    assert!(!on(AtLogin::Off) && !on(AtLogin::Blocked) && !on(AtLogin::Elsewhere));
    let usual = row(AtLogin::Off).help;
    assert_eq!(row(AtLogin::On).help, usual);
    assert_ne!(row(AtLogin::Blocked).help, usual);
    assert!(row(AtLogin::Elsewhere).help.contains("另一份浮屿"));
    assert!(row(AtLogin::On).changed() && !row(AtLogin::Blocked).changed());
}

#[gpui::test]
fn turning_it_on_reaches_the_system_and_what_is_true_is_read_back(cx: &mut TestAppContext) {
    let facts = with(Some(AtLogin::Off));
    let (told, _, cx) = show_with(cx, facts, Target::Page(GENERAL), 980.0);
    assert!(!is_on(cx));
    press(cx, Role::Switch, ROW);
    assert_eq!(told.take(), [Said::AtLogin(true)]);
    assert!(!is_on(cx));
    lock(&told.facts).at_login = Some(AtLogin::On);
    press(cx, Role::Switch, ROW);
    assert!(is_on(cx));
}

#[gpui::test]
fn a_refusal_is_said_and_the_switch_goes_back(cx: &mut TestAppContext) {
    let facts = with(Some(AtLogin::Elsewhere));
    let (told, _, cx) = show_with(cx, facts, Target::Page(GENERAL), 980.0);
    *lock(&told.refuses) = true;
    press(cx, Role::Button, "Use this copy");
    let why = if cfg!(target_os = "macos") { Word::LoginFailedMac } else { Word::LoginFailed };
    assert!(has(cx, &format!("Startup · {} · Now set to Another copy", why.text(Lang::En))));
}

#[gpui::test]
fn coming_back_from_the_system_settings_shows_what_was_changed_there(cx: &mut TestAppContext) {
    let facts = with(Some(AtLogin::Blocked));
    let (told, _, cx) = show_with(cx, facts, Target::Page(GENERAL), 980.0);
    for (there, on) in [(AtLogin::On, true), (AtLogin::Blocked, false)] {
        lock(&told.facts).at_login = Some(there);
        cx.deactivate_window();
        cx.run_until_parked();
        assert_ne!(is_on(cx), on);
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        assert_eq!(is_on(cx), on);
    }
}

#[gpui::test]
fn a_copy_that_cannot_open_at_login_has_no_such_row(cx: &mut TestAppContext) {
    let (told, shown, cx) = show_with(cx, with(None), Target::Page(GENERAL), 980.0);
    assert!(!has(cx, "Reload") && has(cx, "Unavailable for this copy") && has(cx, "App language"));
    assert!(!nodes(cx).iter().any(|node| node.role() == Role::Switch && node.label() == Some(ROW)));
    lock(&told.facts).at_login = Some(AtLogin::Off);
    cx.update(|_, cx| shown.update(cx, |shown, cx| shown.reload(cx)));
    cx.run_until_parked();
    assert!(has(cx, ROW));
}

struct Item(Mutex<AtLogin>);

impl LoginItem for Item {
    fn now(&self) -> Option<AtLogin> {
        Some(*lock(&self.0))
    }

    fn set(&self, on: bool) -> Result<(), String> {
        *lock(&self.0) = if on { AtLogin::On } else { AtLogin::Off };
        Ok(())
    }
}

#[test]
fn the_desk_asks_the_login_item_even_before_the_plugins_run() {
    let path = std::env::temp_dir().join(format!("fuyu-startup-{}.json", std::process::id()));
    let desk = Desk::new(Preferences::open(path).0);
    assert_eq!(desk.facts().at_login, None);
    assert!(desk.set_at_login(true).is_err());
    desk.login_ready(Arc::new(Item(Mutex::new(AtLogin::Blocked))));
    assert_eq!(desk.facts().at_login, Some(AtLogin::Blocked));
    desk.set_at_login(true).unwrap();
    assert_eq!(desk.facts().at_login, Some(AtLogin::On));
}
