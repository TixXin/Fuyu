use app_kit::{Lang, Spec, Theme, install};
use app_shell_core::settings::Language;
use gpui::{Role, TestAppContext};

use super::{
    source::Said,
    window::{has, press, show},
};
use crate::{Target, pages::GENERAL};

#[gpui::test]
fn a_language_can_be_picked_and_put_back(cx: &mut TestAppContext) {
    let (told, _, cx) = show(cx, Target::Page(GENERAL), 980.0);
    press(cx, Role::RadioButton, "中文");
    assert_eq!(told.take(), [Said::Language(Language::Chinese)]);
    press(cx, Role::Tab, "Home");
    press(cx, Role::Tab, "Changed by me");
    assert!(has(cx, "General") && has(cx, "Language"));
    press(cx, Role::Tab, "General");
    press(cx, Role::RadioButton, "Follow the system");
    assert_eq!(told.take(), [Said::Language(Language::System)]);
}

#[gpui::test]
fn the_window_speaks_the_new_language_while_it_is_open(cx: &mut TestAppContext) {
    let (_, _, cx) = show(cx, Target::Page(GENERAL), 980.0);
    assert!(has(cx, "Follow the system") && !has(cx, "跟随系统"));
    let spec = Spec {
        lang: Lang::Zh,
        ..Spec::default()
    };
    cx.update(|window, cx| {
        install(Theme::new(&spec), cx);
        window.refresh();
    });
    cx.run_until_parked();
    assert!(has(cx, "跟随系统") && has(cx, "通用") && !has(cx, "Follow the system"));
    assert_eq!(cx.window_title().as_deref(), Some("设置"));
}
