mod world;

use std::collections::BTreeMap;

use fuyu_plugin::api::{Contract, Frame, Inbound, Outbound, PROTOCOL, Point, Start, raw};
use fuyu_plugin::fake::{Fake, LOCALES, assert_texts};
use fuyu_plugin::view::{Button, IconSource, Size};
use fuyu_plugin::{Node, Plugin, Runtime, Surface};
use fuyu_system_data::text::Spelling;
use fuyu_system_desktop::apps::AppsV1;
use launcher::{LIST, Launcher, QUICK};
use serde_json::json;
use world::{MENU, World, app, page, path, shows, titles};

fn all(world: &World) -> Fake<Launcher> {
    let mut fake = world.fake().setting("emptyView", "all").start();
    fake.show(&page());
    fake
}

#[test]
fn texts_match() {
    assert_texts(Launcher::TEXT);
}

#[test]
fn nothing_recent_yet_shows_the_quick_tiles_and_asks_for_a_few_letters() {
    let world = World::with(vec![app("Notepad", ""), app("Paint", "")]);
    let mut fake = world.open();
    assert!(titles(&mut fake, LIST).is_empty());
    assert!(shows(&mut fake, &page(), "输入几个字母找应用。"));
    let tiles: Vec<String> = fake.rows(&page(), QUICK, 0, 16).iter().map(|row| row.id.clone()).collect();
    assert_eq!(tiles, ["builtin:terminal", "builtin:files", "builtin:calculator", "builtin:settings"]);
}

#[test]
fn all_apps_can_be_shown_with_an_empty_search() {
    let world = World::with(vec![app("Notepad", ""), app("Paint", "")]);
    let mut fake = all(&world);
    assert_eq!(titles(&mut fake, LIST), ["Notepad", "Paint"]);
    assert!(shows(&mut fake, &page(), "全部应用"));
}

#[test]
fn typing_finds_by_name_initials_camel_case_and_folder() {
    let world = World::with(vec![
        app("Visual Studio Code", ""),
        app("PowerPoint", ""),
        app("Paint", "Tools"),
        app("Notepad", ""),
    ]);
    let mut fake = world.open();
    for (typed, first) in [("vsc", "Visual Studio Code"), ("pp", "PowerPoint"), ("tool", "Paint"), ("note", "Notepad")] {
        fake.type_into(&page(), "search", typed);
        assert_eq!(titles(&mut fake, LIST).first().map(String::as_str), Some(first), "{typed}");
    }
    fake.type_into(&page(), "search", "zzz");
    assert!(titles(&mut fake, LIST).is_empty());
    assert!(shows(&mut fake, &page(), "没有匹配的应用。"));
}

#[test]
fn chinese_names_are_found_by_pinyin() {
    let world = World::with(vec![app("网易云音乐", ""), app("Notepad", "")]);
    world.text.answer(vec![Spelling { full: "wangyiyunyinyue".into(), initials: "wyyyy".into() }]);
    let mut fake = world.open();
    for typed in ["wyy", "wangyiyun", "yinyue"] {
        fake.type_into(&page(), "search", typed);
        assert_eq!(titles(&mut fake, LIST), ["网易云音乐"], "{typed}");
    }
    assert_eq!(world.text.asked().len(), 1);
}

#[test]
fn enter_opens_the_first_match_folds_the_island_and_remembers_it() {
    let world = World::with(vec![app("Notepad", ""), app("Paint", "")]);
    let mut fake = world.open();
    fake.submit(&page(), "search", "pai");
    assert_eq!(world.desk.launched(), [path("Paint")]);
    assert_eq!(world.island.asked(), [None]);
    assert!(fake.take_edits().iter().any(|(_, key, _)| key == "search"));
    assert_eq!(titles(&mut fake, LIST), ["Paint"]);
    assert!(shows(&mut fake, &page(), "最近使用"));
    let saved = fake.saved().expect("state");
    assert_eq!(saved["usage"][path("Paint").to_lowercase()]["count"], 1);
}

