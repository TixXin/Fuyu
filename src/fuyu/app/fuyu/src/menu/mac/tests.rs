use std::{cell::Cell, time::Duration};

use app_kernel::Preferences;
use app_kit::{Spec, Theme, has_icon};
use app_shell_core::{
    arbiter::{
        banner::Button,
        desk::{Desk, Wishes},
        lane::Lane,
    },
    settings::IslandSettings,
};
use app_shell_settings::Target;
use app_shell_ui::Room;
use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use gpui::{AnyWindowHandle, OperatingSystem, TestAppContext, VisualTestContext};

use super::*;
use crate::{
    goodbye::{Ending, ending},
    plugins::Bridge,
};

const PRESS: Trigger = Trigger::Key { repeat: false };
const HELD: Trigger = Trigger::Key { repeat: true };

struct Bench {
    settings: Settings,
    island: WindowHandle<Island>,
    by: Rc<Cell<Trigger>>,
    inbox: UnboundedReceiver<Event>,
    _folder: tempfile::TempDir,
}

fn bench(lang: Lang, cx: &mut TestAppContext) -> Bench {
    let folder = tempfile::tempdir().unwrap();
    let settings = cx.update(|cx| {
        app_kit::install(Theme::new(&Spec { lang: lang.kit(), ..Spec::default() }), cx);
        Settings::new(Preferences::open(folder.path().join("settings.json")).0, cx)
    });
    let host = Bridge::new(true).0;
    let island = cx.add_window(move |_, _| Island::new(host, IslandSettings::default(), Desk::new(Wishes::default(), []), Room { width: 1000.0, height: 700.0 }));
    let (events, inbox) = unbounded();
    let by = Rc::new(Cell::new(PRESS));
    let told = Rc::clone(&by);
    let reach = Reach { settings: settings.clone(), island, events };
    cx.update(|cx| install_hearing(reach, lang, move || told.get(), cx));
    cx.run_until_parked();
    Bench { settings, island, by, inbox, _folder: folder }
}

impl Bench {
    fn press(&self, window: impl Into<AnyWindowHandle>, keys: &str, cx: &mut TestAppContext) {
        VisualTestContext::from_window(window.into(), cx).simulate_keystrokes(keys);
        cx.run_until_parked();
    }

    fn open_settings(&self, cx: &mut TestAppContext) -> AnyWindowHandle {
        cx.update(|cx| self.settings.show(Target::Page("look"), cx));
        self.open_window(cx)
    }

    fn open_window(&self, cx: &mut TestAppContext) -> AnyWindowHandle {
        cx.run_until_parked();
        let window = cx.windows().into_iter().find(|window| window.window_id() != self.island.window_id());
        window.expect("the settings are open")
    }

    fn on_the_island(&self, cx: &mut TestAppContext) -> Option<String> {
        self.island.update(cx, |island, _, _| island.desk().banners().shown().map(|banner| banner.title.clone())).unwrap()
    }

    fn leaves(&mut self) -> bool {
        let mut endings = Vec::new();
        while let Ok(event) = self.inbox.try_recv() {
            endings.push(ending(&event));
        }
        assert!(endings.len() < 2, "it is only asked once");
        endings == [Some(Ending::Quit)]
    }
}

fn said_in(window: AnyWindowHandle, words: &str, cx: &mut TestAppContext) -> bool {
    let mut cx = VisualTestContext::from_window(window, cx);
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|window, _| window.last_a11y_tree_update().is_some_and(|tree| tree.nodes.iter().any(|(_, node)| node.label() == Some(words))))
}

fn later(millis: u64, cx: &mut TestAppContext) {
    cx.executor().advance_clock(Duration::from_millis(millis));
    cx.run_until_parked();
}

