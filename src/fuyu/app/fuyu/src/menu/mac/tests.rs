use std::{cell::Cell, time::Duration};

use app_kernel::Preferences;
use app_kit::{Spec, Theme, has_icon, stage};
use app_shell_core::{
    arbiter::{
        attention::Cause,
        banner::{Banner, Button},
        desk::{Desk, Reply, Wishes},
        lane::Lane,
    },
    settings::IslandSettings,
};
use app_shell_settings::Target;
use app_shell_ui::{Notice, Room};
use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use gpui::{AnyWindowHandle, Bounds, Context, IntoElement, Modifiers, OperatingSystem, Render, TestAppContext, VisualTestContext, Window, WindowBounds, WindowOptions, div, point, px, size};

use super::*;
use crate::{
    goodbye::{Ending, ending},
    plugins::Bridge,
};

const PRESS: Trigger = Trigger::Key { repeat: false };
const HELD: Trigger = Trigger::Key { repeat: true };
const ZH: &str = "再按一次 ⌘Q 退出浮屿";
const EN: &str = "Press ⌘Q again to quit Fuyu";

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

    fn page(&self, cx: &mut TestAppContext) -> String {
        let place = cx.update(|cx| self.settings.bookmark(cx)).unwrap();
        serde_json::to_value(place).unwrap()["page"].as_str().unwrap().to_owned()
    }

    fn asks(&self, words: &str, cx: &mut TestAppContext) -> bool {
        said_in(self.island.into(), words, cx)
    }

    fn card(&self, cx: &mut TestAppContext) -> Option<String> {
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

fn found(window: AnyWindowHandle, words: &str, cx: &mut TestAppContext) -> Option<gpui::Point<gpui::Pixels>> {
    let mut cx = VisualTestContext::from_window(window, cx);
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|window, _| {
        let scale = f64::from(window.scale_factor());
        let tree = window.last_a11y_tree_update()?;
        let (_, node) = tree.nodes.iter().find(|(_, node)| node.label().map(str::trim) == Some(words))?;
        let at = node.bounds()?;
        Some(point(px(((at.x0 + at.x1) / 2.0 / scale) as f32), px(((at.y0 + at.y1) / 2.0 / scale) as f32)))
    })
}

fn said_in(window: AnyWindowHandle, words: &str, cx: &mut TestAppContext) -> bool {
    found(window, words, cx).is_some()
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
    later(300, cx);
    assert!(bench.asks(ZH, cx));
    assert!(!bench.leaves());
    bench.by.set(HELD);
    bench.press(bench.island, "cmd-q", cx);
    assert!(!bench.leaves());
    later(1_100, cx);
    assert!(bench.asks(ZH, cx));
    bench.by.set(PRESS);
    bench.press(bench.island, "cmd-q", cx);
    assert!(bench.leaves());
}

#[gpui::test]
fn what_was_asked_goes_away_and_is_asked_again(cx: &mut TestAppContext) {
    let mut bench = bench(Lang::En, cx);
    for _ in 0..4 {
        bench.press(bench.island, "cmd-q", cx);
        later(300, cx);
        assert!(bench.asks(EN, cx));
        later(1_201, cx);
        later(500, cx);
        assert!(!bench.asks(EN, cx));
    }
    assert!(!bench.leaves());
}

fn card(id: &str) -> Notice {
    let banner = Banner {
        plugin: "@me/one".into(),
        id: id.into(),
        lane: Lane::NeedsYou,
        cause: Cause::NeedsAnswer,
        title: format!("May {id}?"),
        buttons: vec![Button { action: "yes".into(), label: format!("Yes to {id}"), ..Button::default() }],
        ..Banner::default()
    };
    Notice { banner, ..Notice::default() }
}

#[gpui::test]
fn what_is_asked_leaves_the_card_that_waits_where_it_is(cx: &mut TestAppContext) {
    for opened in [false, true] {
        let mut bench = bench(Lang::En, cx);
        bench
            .island
            .update(cx, |island, window, cx| {
                if opened {
                    island.unfold(app_shell_core::open::session::OpenedBy::Click, window, cx);
                }
                island.notify_user(card("older"), window, cx);
                island.notify_user(card("newer"), window, cx);
                island.bring_up("@me/one", "newer", window, cx);
            })
            .unwrap();
        later(1_000, cx);
        bench.press(bench.island, "cmd-q", cx);
        assert!(bench.asks(EN, cx));
        assert!(said_in(bench.island.into(), "Yes to newer", cx));
        assert_eq!(bench.card(cx).as_deref(), Some("May newer?"));
        later(1_501, cx);
        later(500, cx);
        assert!(!bench.asks(EN, cx));
        assert!(said_in(bench.island.into(), "Yes to newer", cx));
        assert_eq!(bench.card(cx).as_deref(), Some("May newer?"));
        assert!(!bench.leaves());
    }
}

