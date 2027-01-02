use std::{cell::RefCell, rc::Rc};

use gpui::{TestAppContext, VisualTestContext};

use super::*;
use crate::{Opt, input::Limits, testing::{Log, Seen, show}};

fn spec() -> FormSpec {
    let tones = vec![Opt::new("bell", "铃声"), Opt::new("wood", "木鱼")];
    let limits = Limits { min: 1.0, max: 60.0, step: 1.0 };
    FormSpec {
        name: "计时设置".into(),
        search: true,
        sections: vec![
            Section {
                title: "提醒".into(),
                hint: "到点时怎么叫你".into(),
                fields: vec![
                    Field::new("sound", "响一声", Control::Toggle(true)).default(Value::Flag(true)),
                    Field::new("tone", "声音", Control::Choice { options: tones, value: "bell".into(), cards: false }).default(Value::Text("bell".into())),
                    Field::new("again", "再响一次", Control::Toggle(false)).blocked("先打开「响一声」"),
                ],
            },
            Section {
                title: "时长".into(),
                hint: SharedString::default(),
                fields: vec![
                    Field::new("length", "默认分钟", Control::Number { value: 25.0, limits }).default(Value::Number(25.0)).newly(),
                    Field::new("names", "常用", Control::Items { items: vec!["茶".into(), "饭".into()], most: 3, placeholder: SharedString::default() }),
                    Field::new("clear", "记录", Control::Button { label: "清掉".into(), tone: Tone::Danger, confirm: Some("真的清掉？".into()) }),
                ],
            },
        ],
    }
}

fn form(cx: &mut TestAppContext) -> (Entity<Form>, Log<FormEvent>, &mut VisualTestContext) {
    form_of(cx, spec)
}

fn form_of(cx: &mut TestAppContext, spec: fn() -> FormSpec) -> (Entity<Form>, Log<FormEvent>, &mut VisualTestContext) {
    let log = Log::default();
    let given = log.clone();
    let made = Rc::new(RefCell::new(None));
    let kept = Rc::clone(&made);
    let cx = show(cx, move |_, cx| {
        let form = kept
            .borrow_mut()
            .get_or_insert_with(|| {
                let form = cx.new(|cx| Form::new(spec(), cx));
                let log = given.clone();
                cx.subscribe(&form, move |_, event: &FormEvent, _| log.add(event.clone())).detach();
                form
            })
            .clone();
        div().child(form)
    });
    cx.simulate_resize(gpui::size(gpui::px(420.0), gpui::px(900.0)));
    cx.run_until_parked();
    let form = made.borrow().clone().expect("the form was drawn");
    (form, log, cx)
}

fn change(key: &str, value: Value) -> FormEvent {
    FormEvent::Change { key: key.to_owned().into(), value }
}

#[test]
fn a_search_looks_at_titles_help_and_options() {
    let sections = spec().sections;
    assert_eq!(found(&sections, "", None), [(0, vec![0, 1, 2]), (1, vec![0, 1, 2])]);
    assert_eq!(found(&sections, "木鱼", None), [(0, vec![1])]);
    assert_eq!(found(&sections, "时长 分钟", None), [(1, vec![0])]);
    assert!(found(&sections, "没有的", None).is_empty());
    assert!(found(&sections, "sy", None).is_empty());
    assert_eq!(found(&sections, "sy", Some(|title, word| title == "声音" && word == "sy")), [(0, vec![1])]);
}

#[gpui::test]
fn a_change_is_told_and_can_be_put_back(cx: &mut TestAppContext) {
    let (form, log, cx) = form(cx);
    assert!(cx.node(Role::Button, "恢复默认 响一声").is_none());
    cx.press(Role::Switch, "响一声");
    assert_eq!(log.take(), [change("sound", Value::Flag(false))]);
    cx.need(Role::Image, "改过");
    cx.press(Role::Button, "恢复默认 响一声");
    assert_eq!(log.take(), [change("sound", Value::Flag(true))]);
    cx.press(Role::RadioButton, "木鱼");
    assert_eq!(log.take(), [change("tone", Value::Text("wood".into()))]);
    assert_eq!(cx.update(|_, cx| form.read(cx).value("tone")), Some(Value::Text("wood".into())));
}

#[gpui::test]
fn a_number_is_put_back_in_the_box_too(cx: &mut TestAppContext) {
    let (_, log, cx) = form(cx);
    cx.press(Role::Button, "加 默认分钟");
    cx.wait(400);
    assert_eq!(log.take(), [change("length", Value::Number(26.0))]);
    cx.press(Role::Button, "恢复默认 默认分钟");
    assert_eq!(log.take(), [change("length", Value::Number(25.0))]);
    assert!(cx.nodes().iter().any(|node| node.role() == Role::TextInput && node.value() == Some("25")));
}

#[gpui::test]
fn a_blocked_field_says_why_and_stays(cx: &mut TestAppContext) {
    let (_, log, cx) = form(cx);
    cx.press(Role::Switch, "再响一次");
    assert!(log.take().is_empty());
    assert!(cx.need(Role::Switch, "再响一次").is_disabled());
}