fn listed(cx: &mut TestAppContext) -> Vec<(String, Vec<String>)> {
    let menus = cx.update(|cx| cx.get_menus()).unwrap_or_default();
    let keys = cx.update(|cx| cx.key_bindings());
    let item = |item: MenuItem| match item {
        MenuItem::Separator => "-".to_owned(),
        MenuItem::Submenu(menu) => menu.name.to_string(),
        MenuItem::SystemMenu(menu) => format!("{} >", menu.name),
        MenuItem::Action { name, action, .. } => {
            let held = keys.borrow().bindings_for_action(action.as_ref()).next().map(|binding| binding.keystrokes().iter().map(|one| one.inner().unparse(OperatingSystem::Mac)).collect::<Vec<_>>().join(" "));
            held.map_or_else(|| name.to_string(), |held| format!("{name} {held}"))
        }
    };
    menus.into_iter().map(|menu| (menu.name.to_string(), menu.items.into_iter().map(item).collect())).collect()
}

fn menus(all: [(&str, &[&str]); 3]) -> Vec<(String, Vec<String>)> {
    all.into_iter().map(|(name, items)| (name.to_owned(), items.iter().map(|item| (*item).to_owned()).collect())).collect()
}

#[gpui::test]
fn there_are_three_menus_with_their_keys_and_they_follow_the_language(cx: &mut TestAppContext) {
    cx.update(|cx| follow(Lang::En, cx));
    assert!(cx.update(|cx| cx.get_menus()).is_none(), "nothing is spoken before the menu is there");
    let _bench = bench(Lang::Zh, cx);
    let chinese = menus([
        ("浮屿", &["关于浮屿", "-", "设置… cmd-,", "-", "服务 >", "-", "隐藏浮屿 cmd-h", "隐藏其他 alt-cmd-h", "全部显示", "-", "退出浮屿 cmd-q"]),
        ("编辑", &["撤销 cmd-z", "重做 cmd-shift-z", "-", "剪切 cmd-x", "拷贝 cmd-c", "粘贴 cmd-v", "全选 cmd-a"]),
        ("窗口", &["最小化 cmd-m", "缩放", "-", "关闭窗口 cmd-w"]),
    ]);
    assert_eq!(listed(cx), chinese);
    cx.update(|cx| follow(Lang::Zh, cx));
    assert_eq!(listed(cx), chinese);
    cx.update(|cx| follow(Lang::En, cx));
    let english = menus([
        ("Fuyu", &["About Fuyu", "-", "Settings… cmd-,", "-", "Services >", "-", "Hide Fuyu cmd-h", "Hide Others alt-cmd-h", "Show All", "-", "Quit Fuyu cmd-q"]),
        ("Edit", &["Undo cmd-z", "Redo cmd-shift-z", "-", "Cut cmd-x", "Copy cmd-c", "Paste cmd-v", "Select All cmd-a"]),
        ("Window", &["Minimize cmd-m", "Zoom", "-", "Close Window cmd-w"]),
    ]);
    assert_eq!(listed(cx), english);
}

#[gpui::test]
fn the_keys_ask_on_the_island_first_and_quit_the_second_time(cx: &mut TestAppContext) {
    let mut bench = bench(Lang::Zh, cx);
    bench.press(bench.island, "cmd-q", cx);
    assert_eq!(bench.on_the_island(cx).as_deref(), Some("再按一次 ⌘Q 退出浮屿"));
    assert!(!bench.leaves());
    bench.by.set(HELD);
    bench.press(bench.island, "cmd-q", cx);
    assert!(!bench.leaves());
    later(1_400, cx);
    assert!(bench.on_the_island(cx).is_some());
    bench.by.set(PRESS);
    bench.press(bench.island, "cmd-q", cx);
    assert!(bench.leaves());
}

#[gpui::test]
fn what_was_asked_goes_away_and_is_asked_again(cx: &mut TestAppContext) {
    let mut bench = bench(Lang::En, cx);
    for _ in 0..4 {
        bench.press(bench.island, "cmd-q", cx);
        assert_eq!(bench.on_the_island(cx).as_deref(), Some("Press ⌘Q again to quit Fuyu"));
        later(1_501, cx);
        assert_eq!(bench.on_the_island(cx), None);
    }
    assert!(!bench.leaves());
}