#[test]
fn the_island_stays_open_and_nothing_is_recorded_when_told_so() {
    let world = World::with(vec![app("Notepad", "")]);
    let mut fake = world.fake().setting("autoCollapse", false).setting("recordRecent", false).start();
    fake.show(&page());
    fake.submit(&page(), "search", "note");
    assert_eq!(world.desk.launched(), [path("Notepad")]);
    assert!(world.island.asked().is_empty());
    assert!(titles(&mut fake, LIST).is_empty());
}

#[test]
fn used_apps_come_first_and_the_count_can_be_shown() {
    let world = World::with(vec![app("Alpha", ""), app("Beta", "")]);
    let mut fake = world.fake().setting("emptyView", "all").setting("showCount", true).start();
    fake.show(&page());
    fake.tap(&page(), &path("Beta"));
    assert_eq!(titles(&mut fake, LIST), ["Beta", "Alpha"]);
    assert!(fake.row_texts(&page(), LIST, 0, 1).iter().any(|text| text == "1 次"));
}

#[test]
fn only_as_many_recent_apps_as_chosen_are_shown() {
    let names = ["A1", "A2", "A3", "A4", "A5"];
    let world = World::with(names.iter().map(|name| app(name, "")).collect());
    let mut fake = world.fake().setting("recentShown", 4).setting("autoCollapse", false).start();
    fake.show(&page());
    for name in names {
        fake.submit(&page(), "search", &name.to_lowercase());
        fake.pass(1000);
    }
    assert_eq!(titles(&mut fake, LIST), ["A5", "A4", "A3", "A2"]);
}

#[test]
fn a_failed_launch_says_why() {
    let world = World::with(vec![app("Notepad", "")]);
    world.desk.refuse(&path("Notepad"));
    let mut fake = world.open();
    fake.submit(&page(), "search", "note");
    assert!(shows(&mut fake, &page(), "打开失败：it is gone"));
    assert!(world.island.asked().is_empty());
}

#[test]
fn a_program_on_a_network_share_asks_once() {
    let mut share = app("Tool", "");
    share.path = "//server/share/Tool.exe".into();
    let world = World::with(vec![share]);
    let mut fake = world.open();
    fake.submit(&page(), "search", "tool");
    assert!(world.desk.launched().is_empty());
    assert!(shows(&mut fake, &page(), "打开网络共享里的程序"));
    assert!(shows(&mut fake, &page(), "//server/share/Tool.exe"));
    fake.click(&page(), "取消");
    assert!(world.desk.launched().is_empty());
    fake.submit(&page(), "search", "tool");
    fake.click(&page(), "打开");
    assert_eq!(world.desk.launched().len(), 1);
    fake.submit(&page(), "search", "tool");
    assert_eq!(world.desk.launched().len(), 2);
}

#[test]
fn a_hidden_app_is_gone_until_undone_or_restored() {
    let world = World::with(vec![app("Notepad", ""), app("Paint", "")]);
    let mut fake = all(&world);
    fake.pick_row(&page(), LIST, &[&path("Paint")], "在启动台里隐藏");
    assert_eq!(titles(&mut fake, LIST), ["Notepad"]);
    assert!(shows(&mut fake, &page(), "已在启动台里隐藏「Paint」。"));
    let settings = Surface::new(Point::Settings, "manage");
    fake.show(&settings);
    assert!(shows(&mut fake, &settings, "找到 1 个应用，排除了 1 个。"));
    fake.fill(&settings, &format!("include:{}", path("Paint")), serde_json::Value::Null);
    assert_eq!(titles(&mut fake, LIST), ["Notepad", "Paint"]);
    fake.fill(&settings, "find", "pain");
    fake.fill(&settings, &format!("exclude:{}", path("Paint")), serde_json::Value::Null);
    assert_eq!(titles(&mut fake, LIST), ["Notepad"]);
}