#[gpui::test]
fn a_short_list_is_reordered_shortened_and_added_to(cx: &mut TestAppContext) {
    let (form, log, cx) = form(cx);
    let many = |items: &[&'static str]| change("names", Value::Many(items.iter().map(|item| SharedString::from(*item)).collect()));
    cx.press(Role::Button, "下移 茶");
    assert_eq!(log.take(), [many(&["饭", "茶"])]);
    cx.press(Role::Button, "删除 饭");
    assert_eq!(log.take(), [many(&["茶"])]);
    let add = cx.update(|_, cx| form.read(cx).inputs[&SharedString::from("names")].0.clone().read(cx).text(cx));
    assert_eq!(add, "");
    cx.press(Role::TextInput, "添加 常用");
    cx.simulate_input("面");
    cx.keys("enter");
    assert_eq!(log.take(), [many(&["茶", "面"])]);
    cx.simulate_input("面");
    cx.keys("enter");
    assert!(log.take().is_empty());
}

#[gpui::test]
fn a_button_in_the_form_asks_first(cx: &mut TestAppContext) {
    let (_, log, cx) = form(cx);
    cx.press(Role::Button, "清掉");
    cx.wait(300);
    cx.press(Role::Button, "真的清掉？");
    assert_eq!(log.take(), [FormEvent::Press("clear".into())]);
}

#[gpui::test]
fn searching_hides_the_rest(cx: &mut TestAppContext) {
    let (_, _, cx) = form(cx);
    cx.press(Role::TextInput, "在本页搜索");
    cx.simulate_input("木鱼");
    assert!(cx.node(Role::Switch, "响一声").is_none());
    cx.need(Role::RadioGroup, "声音");
}

#[gpui::test]
fn a_slider_on_a_live_number_tells_its_moves_and_can_be_put_back(cx: &mut TestAppContext) {
    let (moved, changed) = (Log::default(), Log::default());
    let (tell_moved, tell_changed) = (moved.clone(), changed.clone());
    let kept = RefCell::new(None);
    let live: Rc<RefCell<Option<Entity<crate::Live>>>> = Rc::default();
    let given = Rc::clone(&live);
    let cx = show(cx, move |_, cx| {
        let mut kept = kept.borrow_mut();
        let form = kept.get_or_insert_with(|| {
            let number = cx.new(|_| crate::Live::number(40.0));
            *given.borrow_mut() = Some(number.clone());
            let control = Control::Slider { value: 0.0, limits: Limits { min: 0.0, max: 100.0, step: 10.0 }, unit: "%".into(), bound: Some(number) };
            let fields = vec![Field::new("volume", "音量", control).default(Value::Number(40.0))];
            let form = cx.new(|cx| Form::new(FormSpec { sections: vec![Section { fields, ..Section::default() }], ..FormSpec::default() }, cx));
            let (moved, changed) = (tell_moved.clone(), tell_changed.clone());
            cx.subscribe(&form, move |_, event: &FormMoved, _| moved.add(event.value)).detach();
            cx.subscribe(&form, move |_, event: &FormEvent, _| changed.add(event.clone())).detach();
            form
        });
        div().child(form.clone())
    });
    assert!(cx.node(Role::Button, "恢复默认 音量").is_none());
    cx.keys("tab right");
    cx.wait(300);
    assert_eq!(moved.take(), [50.0]);
    assert_eq!(changed.take(), [change("volume", Value::Number(50.0))]);
    let live = live.borrow().clone().expect("the number was made");
    cx.update(|_, cx| live.update(cx, |live, cx| {
        live.value = Some(70.0);
        cx.notify();
    }));
    cx.redraw();
    cx.press(Role::Button, "恢复默认 音量");
    assert_eq!(changed.take(), [change("volume", Value::Number(40.0))]);
}

fn keyed(cx: &mut TestAppContext) -> (Entity<Form>, Log<FormEvent>, Log<FormListening>, &mut VisualTestContext) {
    let (form, log, cx) = form(cx);
    let heard = Log::default();
    let given = heard.clone();
    cx.update(|window, cx| {
        cx.subscribe(&form, move |_, event: &FormListening, _| given.add(event.clone())).detach();
        form.update(cx, |form, cx| form.respec(keys("Ctrl+K", ""), window, cx));
    });
    cx.run_until_parked();
    (form, log, heard, cx)
}

fn keys(value: &'static str, trouble: &'static str) -> FormSpec {
    let fields = vec![Field::new("open", "打开", Control::Shortcut { value: value.into(), trouble: trouble.into() }), Field::new("note", "备注", Control::Long { value: "一".into(), placeholder: "".into(), lines: 4 })];
    FormSpec { sections: vec![Section { fields, ..Section::default() }], ..FormSpec::default() }
}

#[gpui::test]
fn only_real_shortcuts_are_caught(cx: &mut TestAppContext) {
    use catch::{Caught, caught};
    let press = |keys: &'static str| cx.update(|cx| caught(&gpui::Keystroke::parse(keys).expect("keys"), cx));
    let wanted = |keys: &str| Caught::Keys(keys.into());
    assert_eq!(press("alt-shift-v"), wanted("Alt+Shift+V"));
    assert_eq!(press("alt-pageup"), wanted("Alt+PageUp"));
    assert_eq!(press("f5"), wanted("F5"));
    assert_eq!(press("alt-right"), wanted("Alt+Right"));
    assert_eq!([press("a"), press("shift-a"), press("enter"), press("f")], [Caught::NeedsMore, Caught::NeedsMore, Caught::NeedsMore, Caught::NeedsMore]);
    assert_eq!([press("alt-;"), press("ctrl-["), press("%")], [Caught::NotThis, Caught::NotThis, Caught::NeedsMore]);
    assert_eq!([press("escape"), press("tab"), press("backspace")], [Caught::Leave, Caught::Leave, Caught::Clear]);
}

#[gpui::test]
fn a_recorded_shortcut_is_drawn_as_it_was_pressed(cx: &mut TestAppContext) {
    use catch::{Caught, caught, drawn, naming};
    let recorded = |keys: &'static str| match cx.update(|cx| caught(&gpui::Keystroke::parse(keys).expect("keys"), cx)) {
        Caught::Keys(keys) => drawn(&keys),
        other => panic!("{keys} is {other:?}"),
    };
    #[cfg(target_os = "macos")]
    {
        assert_eq!([recorded("ctrl-alt-y"), recorded("shift-cmd-v"), recorded("ctrl-tab")], ["⌃⌥Y", "⇧⌘V", "⌃Tab"]);
        assert_eq!([recorded("ctrl-%"), recorded("ctrl-!"), recorded("alt-)"), recorded("cmd-#")], ["⌃⇧5", "⌃⇧1", "⌥⇧0", "⇧⌘3"]);
        assert_eq!([drawn("Ctrl+Shift+W"), drawn("Ctrl+Tab"), drawn("Alt+J")], ["⌃⇧W", "⌃Tab", "⌥J"]);
        assert_eq!(naming("Ctrl or Alt"), "⌃ or ⌥");
        assert_eq!(naming(Caught::MORE.text(crate::Lang::Zh)), "要和 ⌃、⌥、⌘ 这类键一起按");
        assert_eq!(naming(Caught::MORE.text(crate::Lang::En)), "Press it together with ⌃, ⌥ or ⌘");
    }
    #[cfg(not(target_os = "macos"))]
    {
        assert_eq!([recorded("ctrl-alt-y"), recorded("shift-win-v"), recorded("ctrl-tab")], ["Ctrl+Alt+Y", "Shift+Win+V", "Ctrl+Tab"]);
        assert_eq!([recorded("ctrl-%"), recorded("ctrl-!"), recorded("alt-)"), recorded("ctrl-5")], ["Ctrl+Shift+5", "Ctrl+Shift+1", "Alt+Shift+0", "Ctrl+5"]);
        assert_eq!([drawn("Ctrl+Shift+W"), drawn("Alt+J")], ["Ctrl+Shift+W", "Alt+J"]);
        assert_eq!(naming("Ctrl or Alt"), "Ctrl or Alt");
        assert_eq!(naming(Caught::MORE.text(crate::Lang::En)), "Press it together with Ctrl or Alt");
    }
}