#[gpui::test]
fn what_is_asked_comes_before_a_card_that_waits_and_the_card_comes_back(cx: &mut TestAppContext) {
    let mut bench = bench(Lang::En, cx);
    let card = Banner {
        plugin: "@me/one".into(),
        id: "card".into(),
        lane: Lane::NeedsYou,
        cause: Cause::NeedsAnswer,
        title: "May it?".into(),
        buttons: vec![Button { action: "yes".into(), label: "Yes".into(), ..Button::default() }],
        ..Banner::default()
    };
    let notice = Notice { banner: card, ..Notice::default() };
    bench.island.update(cx, |island, window, cx| island.notify_user(notice, window, cx)).unwrap();
    assert_eq!(bench.on_the_island(cx).as_deref(), Some("May it?"));
    bench.press(bench.island, "cmd-q", cx);
    assert_eq!(bench.on_the_island(cx).as_deref(), Some("Press ⌘Q again to quit Fuyu"));
    later(1_501, cx);
    assert_eq!(bench.on_the_island(cx).as_deref(), Some("May it?"));
    assert!(!bench.leaves());
}

#[gpui::test]
fn a_click_in_the_menu_quits_at_once_and_says_nothing(cx: &mut TestAppContext) {
    let mut bench = bench(Lang::Zh, cx);
    bench.by.set(Trigger::Click);
    cx.dispatch_action(bench.island.into(), Quit);
    assert!(bench.leaves());
    assert_eq!(bench.on_the_island(cx), None);
}

#[gpui::test]
fn it_is_asked_in_the_settings_when_they_have_the_keyboard(cx: &mut TestAppContext) {
    let mut bench = bench(Lang::Zh, cx);
    let window = bench.open_settings(cx);
    bench.press(window, "cmd-q", cx);
    assert!(said_in(window, "再按一次 ⌘Q 退出浮屿", cx));
    assert_eq!(bench.on_the_island(cx), None);
    later(1_501, cx);
    assert!(!said_in(window, "再按一次 ⌘Q 退出浮屿", cx));
    bench.press(window, "cmd-q", cx);
    assert!(!bench.leaves());
    bench.press(window, "cmd-q", cx);
    assert!(bench.leaves());
}

#[gpui::test]
fn the_settings_are_opened_and_brought_back_on_the_page_they_were_on(cx: &mut TestAppContext) {
    let bench = bench(Lang::Zh, cx);
    let window = bench.open_settings(cx);
    bench.press(window, "cmd-,", cx);
    let page = |cx: &mut TestAppContext| window.downcast::<app_shell_settings::SettingsWindow>().unwrap().update(cx, |settings, _, _| settings.page()).unwrap();
    assert_eq!((page(cx), cx.windows().len()), ("look", 2));
    bench.press(window, "cmd-w", cx);
    assert_eq!(cx.windows(), [bench.island.into()]);
    bench.press(bench.island, "cmd-,", cx);
    assert_eq!(cx.windows().len(), 2);
}

#[gpui::test]
fn settings_that_are_still_opening_keep_the_page_that_was_asked_for(cx: &mut TestAppContext) {
    let bench = bench(Lang::Zh, cx);
    cx.update(|cx| {
        bench.settings.show(Target::Page("look"), cx);
        bench.settings.bring(cx);
    });
    let window = bench.open_window(cx).downcast::<app_shell_settings::SettingsWindow>().unwrap();
    assert_eq!(window.update(cx, |settings, _, _| settings.page()).unwrap(), "look");
}

#[gpui::test]
fn the_keys_that_close_a_window_leave_the_island_alone(cx: &mut TestAppContext) {
    let mut bench = bench(Lang::Zh, cx);
    bench.island.update(cx, |island, window, cx| island.unfold(app_shell_core::open::session::OpenedBy::Click, window, cx)).unwrap();
    bench.press(bench.island, "cmd-w", cx);
    bench.press(bench.island, "cmd-h", cx);
    bench.press(bench.island, "cmd-m", cx);
    assert!(bench.island.update(cx, |island, _, _| island.is_open()).unwrap());
    assert!(!bench.leaves());
}

#[test]
fn every_picture_and_name_is_there() {
    assert!(has_icon(POWER));
    for lang in [Lang::Zh, Lang::En] {
        assert_eq!(Words::of(lang).once_more.matches("{}").count(), 1);
    }
}