#[test]
fn same_names_show_their_folders() {
    let world = World::with(vec![app("Setup", "Vendor A"), app("Setup", "Vendor B"), app("Paint", "Tools")]);
    let mut fake = all(&world);
    let texts = fake.row_texts(&page(), LIST, 0, 3);
    assert!(texts.contains(&"Vendor A".to_owned()) && texts.contains(&"Vendor B".to_owned()));
    assert!(!texts.contains(&"Tools".to_owned()));
}

#[test]
fn a_newly_installed_app_appears_and_old_icons_are_let_go() {
    let world = World::with(vec![app("Notepad", "")]);
    let mut fake = all(&world);
    assert_eq!(world.painter.asked.lock().expect("asked").len(), 1);
    world.desk.set(vec![app("Notepad", ""), app("Zed", "")]);
    fake.emit(AppsV1::changed(), &());
    assert_eq!(titles(&mut fake, LIST), ["Notepad", "Zed"]);
    assert_eq!(world.painter.released.lock().expect("released").first(), Some(&1));
}

#[test]
fn the_rescan_command_says_how_many_were_found() {
    let world = World::with(vec![app("Notepad", "")]);
    let mut fake = world.open();
    world.desk.set(vec![app("Notepad", ""), app("Paint", "")]);
    fake.command("rescan");
    assert!(shows(&mut fake, &page(), "已重新扫描，找到 2 个应用。"));
}

#[test]
fn many_installed_apps_are_all_listed() {
    let apps: Vec<_> = (0..700).map(|at| app(&format!("App {at:03}"), "")).collect();
    let world = World::with(apps);
    let mut fake = all(&world);
    fake.type_into(&page(), "search", "app 699");
    assert_eq!(titles(&mut fake, LIST), ["App 699"]);
    assert!(path("App 699").starts_with(MENU));
}

#[test]
fn quick_tiles_open_the_system_tools() {
    let world = World::with(Vec::new());
    let mut fake = world.open();
    fake.tap(&page(), "builtin:terminal");
    fake.tap(&page(), "builtin:files");
    fake.tap(&page(), "builtin:calculator");
    fake.tap(&page(), "builtin:settings");
    assert_eq!(world.desk.launched(), ["C:/Windows/System32/cmd.exe", "C:/Windows/explorer.exe", "C:/Windows/System32/calc.exe"]);
    assert_eq!(world.shell.opened(), ["ms-settings:"]);
    assert!(fake.saved().is_none_or(|saved| saved["usage"] == json!({})));
}

#[test]
fn a_store_terminal_is_preferred_when_installed() {
    let mut terminal = app("Terminal", "");
    terminal.path = r"shell:AppsFolder\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App".into();
    let world = World::with(vec![terminal.clone()]);
    let mut fake = world.open();
    fake.tap(&page(), "builtin:terminal");
    assert_eq!(world.desk.launched(), [terminal.path]);
}

#[test]
fn on_a_mac_the_tiles_use_the_mac_tools() {
    let world = World::with(Vec::new());
    let mut fake = world.fake().system("macos").start();
    fake.show(&page());
    fake.tap(&page(), "builtin:terminal");
    fake.tap(&page(), "builtin:files");
    assert_eq!(world.desk.launched(), ["/System/Applications/Utilities/Terminal.app"]);
    assert_eq!(world.shell.opened(), [world::HOME]);
}

#[test]
fn quick_tiles_can_be_added_removed_moved_and_restored() {
    let world = World::with(vec![app("Paint", "")]);
    let mut fake = all(&world);
    fake.pick_row(&page(), LIST, &[&path("Paint")], "放进快捷启动");
    let ids = |fake: &mut Fake<Launcher>| -> Vec<String> {
        fake.rows(&page(), QUICK, 0, 16).iter().map(|row| row.id.clone()).collect()
    };
    let paint = format!("path:{}", path("Paint").to_lowercase());
    assert_eq!(ids(&mut fake).last(), Some(&paint));
    fake.pick_row(&page(), QUICK, &[&paint], "往前移");
    assert_eq!(ids(&mut fake)[3], paint);
    fake.pick_row(&page(), QUICK, &["builtin:terminal"], "从快捷启动移除");
    assert!(!ids(&mut fake).contains(&"builtin:terminal".to_owned()));
    fake.click(&page(), "放回「终端」");
    assert_eq!(ids(&mut fake).last(), Some(&"builtin:terminal".to_owned()));
    fake.move_row(&page(), QUICK, "builtin:terminal", "", Some("builtin:files"));
    assert_eq!(ids(&mut fake)[0], "builtin:terminal");
    fake.tap(&page(), &paint);
    assert_eq!(world.desk.launched(), [path("Paint")]);
}