#[gpui::test]
fn a_shortcut_is_set_by_pressing_it(cx: &mut TestAppContext) {
    let (_, log, heard, cx) = keyed(cx);
    cx.press(Role::Button, "打开, Ctrl+K");
    cx.need(Role::Button, "打开, 按下新的快捷键");
    cx.keys("a");
    assert!(log.take().is_empty());
    cx.need(Role::Button, "打开, 按下新的快捷键");
    cx.keys("alt-j");
    assert_eq!(log.take(), [change("open", Value::Text("Alt+J".into()))]);
    assert_eq!(heard.take(), [FormListening { key: "open".into(), on: true }, FormListening { key: "open".into(), on: false }]);
    cx.keys("alt-m");
    assert!(log.take().is_empty());
    cx.press(Role::Button, "清空 打开");
    assert_eq!(log.take(), [change("open", Value::Text("".into()))]);
    cx.need(Role::Button, "打开, 未设置");
}

#[gpui::test]
fn it_stops_listening_when_left_or_told(cx: &mut TestAppContext) {
    let (form, log, heard, cx) = keyed(cx);
    cx.press(Role::Button, "打开, Ctrl+K");
    cx.keys("escape");
    cx.need(Role::Button, "打开, Ctrl+K");
    cx.press(Role::Button, "打开, Ctrl+K");
    cx.update(|window, cx| form.update(cx, |form, cx| form.respec(keys("Win+J", "被占了"), window, cx)));
    cx.need(Role::Button, "打开, Win+J");
    assert_eq!(heard.take().iter().map(|event| event.on).collect::<Vec<_>>(), [true, false, true, false]);
    assert!(log.take().is_empty());
}

#[gpui::test]
fn a_long_text_is_told_once_it_rests(cx: &mut TestAppContext) {
    let (_, log, _, cx) = keyed(cx);
    cx.press(Role::MultilineTextInput, "备注");
    cx.simulate_input("二");
    cx.wait(2_000);
    let told = log.take();
    assert!(matches!(told.as_slice(), [FormEvent::Change { key, value: Value::Text(text) }] if key == "note" && text.contains('二')), "{told:?}");
}

#[gpui::test]
fn words_not_yet_told_are_known_at_once(cx: &mut TestAppContext) {
    let (form, log, cx) = form(cx);
    let typed = Log::default();
    let given = typed.clone();
    cx.update(|_, cx| cx.subscribe(&form, move |_, event: &FormTyped, _| given.add((event.key.clone(), event.value.clone()))).detach());
    cx.press(Role::Button, "加 默认分钟");
    let told = |value: Option<f64>| (SharedString::from("length"), value.map(Value::Number));
    assert_eq!(typed.take(), [told(Some(26.0))]);
    assert!(log.take().is_empty());
    cx.wait(400);
    assert_eq!(log.take(), [change("length", Value::Number(26.0))]);
    assert_eq!(typed.take(), [told(None)]);
}

fn picking() -> FormSpec {
    let shown = |id: &'static str, label: &'static str| Opt::new(id, label);
    let options = vec![shown("time", "时间"), shown("music", "歌"), shown("power", "电量")];
    let fields = vec![
        Field::new("bar", "显示哪些", Control::Switches { options, on: vec!["music".into(), "time".into()], least: 1 }),
        Field::new("color", "强调色", Control::Color { value: "#3b82f6".into() }).default(Value::Text("".into())),
        Field::new("until", "到哪天", Control::Date { value: "2027-01-15".into() }),
        Field::new("token", "令牌", Control::Secret { kept: true, placeholder: "".into() }),
        Field::new("folder", "保存到", Control::Path { value: "/pictures/shots".into(), folder: true }),
        Field::new("days", "哪几天", Control::weekdays(vec!["1".into()], crate::Lang::Zh)),
    ];
    FormSpec { name: "挑东西".into(), search: false, sections: vec![Section { title: "".into(), hint: "".into(), fields }] }
}

