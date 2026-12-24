mod world;

use fuyu_plugin::api::Point;
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::{Plugin, Surface};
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
fn the_widget_shows_the_tiles_and_opens_without_folding() {
    let world = World::with(vec![app("Paint", "")]);
    let widget = Surface::new(Point::Widget, "quick");
    let mut fake = world.fake().start();
    fake.show(&widget);
    fake.tap(&widget, "builtin:files");
    assert_eq!(world.desk.launched(), ["C:/Windows/explorer.exe"]);
    assert!(world.island.asked().is_empty());
    world.desk.refuse("C:/Windows/explorer.exe");
    fake.tap(&widget, "builtin:files");
    assert!(shows(&mut fake, &widget, "打开失败"));
}