#[test]
fn quick_launch_holds_sixteen_and_only_programs() {
    let names: Vec<String> = (0..20).map(|at| format!("Tool {at:02}")).collect();
    let world = World::with(names.iter().map(|name| app(name, "")).collect());
    let settings = Surface::new(Point::Settings, "manage");
    let mut fake = all(&world);
    fake.show(&settings);
    for name in &names {
        fake.fill(&settings, "program", path(name));
    }
    assert_eq!(fake.rows(&page(), QUICK, 0, 40).len(), 16);
    assert!(shows(&mut fake, &settings, "快捷启动最多放 16 个。"));
    fake.fill(&settings, "program", "C:/Users/me/notes.txt");
    assert!(shows(&mut fake, &settings, "只能添加程序或快捷方式。"));
    fake.fill(&settings, "program", "C:/Users/me/AppData/Local/Temp/setup.exe");
    assert!(shows(&mut fake, &settings, "临时文件夹里的程序不能放进快捷启动。"));
}

#[test]
fn on_a_mac_only_apps_can_be_added_and_the_words_say_so() {
    let world = World::with(Vec::new());
    let settings = Surface::new(Point::Settings, "manage");
    let quick = json!([{ "path": "C:/a.lnk", "name": "Old" }]);
    let mut fake = world.fake().system("macos").state(json!({ "imported": true, "quick": quick })).start();
    fake.show(&page());
    fake.show(&settings);
    for words in ["选一个应用放进快捷启动", "也可以直接选一个应用。", "这些文件夹里的应用也会列出来"] {
        assert!(shows(&mut fake, &settings, words), "{words}");
    }
    fake.fill(&settings, "program", "/Applications/A.app");
    assert!(shows(&mut fake, &settings, "「A」已放进快捷启动。"));
    for path in ["C:/b.lnk", "/Users/me/notes.txt"] {
        fake.fill(&settings, "program", path);
        assert!(shows(&mut fake, &settings, "只能添加应用。"), "{path}");
    }
    let ids: Vec<String> = fake.rows(&page(), QUICK, 0, 16).iter().map(|row| row.id.clone()).collect();
    assert_eq!(ids, ["path:c:/a.lnk", "path:/applications/a.app"]);
    for locale in LOCALES {
        let mut fake = world.fake().system("macos").locale(locale).start();
        fake.show(&settings);
        fake.audit(&settings);
        fake.fill(&settings, "program", "C:/b.lnk");
        fake.audit(&settings);
    }
}

#[test]
fn a_mac_app_is_not_a_program_on_windows() {
    let world = World::with(Vec::new());
    let settings = Surface::new(Point::Settings, "manage");
    let mut fake = world.open();
    fake.show(&settings);
    fake.fill(&settings, "program", "/Applications/A.app");
    assert!(shows(&mut fake, &settings, "只能添加程序或快捷方式。"));
}

fn on_card() -> Surface {
    Surface::new(Point::Widget, "quick")
}