#[gpui::test]
fn closing_what_is_asked_never_silences_it_or_what_else_fuyu_says(cx: &mut TestAppContext) {
    let bench = bench(Lang::Zh, cx);
    for time in 0..5 {
        bench.press(bench.island, "cmd-q", cx);
        later(500, cx);
        assert!(bench.asks(ZH, cx), "time {time}");
        let close = found(bench.island.into(), "知道了", cx).expect("it can be closed");
        VisualTestContext::from_window(bench.island.into(), cx).simulate_click(close, Modifiers::default());
        later(1_501, cx);
        assert!(!bench.asks(ZH, cx));
    }
    let said = bench.island.update(cx, |island, window, cx| {
        let at = cx.background_executor().utc_now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() * 1000.0;
        let banner = Banner { plugin: crate::ring::FUYU.into(), id: "other".into(), cause: Cause::UserEvent { at }, title: "other".into(), ..Banner::default() };
        island.notify_user(Notice { banner, ..Notice::default() }, window, cx)
    });
    assert_eq!(said.unwrap(), Reply::Shown);
}

#[gpui::test]
fn it_is_asked_on_an_island_that_is_quiet_or_hidden_too(cx: &mut TestAppContext) {
    let quiet = |island: &mut Island, window: &mut Window, cx: &mut Context<Island>| island.set_quiet(true, window, cx);
    let hidden = |island: &mut Island, window: &mut Window, cx: &mut Context<Island>| island.show(false, window, cx);
    for before in [quiet, hidden] {
        let bench = bench(Lang::Zh, cx);
        bench.island.update(cx, before).unwrap();
        cx.run_until_parked();
        bench.press(bench.island, "cmd-q", cx);
        later(300, cx);
        assert!(bench.asks(ZH, cx));
        later(1_201, cx);
        later(500, cx);
        assert!(!bench.asks(ZH, cx));
    }
}

struct Plain;

impl Render for Plain {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(Theme::of(cx), div())
    }
}

fn other_window(width: f32, height: f32, cx: &mut TestAppContext) -> AnyWindowHandle {
    let bounds = WindowBounds::Windowed(Bounds::new(point(px(0.0), px(0.0)), size(px(width), px(height))));
    let options = WindowOptions { window_bounds: Some(bounds), ..WindowOptions::default() };
    let made = Rc::new(Cell::new(None));
    let slot = Rc::clone(&made);
    cx.update(|cx| {
        let opening = cx.open_window(options, |window, cx| {
            window.activate_window();
            gpui::AppContext::new(cx, |_| Plain)
        });
        cx.spawn(async move |_| slot.set(opening.await.ok())).detach();
    });
    cx.run_until_parked();
    made.get().expect("it opens").into()
}

#[gpui::test]
fn it_is_asked_in_any_window_that_has_the_keyboard_and_the_room(cx: &mut TestAppContext) {
    let mut bench = bench(Lang::Zh, cx);
    let window = other_window(400.0, 300.0, cx);
    bench.press(window, "cmd-q", cx);
    assert!(said_in(window, ZH, cx) && !bench.asks(ZH, cx));
    later(1_501, cx);
    assert!(!said_in(window, ZH, cx));
    let small = other_window(100.0, 40.0, cx);
    bench.press(small, "cmd-q", cx);
    later(300, cx);
    assert!(!said_in(small, ZH, cx) && bench.asks(ZH, cx));
    assert!(!bench.leaves());
    bench.press(small, "cmd-q", cx);
    assert!(bench.leaves());
}

#[gpui::test]
fn a_key_that_is_held_does_not_go_on_to_close_hide_or_minimize(cx: &mut TestAppContext) {
    let bench = bench(Lang::Zh, cx);
    let window = bench.open_settings(cx);
    bench.by.set(HELD);
    for keys in ["cmd-w", "cmd-m", "cmd-h", "alt-cmd-h"] {
        bench.press(window, keys, cx);
        assert_eq!(cx.windows().len(), 2, "{keys}");
    }
    bench.by.set(PRESS);
    bench.press(window, "cmd-w", cx);
    assert_eq!(cx.windows(), [bench.island.into()]);
}

#[gpui::test]
fn only_a_window_that_can_be_closed_takes_the_command(cx: &mut TestAppContext) {
    let bench = bench(Lang::Zh, cx);
    let window = bench.open_settings(cx);
    let takes = |window: AnyWindowHandle| {
        let mut cx = VisualTestContext::from_window(window, cx);
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        cx.update(|window, cx| window.is_action_available(&CloseWindow, cx))
    };
    assert!(takes(window));
    assert!(!takes(bench.island.into()));
}

#[gpui::test]
fn a_click_in_the_menu_quits_at_once_and_says_nothing(cx: &mut TestAppContext) {
    let mut bench = bench(Lang::Zh, cx);
    bench.by.set(Trigger::Click);
    cx.dispatch_action(bench.island.into(), Quit);
    assert!(bench.leaves());
    assert!(!bench.asks(ZH, cx));
}

#[gpui::test]
fn it_is_asked_in_the_settings_when_they_have_the_keyboard(cx: &mut TestAppContext) {
    let mut bench = bench(Lang::Zh, cx);
    let window = bench.open_settings(cx);
    bench.press(window, "cmd-q", cx);
    assert!(said_in(window, ZH, cx));
    assert!(!bench.asks(ZH, cx));
    later(1_501, cx);
    assert!(!said_in(window, ZH, cx));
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
    assert_eq!((bench.page(cx).as_str(), cx.windows().len()), ("themes", 2));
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
    bench.open_window(cx).downcast::<app_shell_settings::FreshSettings>().unwrap();
    assert_eq!(bench.page(cx), "themes");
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