fn list(items: &[&'static str]) -> Value {
    Value::Many(items.iter().map(|item| SharedString::from(*item)).collect())
}

#[gpui::test]
fn switches_keep_what_is_on_in_the_order_shown(cx: &mut TestAppContext) {
    let (_, log, cx) = form_of(cx, picking);
    cx.press(Role::Switch, "电量");
    let first = log.take();
    assert_eq!(first, [change("bar", list(&["time", "music", "power"]))]);
    cx.press(Role::Button, "上移 电量");
    assert_eq!(log.take(), [change("bar", list(&["time", "power", "music"]))]);
}

#[gpui::test]
fn the_last_switch_cannot_be_turned_off(cx: &mut TestAppContext) {
    let (_, log, cx) = form_of(cx, picking);
    cx.press(Role::Switch, "歌");
    assert_eq!(log.take(), [change("bar", list(&["time"]))]);
    cx.press(Role::Switch, "时间");
    assert!(log.take().is_empty());
}

#[gpui::test]
fn a_colour_and_a_day_are_picked_and_cleared(cx: &mut TestAppContext) {
    let (_, log, cx) = form_of(cx, picking);
    cx.press(Role::Button, "强调色 #3b82f6");
    cx.press(Role::Button, "#22C55E");
    assert_eq!(log.take(), [change("color", Value::Text("#22C55E".into()))]);
    cx.keys("escape");
    cx.press(Role::Button, "清空 强调色");
    assert_eq!(log.take(), [change("color", Value::Text("".into()))]);
    cx.press(Role::Button, "清空 到哪天");
    assert_eq!(log.take(), [change("until", Value::Text("".into()))]);
}

#[gpui::test]
fn a_secret_is_never_shown_only_replaced(cx: &mut TestAppContext) {
    let (form, log, cx) = form_of(cx, picking);
    assert_eq!(cx.update(|_, cx| form.read(cx).value("token")), None);
    cx.press(Role::PasswordInput, "令牌");
    cx.simulate_input("new-one");
    cx.wait(600);
    assert!(log.take().is_empty());
    cx.keys("enter");
    assert_eq!(log.take(), [change("token", Value::Text("new-one".into()))]);
    assert!(cx.nodes().iter().all(|node| node.value() != Some("new-one")));
    cx.press(Role::Button, "清空 令牌");
    assert_eq!(log.take(), [change("token", Value::Text("".into()))]);
}

#[gpui::test]
fn a_secret_is_only_sent_on_enter_even_after_leaving_the_field(cx: &mut TestAppContext) {
    let (_, log, cx) = form_of(cx, picking);
    cx.update(|window, _| window.activate_window());
    cx.press(Role::PasswordInput, "令牌");
    cx.simulate_input("new-one");
    cx.wait(600);
    assert!(log.take().is_empty());
    cx.keys("tab");
    cx.wait(50);
    assert!(log.take().is_empty());
    cx.press(Role::PasswordInput, "令牌");
    cx.keys("enter");
    assert_eq!(log.take(), [change("token", Value::Text("new-one".into()))]);
}

#[gpui::test]
fn choosing_a_folder_is_asked_of_whoever_shows_the_form(cx: &mut TestAppContext) {
    let (form, log, cx) = form_of(cx, picking);
    let asked = Log::default();
    let told = asked.clone();
    cx.update(|_, cx| cx.subscribe(&form, move |_, event: &FormBrowse, _| told.add(event.clone())).detach());
    cx.press(Role::Button, "选择… 保存到");
    assert_eq!(asked.take(), [FormBrowse { key: "folder".into(), folder: true }]);
    assert!(log.take().is_empty());
    cx.press(Role::CheckBox, "周二");
    assert_eq!(log.take(), [change("days", list(&["1", "2"]))]);
}

#[cfg(target_os = "macos")]
fn program_and_folder() -> FormSpec {
    let fields = vec![Field::new("program", "应用", Control::Path { value: "".into(), folder: false }), Field::new("folder", "保存到", Control::Path { value: "".into(), folder: true })];
    FormSpec { name: "快捷启动".into(), search: false, sections: vec![Section { title: "".into(), hint: "".into(), fields }] }
}

#[cfg(target_os = "macos")]
fn drop_on(cx: &mut VisualTestContext, button: &str, path: &std::path::Path) {
    let node = cx.need(Role::Button, button).bounds().expect("it has a place");
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let at = gpui::point(gpui::px(((node.x0 + node.x1) / 2.0 / scale) as f32), gpui::px(((node.y0 + node.y1) / 2.0 / scale) as f32));
    let mut paths = gpui::ExternalPaths::default();
    paths.0.push(path.to_path_buf());
    cx.simulate_event(gpui::FileDropEvent::Entered { position: at, paths });
    cx.run_until_parked();
    cx.simulate_event(gpui::FileDropEvent::Submit { position: at });
    cx.run_until_parked();
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn a_mac_app_is_dropped_where_a_file_is_asked_for_and_not_where_a_folder_is(cx: &mut TestAppContext) {
    let base = std::env::temp_dir().join(format!("fuyu-kit-drop-{}", std::process::id()));
    let app = base.join("A.app");
    std::fs::create_dir_all(&app).expect("a folder");
    let (_, log, cx) = form_of(cx, program_and_folder);
    drop_on(cx, "选择… 保存到", &app);
    let on_folder = log.take();
    drop_on(cx, "选择… 应用", &app);
    let on_file = log.take();
    drop_on(cx, "选择… 保存到", &base);
    let plain = log.take();
    let taken = [picks::takes(&app, false), picks::takes(&app, true), picks::takes(&base, false), picks::takes(&base, true)];
    std::fs::remove_dir_all(&base).expect("removed");
    assert_eq!(taken, [true, false, false, true]);
    assert_eq!(on_file, [change("program", Value::Text(app.to_string_lossy().into_owned().into()))]);
    assert!(on_folder.is_empty(), "{on_folder:?}");
    assert_eq!(plain, [change("folder", Value::Text(base.to_string_lossy().into_owned().into()))]);
}

#[test]
fn colours_and_paths_are_read_and_written() {
    assert_eq!(picks::parse("#3B82F6").map(picks::write), Some("#3B82F6".into()));
    assert!(picks::parse("#3B82").is_none() && picks::parse("blue").is_none() && picks::parse("").is_none());
    assert_eq!(picks::end_of("shots"), "shots");
    assert_eq!(picks::end_of("C:\\a\\b\\c"), format!("b{}c", std::path::MAIN_SEPARATOR));
    assert_eq!(picks::end_of(""), "");
}

#[gpui::test]
fn a_row_pointed_at_is_scrolled_to_and_the_mark_goes_away(cx: &mut TestAppContext) {
    let made = Rc::new(RefCell::new(None));
    let kept = Rc::clone(&made);
    let scroll = gpui::ScrollHandle::new();
    let given = scroll.clone();
    let cx = show(cx, move |_, cx| {
        let form = kept.borrow_mut().get_or_insert_with(|| cx.new(|cx| Form::new(spec(), cx))).clone();
        div().flex().flex_col().h(gpui::px(200.0)).child(crate::stack::Stack::new("box").scrolls_by(given.clone()).child(form))
    });
    cx.run_until_parked();
    let form: Entity<Form> = made.borrow().clone().expect("the form was drawn");
    assert_eq!(scroll.offset().y, gpui::px(0.0));

    cx.update(|_, cx| form.update(cx, |form, cx| form.point("sound", Some(scroll.clone()), cx)));
    cx.run_until_parked();
    assert_eq!(scroll.offset().y, gpui::px(0.0));

    cx.update(|_, cx| form.update(cx, |form, cx| form.point("clear", Some(scroll.clone()), cx)));
    cx.run_until_parked();
    assert!(scroll.offset().y < gpui::px(0.0));
    let row = cx.need(Role::Button, "清掉").bounds().expect("it is somewhere");
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    assert!(row.y0 >= 0.0 && row.y1 <= 200.0 * scale, "{row:?}");
    assert!(form.read_with(cx, |form, _| form.pointed.is_some()));

    cx.executor().advance_clock(std::time::Duration::from_secs(2));
    cx.run_until_parked();
    assert!(form.read_with(cx, |form, _| form.pointed.is_none()));
}

#[gpui::test]
fn the_colour_in_use_and_a_short_list_are_told_to_a_screen_reader(cx: &mut TestAppContext) {
    let (_, _, cx) = form(cx);
    assert_eq!(cx.need(Role::List, "常用").size_of_set(), Some(2));
    assert_eq!(cx.need(Role::ListItem, "饭").position_in_set(), Some(1));
    let (_, _, cx) = form_of(cx, picking);
    cx.press(Role::Button, "强调色 #3b82f6");
    assert_eq!(cx.need(Role::Button, "#3B82F6").toggled(), Some(gpui::Toggled::True));
    assert_eq!(cx.need(Role::Button, "#22C55E").toggled(), Some(gpui::Toggled::False));
}

#[gpui::test]
fn a_number_changed_elsewhere_reaches_the_box_once_it_is_left(cx: &mut TestAppContext) {
    let (form, log, cx) = form(cx);
    let shown = |cx: &mut VisualTestContext, value: &str| cx.nodes().iter().any(|node| node.role() == Role::TextInput && node.value() == Some(value));
    cx.press(Role::TextInput, "默认分钟");
    let mut other = spec();
    other.sections[1].fields[0].control.set(&Value::Number(30.0));
    let given = other.clone();
    cx.update(|window, cx| form.update(cx, |form, cx| form.respec(given, window, cx)));
    cx.run_until_parked();
    cx.press(Role::Button, "加 默认分钟");
    cx.wait(400);
    assert_eq!(log.take(), [change("length", Value::Number(31.0))]);
    cx.press(Role::TextInput, "默认分钟");
    cx.keys("end backspace");
    cx.simulate_input("5");
    cx.update(|window, cx| form.update(cx, |form, cx| form.respec(other, window, cx)));
    cx.update(|window, cx| window.blur(cx));
    cx.wait(400);
    assert_eq!(log.take(), [change("length", Value::Number(35.0))]);
    assert!(shown(cx, "35"));
}

#[test]
fn a_menu_grows_with_its_longest_choice_up_to_a_point() {
    let wide = |label: &'static str| spec::select_width(&[Opt::new("a", "短"), Opt::new("b", label)]);
    assert_eq!(wide("Follow global"), 180.0);
    assert!(wide("Only via button or shortcut") > 230.0);
    assert_eq!(wide("一个长得不能再长、谁也不会这么写的选项名字"), 250.0);
}

#[test]
fn a_few_short_options_sit_beside_their_name_and_more_go_below() {
    let choice = |labels: &[&'static str], cards| Control::Choice {
        options: labels.iter().map(|label| Opt::new(*label, *label)).collect(),
        value: "".into(),
        cards,
    };
    assert!(!choice(&["最前面", "最后面"], false).below());
    assert!(!choice(&["Fit the content", "Fixed", "Top strip"], false).below());
    assert!(choice(&["最前面", "最后面"], true).below());
    assert!(choice(&["1", "2", "3", "4", "5"], false).below());
    assert!(choice(&["跟着现在打开的那个窗口", "一直放在主屏幕上"], false).below());
}

fn hosts(rows: &[(&'static str, &'static str)]) -> FormSpec {
    let rows = rows.iter().enumerate().map(|(at, (id, name))| Record {
        id: (*id).into(),
        name: format!("{} · {name}", at + 1).into(),
        cells: vec![Field::new(format!("record hosts 1:{id} name"), "名字", Control::Text { value: (*name).into(), placeholder: "".into() }).wrong(if name.is_empty() { "还没填" } else { "" })],
    }).collect();
    let fields = vec![Field::new("hosts", "主机", Control::Records { rows, min: 1, max: 3, sortable: true, changed: false })];
    FormSpec { name: "连接".into(), search: false, sections: vec![Section { title: "".into(), hint: "".into(), fields }] }
}

fn edits(form: &Entity<Form>, cx: &mut VisualTestContext) -> Log<String> {
    let log = Log::default();
    let told = log.clone();
    cx.update(|_, cx| cx.subscribe(form, move |_, event: &FormAction, _| match event {
        FormAction::Record { edit, .. } => told.add(match edit {
            RecordEdit::Add => "add".into(),
            RecordEdit::Remove(id) => format!("remove {id}"),
            RecordEdit::Move(id, to) => format!("move {id} {to}"),
            RecordEdit::Cell { id, column, value } => format!("{id} {column} {value:?}"),
            RecordEdit::Reset => "reset".into(),
        }),
        FormAction::Secret { key, replacement } => told.add(format!("{key} {replacement:?}")),
        _ => {}
    }).detach());
    log
}

#[gpui::test]
fn a_table_names_its_rows_and_stops_at_its_first_and_last_one(cx: &mut TestAppContext) {
    let (form, _, cx) = form_of(cx, || hosts(&[("a", "机房"), ("b", "家里")]));
    let log = edits(&form, cx);
    assert_eq!(cx.need(Role::ListItem, "2 · 家里").position_in_set(), Some(1));
    cx.press(Role::Button, "上移 1 · 机房");
    cx.press(Role::Button, "下移 1 · 机房");
    cx.press(Role::Button, "删除 2 · 家里");
    cx.press(Role::Button, "添加 主机");
    assert_eq!(log.take(), ["move a b", "remove b", "add"]);
    cx.update(|window, cx| form.update(cx, |form, cx| form.respec(hosts(&[("a", "机房")]), window, cx)));
    cx.run_until_parked();
    cx.press(Role::Button, "删除 1 · 机房");
    assert!(log.take().is_empty());
}

#[gpui::test]
fn a_new_row_is_ready_to_be_typed_into(cx: &mut TestAppContext) {
    let (form, _, cx) = form_of(cx, || hosts(&[("a", "机房")]));
    let log = edits(&form, cx);
    cx.press(Role::Button, "添加 主机");
    assert_eq!(log.take(), ["add"]);
    cx.update(|window, cx| form.update(cx, |form, cx| form.respec(hosts(&[("a", "机房"), ("b", "")]), window, cx)));
    cx.wait(50);
    cx.simulate_input("nas");
    cx.wait(600);
    assert_eq!(log.take(), ["b name Text(\"nas\")"]);
}

fn credential(kept: bool) -> FormSpec {
    let fields = vec![Field::new("key", "访问密钥", Control::Credential { kept: Some(kept), placeholder: "".into(), revision: 0 })];
    FormSpec { name: "连接".into(), search: false, sections: vec![Section { title: "".into(), hint: "".into(), fields }] }
}

#[gpui::test]
fn a_credential_cannot_be_revealed_and_is_cleared_only_after_asking(cx: &mut TestAppContext) {
    let (form, _, cx) = form_of(cx, || credential(true));
    let log = edits(&form, cx);
    assert!(!cx.nodes().iter().any(|node| node.label() == Some("显示密码")));
    cx.press(Role::PasswordInput, "访问密钥");
    cx.simulate_input("made-up");
    assert_eq!(cx.update(|_, cx| form.read(cx).secrets_held(cx)), [("key".into(), "made-up".into())]);
    cx.keys("enter");
    assert_eq!(log.take(), ["key Some(\"made-up\")"]);
    assert!(cx.update(|_, cx| form.read(cx).secrets_held(cx)).is_empty());
    assert!(cx.nodes().iter().all(|node| node.value() != Some("made-up")));
    cx.press(Role::Button, "清空 访问密钥");
    assert!(log.take().is_empty());
    cx.wait(600);
    cx.press(Role::Button, "真的清空？");
    assert_eq!(log.take(), ["key None"]);
}

#[gpui::test]
fn a_refused_credential_goes_back_into_its_empty_box_for_another_try(cx: &mut TestAppContext) {
    let (form, _, cx) = form_of(cx, || credential(false));
    let log = edits(&form, cx);
    cx.press(Role::PasswordInput, "访问密钥");
    cx.simulate_input("made-up");
    cx.keys("enter");
    assert_eq!(log.take(), ["key Some(\"made-up\")"]);
    assert!(cx.update(|window, cx| form.update(cx, |form, cx| form.give_back("key", "made-up", window, cx))));
    assert!(!cx.update(|window, cx| form.update(cx, |form, cx| form.give_back("key", "older", window, cx))));
    cx.keys("enter");
    assert_eq!(log.take(), ["key Some(\"made-up\")"]);
}

#[test]
fn items_respect_limits_above_hundred_and_files_set_clears_empty_text() {
    assert!(!items::full(100, 150));
    assert!(!items::full(149, 150));
    assert!(items::full(150, 150));
    assert!(items::full(100, 0));
    assert!(items::full(3, 3));
    let mut files = Control::Files { paths: vec!["/a".into()], multiple: false, folder: false };
    files.set(&Value::Text("".into()));
    assert_eq!(files.value(), Some(Value::Text("".into())));
}

#[gpui::test]
fn embed_shows_loading_until_load_fails(cx: &mut TestAppContext) {
    let made = Rc::new(RefCell::new(None));
    let kept = Rc::clone(&made);
    let requests = Rc::new(RefCell::new(Vec::new()));
    let logged = Rc::clone(&requests);
    let cx = show(cx, move |_, cx| {
        let form = kept.borrow_mut().get_or_insert_with(|| {
            let fields = vec![Field::new("view", "预览", Control::Embed { revision: 1, height: Some(120), fallback: "加载失败".into() })];
            let form = cx.new(|cx| Form::new(FormSpec { sections: vec![Section { fields, ..Section::default() }], ..FormSpec::default() }, cx));
            let logged = Rc::clone(&logged);
            cx.subscribe(&form, move |_, event: &FormAction, _| {
                if let FormAction::Load { key, request } = event {
                    logged.borrow_mut().push((key.clone(), *request));
                }
            }).detach();
            form
        }).clone();
        div().child(form)
    });
    cx.simulate_resize(gpui::size(gpui::px(420.0), gpui::px(300.0)));
    cx.run_until_parked();
    cx.need(Role::Status, "加载中");
    assert!(cx.node(Role::Button, "重试").is_none());
    let (key, request) = requests.borrow().last().cloned().expect("load requested");
    let form: Entity<Form> = made.borrow().clone().expect("form created");
    cx.update(|_, cx| form.update(cx, |form, cx| form.loaded(&key, request, None, cx)));
    cx.run_until_parked();
    assert!(cx.node(Role::Status, "加载中").is_none());
    cx.need(Role::Button, "重试");
}

#[gpui::test]
fn an_embed_without_a_set_height_grows_to_what_it_draws(cx: &mut TestAppContext) {
    let (form, _, cx) = form_of(cx, || {
        let fields = vec![
            Field::new("view", "预览", Control::Embed { revision: 1, height: None, fallback: "加载失败".into() }),
            Field::new("after", "后面", Control::Toggle(false)),
        ];
        FormSpec { sections: vec![Section { fields, ..Section::default() }], ..FormSpec::default() }
    });
    let requests = Rc::new(RefCell::new(Vec::new()));
    let logged = Rc::clone(&requests);
    cx.update(|_, cx| {
        cx.subscribe(&form, move |_, event: &FormAction, _| {
            if let FormAction::Load { key, request } = event { logged.borrow_mut().push((key.clone(), *request)); }
        }).detach();
    });
    cx.simulate_resize(gpui::size(gpui::px(420.0), gpui::px(900.0)));
    cx.update(|_, cx| form.update(cx, |form, cx| form.retry("view", cx)));
    cx.run_until_parked();
    let (key, request) = requests.borrow().last().cloned().expect("load requested");
    let draw: crate::Draw = Rc::new(|_, _| gpui::div().h(gpui::px(500.0)).into_any_element());
    cx.update(|_, cx| form.update(cx, |form, cx| form.loaded(&key, request, Some(draw), cx)));
    cx.run_until_parked();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let after = cx.need(Role::Switch, "后面").bounds().unwrap();
    assert!(after.y0 / scale > 500.0, "{}", after.y0 / scale);
    assert_eq!(requests.borrow().len(), 1);
}

#[gpui::test]
fn slider_escape_emits_form_canceled(cx: &mut TestAppContext) {
    let canceled = Log::default();
    let tell_cancel = canceled.clone();
    let kept = RefCell::new(None);
    let cx = show(cx, move |_, cx| {
        let mut kept = kept.borrow_mut();
        let form = kept.get_or_insert_with(|| {
            let control = Control::Slider { value: 40.0, limits: Limits { min: 0.0, max: 100.0, step: 10.0 }, unit: "%".into(), bound: None };
            let fields = vec![Field::new("opacity", "不透明度", control)];
            let form = cx.new(|cx| Form::new(FormSpec { sections: vec![Section { fields, ..Section::default() }], ..FormSpec::default() }, cx));
            let tell_cancel = tell_cancel.clone();
            cx.subscribe(&form, move |_, event: &FormCanceled, _| tell_cancel.add(event.key.clone())).detach();
            form
        });
        div().child(form.clone())
    });
    let node = cx.need(Role::Slider, "不透明度").bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let at = gpui::point(gpui::px(((node.x0 + node.x1) / (scale * 2.0)) as f32), gpui::px(((node.y0 + node.y1) / (scale * 2.0)) as f32));
    cx.simulate_mouse_down(at, gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_move(gpui::point(at.x + gpui::px(20.0), at.y), gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.run_until_parked();
    cx.keys("escape");
    assert_eq!(canceled.take(), ["opacity"]);
}

#[gpui::test]
fn temporarily_blocking_a_slider_keeps_its_slot_and_focus(cx: &mut TestAppContext) {
    fn make(value: f64, blocked: &'static str) -> FormSpec {
        let control = Control::Slider { value, limits: Limits { min: 0.0, max: 100.0, step: 10.0 }, unit: "%".into(), bound: None };
        let field = Field::new("opacity", "不透明度", control).blocked(blocked);
        FormSpec { name: "外观".into(), search: false, sections: vec![Section { fields: vec![field], ..Section::default() }] }
    }
    let (moved, canceled) = (Log::default(), Log::default());
    let (form, changed, cx) = form_of(cx, || make(40.0, ""));
    let (tell_move, tell_cancel) = (moved.clone(), canceled.clone());
    cx.update(|_, cx| {
        cx.subscribe(&form, move |_, event: &FormMoved, _| tell_move.add(event.value)).detach();
        cx.subscribe(&form, move |_, event: &FormCanceled, _| tell_cancel.add(event.key.clone())).detach();
    });

    let bounds = cx.need(Role::Slider, "不透明度").bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let at = |share: f64| gpui::point(gpui::px(((bounds.x0 + (bounds.x1 - bounds.x0) * share) / scale) as f32), gpui::px(((bounds.y0 + bounds.y1) / (scale * 2.0)) as f32));
    cx.simulate_mouse_down(at(0.7), gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(!moved.take().is_empty());
    let (slot, focus) = cx.update(|window, cx| (form.read(cx).sliders["opacity"].entity_id(), window.focused(cx).expect("slider focused")));

    cx.update(|window, cx| form.update(cx, |form, cx| form.respec(make(40.0, "正在保存"), window, cx)));
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| form.read(cx).sliders["opacity"].entity_id()), slot);
    assert_eq!(cx.update(|window, cx| window.focused(cx)), Some(focus.clone()));
    assert_eq!(canceled.take(), ["opacity"]);

    cx.simulate_mouse_move(at(0.8), gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.simulate_mouse_up(at(0.8), gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.keys("right");
    cx.wait(300);
    assert!(moved.take().is_empty() && changed.take().is_empty());

    cx.update(|window, cx| form.update(cx, |form, cx| form.respec(make(40.0, ""), window, cx)));
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| form.read(cx).sliders["opacity"].entity_id()), slot);
    assert_eq!(cx.update(|window, cx| window.focused(cx)), Some(focus));

    cx.keys("right");
    cx.wait(300);
    assert_eq!(moved.take(), [50.0]);
    assert_eq!(changed.take(), [change("opacity", Value::Number(50.0))]);

    cx.simulate_mouse_down(at(0.2), gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.simulate_mouse_move(at(0.8), gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.simulate_mouse_up(at(0.8), gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(!moved.take().is_empty());
    assert_eq!(changed.take().len(), 1);
}

#[gpui::test]
fn focus_field_focuses_an_enabled_toggle_and_skips_a_blocked_one(cx: &mut TestAppContext) {
    let (form, log, cx) = form(cx);
    assert!(!cx.update(|window, cx| form.update(cx, |form, cx| form.focus_field("again", window, cx))));
    assert!(cx.update(|window, cx| form.update(cx, |form, cx| form.focus_field("sound", window, cx))));
    cx.redraw();
    cx.keys("space");
    assert_eq!(log.take(), [change("sound", Value::Flag(false))]);
}

#[gpui::test]
fn respec_keeps_blurred_error_draft_and_updates_clean_focused_input(cx: &mut TestAppContext) {
    fn make(on: bool, text: &'static str, note: &'static str) -> FormSpec {
        FormSpec {
            name: "设置".into(),
            search: false,
            sections: vec![Section {
                fields: vec![
                    Field::new("on", "开关", Control::Toggle(on)),
                    Field::new("at", "时间", Control::Time { value: "09:00".into() }),
                    Field::new("name", "名字", Control::Text { value: text.into(), placeholder: "".into() }),
                    Field::new("note", "备注", Control::Long { value: note.into(), placeholder: "".into(), lines: 2 }),
                ],
                ..Section::default()
            }],
        }
    }
    let (form, log, cx) = form_of(cx, || make(false, "old", "old-note"));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.press(Role::TextInput, "时间");
    cx.keys("secondary-a");
    cx.simulate_input("25:00");
    cx.update(|window, cx| window.blur(cx));
    cx.redraw();
    assert_eq!(cx.need(Role::TextInput, "时间").value(), Some("25:00"));
    cx.update(|window, cx| form.update(cx, |form, cx| form.respec(make(true, "old", "old-note"), window, cx)));
    cx.redraw();
    assert_eq!(cx.need(Role::TextInput, "时间").value(), Some("25:00"));

    cx.press(Role::TextInput, "名字");
    cx.update(|window, cx| form.update(cx, |form, cx| form.respec(make(true, "new", "new-note"), window, cx)));
    cx.redraw();
    assert_eq!(cx.need(Role::TextInput, "名字").value(), Some("new"));
    cx.keys("end");
    cx.simulate_input("2");
    cx.update(|window, cx| window.blur(cx));
    cx.wait(400);
    assert_eq!(log.take(), [change("name", Value::Text("new2".into()))]);

    cx.press(Role::MultilineTextInput, "备注");
    cx.update(|window, cx| form.update(cx, |form, cx| form.respec(make(true, "new2", "fresh"), window, cx)));
    cx.redraw();
    assert_eq!(cx.need(Role::MultilineTextInput, "备注").value(), Some("fresh"));
    cx.keys("end");
    cx.simulate_input("!");
    cx.wait(400);
    assert_eq!(log.take(), [change("note", Value::Text("fresh!".into()))]);
    cx.update(|window, cx| form.update(cx, |form, cx| form.respec(make(true, "new2", "fresh"), window, cx)));
    cx.redraw();
    assert_eq!(cx.need(Role::MultilineTextInput, "备注").value(), Some("fresh!"));
    cx.simulate_input("?");
    cx.update(|window, cx| window.blur(cx));
    cx.wait(400);
    assert_eq!(log.take(), [change("note", Value::Text("fresh!?".into()))]);
}

#[gpui::test]
fn record_cells_with_plain_column_keys_stay_isolated_and_emit_cell_edits(cx: &mut TestAppContext) {
    fn plain_hosts() -> FormSpec {
        let row = |id: &'static str, name: &'static str, host: &'static str| Record {
            id: id.into(),
            name: name.into(),
            cells: vec![Field::new("host", format!("地址 {id}"), Control::Text { value: host.into(), placeholder: "".into() })],
        };
        let rows = vec![row("a", "1 · 机房", "10.0.0.1"), row("b", "2 · 家里", "10.0.0.2")];
        let fields = vec![Field::new("hosts", "主机", Control::Records { rows, min: 1, max: 3, sortable: false, changed: false })];
        FormSpec { name: "连接".into(), search: false, sections: vec![Section { title: "".into(), hint: "".into(), fields }] }
    }
    let (form, _, cx) = form_of(cx, plain_hosts);
    let log = edits(&form, cx);
    assert_eq!(cx.need(Role::TextInput, "地址 a").value(), Some("10.0.0.1"));
    assert_eq!(cx.need(Role::TextInput, "地址 b").value(), Some("10.0.0.2"));
    cx.press(Role::TextInput, "地址 a");
    cx.keys("end");
    cx.simulate_input("9");
    cx.update(|window, cx| window.blur(cx));
    cx.wait(400);
    assert_eq!(log.take(), ["a host Text(\"10.0.0.19\")"]);
    assert_eq!(cx.need(Role::TextInput, "地址 b").value(), Some("10.0.0.2"));
}

#[gpui::test]
fn color_picker_preserves_hue_and_strength_through_black(cx: &mut TestAppContext) {
    let (_, log, cx) = form_of(cx, picking);
    cx.press(Role::Button, "强调色 #3b82f6");
    let hue_before = cx.need(Role::Slider, "色相").numeric_value().unwrap();
    let strength_before = cx.need(Role::Slider, "鲜艳").numeric_value().unwrap();
    assert!(hue_before > 0.0 && strength_before > 0.0);

    let drag_slider = |label: &str, share: f64, cx: &mut VisualTestContext| {
        let bounds = cx.need(Role::Slider, label).bounds().unwrap();
        let scale = cx.update(|window, _| f64::from(window.scale_factor()));
        let x = (bounds.x0 + (bounds.x1 - bounds.x0) * share) / scale;
        let y = (bounds.y0 + bounds.y1) / (2.0 * scale);
        let at = gpui::point(gpui::px(x as f32), gpui::px(y as f32));
        cx.simulate_mouse_down(at, gpui::MouseButton::Left, gpui::Modifiers::default());
        cx.simulate_mouse_move(at, gpui::MouseButton::Left, gpui::Modifiers::default());
        cx.simulate_mouse_up(at, gpui::MouseButton::Left, gpui::Modifiers::default());
        cx.run_until_parked();
    };
    drag_slider("明暗", 0.0, cx);
    assert_eq!(log.take(), [change("color", Value::Text("#000000".into()))]);
    assert_eq!(cx.need(Role::Slider, "色相").numeric_value(), Some(hue_before));
    assert_eq!(cx.need(Role::Slider, "鲜艳").numeric_value(), Some(strength_before));

    let bounds = cx.need(Role::Slider, "明暗").bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let start = gpui::point(gpui::px((bounds.x0 / scale) as f32), gpui::px(((bounds.y0 + bounds.y1) / (2.0 * scale)) as f32));
    let mid = gpui::point(gpui::px(((bounds.x0 + bounds.x1) / (2.0 * scale)) as f32), start.y);
    cx.simulate_mouse_down(start, gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_move(mid, gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.run_until_parked();
    cx.keys("escape");
    cx.simulate_mouse_up(mid, gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(log.take().is_empty());
    assert_eq!(cx.need(Role::Slider, "色相").numeric_value(), Some(hue_before));
    assert_eq!(cx.need(Role::Slider, "鲜艳").numeric_value(), Some(strength_before));

    drag_slider("明暗", 0.5, cx);
    let sent = log.take();
    assert_eq!(sent.len(), 1);
    let FormEvent::Change { value: Value::Text(hex), .. } = &sent[0] else { panic!("{sent:?}") };
    let restored = picks::parse(hex).expect("valid hex");
    assert!(restored.s > 0.5, "color stays chromatic after lifting lightness: {hex}");
}