#[test]
fn the_widget_opens_what_is_pressed_without_folding_and_says_what_went_wrong() {
    let world = World::with(vec![app("Paint", "")]);
    let mut fake = world.fake().start();
    fake.show(&on_card());
    fake.click(&on_card(), "文件");
    assert_eq!(world.desk.launched(), ["C:/Windows/explorer.exe"]);
    assert!(world.island.asked().is_empty());
    world.desk.refuse("C:/Windows/explorer.exe");
    fake.click(&on_card(), "文件");
    assert!(shows(&mut fake, &on_card(), "打开失败"));
    fake.click(&on_card(), "知道了");
    assert!(shows(&mut fake, &on_card(), "计算器"));
    fake.click(&on_card(), "文件");
    fake.hide(&on_card());
    assert!(!shows(&mut fake, &on_card(), "打开失败"), "it is not there the next time");
}

#[test]
fn a_network_program_on_the_widget_is_asked_about_on_the_page() {
    let tool = "//server/share/Tool.exe";
    let world = World::with(Vec::new());
    let quick = json!([{ "path": tool, "name": "Tool" }]);
    let mut fake = world.fake().state(json!({ "imported": true, "quick": quick })).start();
    fake.show(&on_card());
    fake.click(&on_card(), "Tool");
    assert!(world.desk.launched().is_empty());
    assert_eq!(world.island.asked(), [Some("main".to_owned())]);
    fake.hide(&on_card());
    fake.show(&page());
    assert!(shows(&mut fake, &page(), tool));
    fake.click(&page(), "打开");
    assert_eq!(world.desk.launched(), [tool]);
    assert_eq!(world.island.asked(), [Some("main".to_owned()), None]);
}

#[test]
fn an_app_without_an_icon_shows_its_first_letter_on_the_widget() {
    let world = World::with(vec![app("paint", "")]);
    let quick = json!([{ "path": path("paint"), "name": "paint" }]);
    let state = json!({ "imported": true, "quick": quick });
    let mut fake = world.fake().state(state.clone()).start();
    let face = |fake: &mut Fake<Launcher>| match buttons(&fake.render(&on_card())).remove(0).icon {
        Some(IconSource::Emoji(letter)) => letter,
        Some(IconSource::Asset(own)) => own,
        other => panic!("{other:?}"),
    };
    assert_eq!(face(&mut fake), "P");
    fake.show(&on_card());
    assert_eq!(face(&mut fake), "blob:1");
}

fn buttons(node: &Node) -> Vec<Button> {
    match node {
        Node::Button(made) => vec![made.clone()],
        Node::Stack(stack) => stack.children.iter().flat_map(buttons).collect(),
        _ => Vec::new(),
    }
}

fn drawn(count: usize, width: u32, height: u32) -> Vec<Button> {
    let quick: Vec<_> = (0..count).map(|at| json!({ "path": path(&format!("App {at}")), "name": format!("App {at}") })).collect();
    let mut runtime = Runtime::<Launcher>::default();
    let start = Start {
        id: 1,
        protocol: PROTOCOL,
        settings: BTreeMap::new(),
        state: Some(raw(&json!({ "imported": true, "quick": quick })).expect("json")),
        memory: None,
        locale: "zh-CN".into(),
        utc_offset_min: 0,
        data_dir: String::new(),
        system: "windows".into(),
    };
    let _ = runtime.turn(vec![Ok(Inbound::Start(Box::new(start)))]);
    let frame = Frame { width, height, dark: true };
    let out = runtime.turn(vec![Ok(Inbound::Render { id: 2, surface: on_card(), frame })]);
    let body = out.into_iter().find_map(|message| match message {
        Outbound::Done { id: 2, body } => Some(body),
        _ => None,
    });
    buttons(&serde_json::from_str(body.expect("a tree").get()).expect("a node"))
}

fn stays_inside(count: usize, width: u32, height: u32) -> usize {
    let tiles = drawn(count, width, height);
    let side = match tiles.first().expect("a tile").size {
        Size::Xl => 36,
        Size::L => 32,
        Size::M => 28,
        other => panic!("{other:?}"),
    };
    let columns = (width + 4) / (side + 4);
    let rows = u32::try_from(tiles.len()).expect("a few").div_ceil(columns);
    assert!(rows * (side + 4) - 4 <= height, "{count} tiles of {side} do not fit into {width} by {height}");
    tiles.len()
}

#[test]
fn the_small_widget_cuts_no_icon() {
    let shown = [1, 4, 5, 9, 16].map(|count| stays_inside(count, 96, 98));
    assert_eq!(shown, [1, 4, 5, 9, 9]);
}

#[test]
fn the_medium_widget_shows_all_sixteen_and_cuts_no_icon() {
    let shown = [1, 4, 10, 16].map(|count| stays_inside(count, 224, 98));
    assert_eq!(shown, [1, 4, 10, 16]);
}

#[test]
fn every_state_reads_well_in_both_languages_and_in_a_narrow_window() {
    let settings = Surface::new(Point::Settings, "manage");
    for locale in LOCALES {
        let long = "A very long program name ".repeat(8);
        let names: Vec<String> = (0..20).map(|at| format!("{long}{at:02}")).collect();
        let world = World::with(names.iter().map(|name| app(name, "A folder")).collect());
        let fresh = World::default().fake().locale(locale).start();
        let empty = world.fake().state(json!({ "imported": true, "quick": [] })).locale(locale).start();
        let full = world.fake().setting("emptyView", "all").setting("showCount", true).locale(locale).start();
        for mut fake in [fresh, empty, full] {
            for surface in [page(), settings.clone(), on_card()] {
                fake.show(&surface);
                fake.audit(&surface);
            }
            fake.type_into(&page(), "search", "nothing like this");
            fake.audit(&page());
            fake.fill(&settings, "program", "C:/Users/me/notes.txt");
            for surface in [page(), settings.clone(), on_card()] {
                fake.audit(&surface);
            }
        }
    }
}

#[test]
fn a_kept_tile_from_a_temporary_folder_is_not_opened() {
    let world = World::with(Vec::new());
    let quick = json!([{ "path": "C:/Users/me/AppData/Local/Temp/setup.exe", "name": "Setup" }]);
    let mut fake = world.fake().state(json!({ "imported": true, "quick": quick })).start();
    fake.show(&on_card());
    fake.click(&on_card(), "Setup");
    assert!(world.desk.launched().is_empty());
    assert!(shows(&mut fake, &on_card(), "临时文件夹里的程序不能放进快捷启动。"));
}

#[test]
fn letters_that_turn_a_path_around_are_left_out_of_the_question() {
    let mut share = app("Tool", "");
    share.path = "//server/share/Tool\u{202e}txt.exe".into();
    let world = World::with(vec![share]);
    let mut fake = world.open();
    fake.submit(&page(), "search", "tool");
    assert!(fake.texts(&page()).contains(&"//server/share/Tooltxt.exe".to_owned()));
}

#[test]
fn only_the_newest_list_of_apps_counts() {
    let world = World::with(Vec::new());
    let mut fake = world.without_apps().setting("emptyView", "all").start();
    fake.show(&page());
    fake.emit(AppsV1::changed(), &());
    let asked: Vec<u64> = fake.calls().iter().filter(|call| call.service == AppsV1::NAME).map(|call| call.id).collect();
    let [older, newer] = asked[..] else { panic!("{asked:?}") };
    fake.reply(newer, &vec![app("New", "")]);
    fake.reply(older, &vec![app("Old", "")]);
    assert_eq!(titles(&mut fake, LIST), ["New"]);
}

#[test]
fn two_hundred_apps_can_be_hidden() {
    let hidden: Vec<String> = (0..200).map(|at| path(&format!("App {at}"))).collect();
    let world = World::with(vec![app("Paint", "")]);
    let state = json!({ "imported": true, "excluded": hidden });
    let mut fake = world.fake().state(state).setting("emptyView", "all").start();
    fake.show(&page());
    fake.pick_row(&page(), LIST, &[&path("Paint")], "在启动台里隐藏");
    assert_eq!(titles(&mut fake, LIST), ["Paint"]);
    assert!(shows(&mut fake, &page(), "最多排除 200 个应用，请先在设置里恢复一些。"));
}
