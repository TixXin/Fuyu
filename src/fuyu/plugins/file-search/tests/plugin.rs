mod common;

use common::{DOWNLOADS, ES, HOME, World, page, printed, rows};
use file_search::{Act, FileSearch};
use fuyu_contracts_island::IslandV1;
use fuyu_plugin::Plugin;
use fuyu_plugin::api::UserAct;
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::view::Action;
use fuyu_system_data::scan::{Branch, TreePage};
use fuyu_system_machine::process::Output;

#[test]
fn both_languages_have_the_same_words() {
    assert_texts(FileSearch::TEXT);
}

#[test]
fn typing_runs_es_with_the_words_and_lists_what_it_prints() {
    let world = World::windows();
    world.file("C:/work/report.pdf");
    world.file("C:/work/Reports/inside.txt");
    world.es(&["C:\\work\\report.pdf", "C:\\work\\Reports"]);
    let mut fake = world.open();
    fake.type_into(&page(), "q", "  report  2026 ");
    let run = world.process.runs().pop().expect("a run");
    assert_eq!(run.program, ES);
    assert_eq!(run.args, ["-n", "51", "-cp", "65001", "report", "2026"]);
    assert_eq!(run.timeout_ms, Some(4_000));
    assert_eq!(rows(&mut fake), ["C:/work/report.pdf", "C:/work/Reports"]);
    assert!(world.timer.waits().contains(&140));
}

#[test]
fn a_folder_has_the_folder_picture_and_a_file_the_one_of_its_ending() {
    let world = World::windows();
    world.file("C:/w/archive.v2/inside.txt");
    world.file("C:/w/README");
    world.file("C:/w/a.PDF");
    world.es(&["C:\\w\\archive.v2", "C:\\w\\README", "C:\\w\\a.PDF"]);
    let mut fake = world.open();
    fake.type_into(&page(), "q", "a");
    assert_eq!(common::pictures(&mut fake), ["folder", "file", "type:pdf"]);
}

#[test]
fn hits_that_are_gone_from_the_disk_are_not_listed() {
    let world = World::windows();
    world.file("C:/w/there.txt");
    world.es(&["C:\\w\\gone.txt", "C:\\w\\there.txt"]);
    let mut fake = world.open();
    fake.type_into(&page(), "q", "txt");
    assert_eq!(rows(&mut fake), ["C:/w/there.txt"]);
}

#[test]
fn switches_alone_search_nothing() {
    let world = World::windows();
    world.es(&[]);
    let mut fake = world.open();
    fake.type_into(&page(), "q", "- / \"\"");
    assert!(world.process.runs().is_empty());
    assert!(fake.texts(&page()).contains(&"没有找到匹配的文件。".to_owned()));
}

#[test]
fn over_the_limit_says_so() {
    let world = World::windows();
    let lines: Vec<String> = (0..21).map(|at| format!("C:\\w\\{at}.txt")).collect();
    for at in 0..21 {
        world.file(&format!("C:/w/{at}.txt"));
    }
    world.es(&lines.iter().map(String::as_str).collect::<Vec<_>>());
    let mut fake = world.fake().setting("resultLimit", 20).start();
    fake.show(&page());
    fake.type_into(&page(), "q", "txt");
    assert_eq!(rows(&mut fake).len(), 20);
    let texts = fake.texts(&page());
    assert!(texts.contains(&"20+".to_owned()), "{texts:?}");
    assert!(texts.contains(&"已显示前 20 项 · 多输几个字可缩小范围".to_owned()), "{texts:?}");
    assert_eq!(world.process.runs()[0].args[1], "21");
}

#[test]
fn es_on_path_alone_is_enough() {
    let world = World::bare();
    world.file("C:/w/a.txt");
    world.process.set_output("es.exe", printed(&["C:\\w\\a.txt"]));
    let mut fake = world.open();
    fake.type_into(&page(), "q", "a");
    assert_eq!(rows(&mut fake), ["C:/w/a.txt"]);
}

#[test]
fn the_path_the_user_entered_comes_first_and_a_wrong_one_falls_back() {
    let world = World::windows();
    world.file("D:/own/es.exe");
    world.file("C:/w/own.txt");
    world.file("C:/w/auto.txt");
    world.es(&["C:\\w\\auto.txt"]);
    world.process.set_output("D:/own/es.exe", printed(&["C:\\w\\own.txt"]));
    let mut fake = world.fake().setting("esPath", "\"D:\\own\"").start();
    fake.show(&page());
    fake.type_into(&page(), "q", "a");
    assert_eq!(rows(&mut fake), ["C:/w/own.txt"]);

    let mut fake = world.fake().setting("esPath", "D:\\nowhere\\es.exe").start();
    fake.show(&page());
    fake.type_into(&page(), "q", "a");
    assert_eq!(rows(&mut fake), ["C:/w/auto.txt"]);
}

#[test]
fn an_es_that_cannot_be_started_hands_over_to_the_next() {
    let world = World::windows();
    let links = format!("{HOME}/AppData/Local/Microsoft/WinGet/Links/es.exe");
    world.file(&links);
    world.file("C:/w/a.txt");
    world.process.set_output(&links, printed(&["C:\\w\\a.txt"]));
    let mut fake = world.open();
    fake.type_into(&page(), "q", "a");
    assert_eq!(rows(&mut fake), ["C:/w/a.txt"]);
    let programs: Vec<String> = world.process.runs().into_iter().map(|run| run.program).collect();
    assert_eq!(programs, [ES.to_owned(), links]);
}

#[test]
fn es_from_a_winget_package_folder_is_found() {
    let world = World::bare();
    let es = format!("{HOME}/AppData/Local/Microsoft/WinGet/Packages/voidtools.Everything.Cli_Microsoft.Winget.Source_x/es.exe");
    world.file(&es);
    world.file("C:/w/a.txt");
    world.process.set_output(&es, printed(&["C:\\w\\a.txt"]));
    let mut fake = world.open();
    fake.type_into(&page(), "q", "a");
    assert_eq!(rows(&mut fake), ["C:/w/a.txt"]);
}

#[test]
fn without_everything_the_page_says_nothing_until_typing_and_then_offers_the_download() {
    let world = World::bare();
    let mut fake = world.open();
    let texts = fake.texts(&page()).join("\n");
    assert!(texts.contains("输入文件名关键字") && !texts.contains("Everything"), "{texts}");
    fake.type_into(&page(), "q", "a");
    let texts = fake.texts(&page()).join("\n");
    assert!(texts.contains("要用 Everything（voidtools 出品，免费）"), "{texts}");
    assert!(texts.contains("Everything Lite 版不能给其他程序用"), "{texts}");
    fake.click(&page(), "打开下载页");
    assert_eq!(world.shell.opened(), ["https://www.voidtools.com/downloads/"]);
}

#[test]
fn everything_without_es_says_es_is_separate() {
    let world = World::bare();
    world.file("C:/Program Files/Everything/Everything.exe");
    let mut fake = world.open();
    fake.type_into(&page(), "q", "a");
    assert!(fake.texts(&page()).join("\n").contains("es.exe 来搜索"));
}

#[test]
fn a_stopped_everything_is_said_and_searching_again_works() {
    let world = World::windows();
    world.file("C:/w/a.txt");
    world.process.set_output(ES, Output { code: Some(8), ..Output::default() });
    let mut fake = world.open();
    fake.type_into(&page(), "q", "a");
    let texts = fake.texts(&page()).join("\n");
    assert!(texts.contains("没有在运行"), "{texts}");
    world.es(&["C:\\w\\a.txt"]);
    fake.click(&page(), "重新搜索");
    assert_eq!(rows(&mut fake), ["C:/w/a.txt"]);
}

#[test]
fn the_start_button_opens_everything_and_searches_again() {
    let world = World::windows();
    world.file("C:/w/a.txt");
    world.process.set_output(ES, Output { code: Some(8), ..Output::default() });
    let mut fake = world.open();
    fake.type_into(&page(), "q", "a");
    fake.audit(&page());
    world.es(&["C:\\w\\a.txt"]);
    world.process.set_output("explorer.exe", Output { code: Some(1), ..Output::default() });
    fake.click(&page(), "启动 Everything");
    let started = world.process.runs().into_iter().find(|run| run.program == "explorer.exe").expect("started");
    assert_eq!(started.args, ["C:\\Program Files\\Everything\\Everything.exe"]);
    assert!(world.timer.waits().contains(&1_500), "{:?}", world.timer.waits());
    assert_eq!(rows(&mut fake), ["C:/w/a.txt"]);
}

#[test]
fn a_failing_es_shows_what_it_said() {
    let world = World::windows();
    world.process.set_output(ES, Output { code: Some(5), stderr: "x".repeat(900), ..Output::default() });
    let mut fake = world.open();
    fake.type_into(&page(), "q", "a");
    let texts = fake.texts(&page());
    assert!(texts.contains(&"搜索出错".to_owned()) && texts.contains(&"x".repeat(400)), "{texts:?}");
    world.process.set_output(ES, Output { code: Some(6), ..Output::default() });
    fake.type_into(&page(), "q", "ab");
    assert!(fake.texts(&page()).contains(&"es.exe exit 6".to_owned()));
}

#[test]
fn another_system_says_where_file_search_works() {
    let world = World::bare();
    let mut fake = world.fake().system("linux").start();
    fake.show(&page());
    fake.type_into(&page(), "q", "a");
    assert!(fake.texts(&page()).join("\n").contains("Windows（Everything）和 macOS（Spotlight）"));
    assert!(world.process.runs().is_empty());
}

#[test]
fn the_mac_searches_the_home_folder_the_three_folders_or_everything() {
    for (scope, only_in) in [
        ("home", vec!["/Users/t"]),
        ("common", vec!["/Users/t/Desktop", "/Users/t/Documents"]),
        ("all", vec![]),
    ] {
        let world = World::mac();
        world.file("/Users/t/Desktop/a.txt");
        world.file("/Users/t/Documents/b.txt");
        world.process.set_output("mdfind", Output { code: Some(0), stdout: "/Users/t/Desktop/a.txt\n".into(), ..Output::default() });
        let mut fake = world.fake().system("macos").setting("macScope", scope).start();
        fake.show(&page());
        fake.type_into(&page(), "q", "a b");
        let mut wanted: Vec<String> = only_in.iter().flat_map(|folder| ["-onlyin".to_owned(), (*folder).to_owned()]).collect();
        wanted.extend(["-name".to_owned(), "a b".to_owned()]);
        assert_eq!(world.process.runs().pop().map(|run| run.args), Some(wanted), "{scope}");
        assert_eq!(rows(&mut fake), ["/Users/t/Desktop/a.txt"]);
        assert!(fake.texts(&page()).join("\n").contains("⌘↵ 访达"));
    }
}

#[test]
fn a_program_is_opened_by_the_mac_itself() {
    let world = World::mac();
    world.shell.refuse(&[".app"]);
    world.file("/Applications/Safari.app/Contents/Info.plist");
    world.process.set_output("mdfind", Output { code: Some(0), stdout: "/Applications/Safari.app\n".into(), ..Output::default() });
    world.process.set_output("open", printed(&[]));
    let mut fake = world.fake().system("macos").start();
    fake.show(&page());
    fake.type_into(&page(), "q", "safari");
    fake.tap(&page(), "/Applications/Safari.app");
    let run = world.process.runs().pop().expect("a run");
    assert_eq!((run.program.as_str(), run.args), ("open", vec!["/Applications/Safari.app".to_owned()]));
}

#[test]
fn enter_starts_a_program_at_once() {
    let world = World::windows();
    world.shell.refuse(&[".exe"]);
    world.process.set_output("explorer.exe", printed(&[]));
    world.file("C:/w/a.exe");
    world.es(&["C:\\w\\a.exe"]);
    let mut fake = world.fake().start();
    fake.show(&page());
    fake.type_into(&page(), "q", "a");
    fake.tap(&page(), "C:/w/a.exe");
    let run = world.process.runs().pop().unwrap();
    assert_eq!((run.program.as_str(), run.args), ("explorer.exe", vec!["C:\\w\\a.exe".to_owned()]));
}

#[test]
fn a_program_on_a_share_is_started_only_when_chosen_again() {
    let world = World::windows();
    world.shell.refuse(&[".bat"]);
    world.process.set_output("explorer.exe", printed(&[]));
    world.file("//srv/share/a.bat");
    world.es(&["\\\\srv\\share\\a.bat"]);
    let mut fake = world.fake().start();
    fake.show(&page());
    fake.type_into(&page(), "q", "a");
    let started = || world.process.runs().iter().filter(|run| run.program == "explorer.exe").count();
    fake.tap(&page(), "//srv/share/a.bat");
    assert_eq!(started(), 0);
    assert!(fake.texts(&page()).join("\n").contains("网络位置上"));
    fake.tap(&page(), "//srv/share/a.bat");
    assert_eq!(started(), 1);
    fake.tap(&page(), "//srv/share/a.bat");
    assert_eq!(started(), 2);
}

#[test]
fn showing_a_share_program_in_its_folder_is_not_leave_to_start_it() {
    let world = World::windows();
    world.shell.refuse(&[".bat"]);
    world.process.set_output("explorer.exe", printed(&[]));
    world.file("//srv/share/a.bat");
    world.es(&["\\\\srv\\share\\a.bat"]);
    let mut fake = world.fake().start();
    fake.show(&page());
    fake.type_into(&page(), "q", "a");
    fake.tap(&page(), "//srv/share/a.bat");
    fake.click(&page(), "打开所在文件夹");
    assert_eq!(world.shell.revealed(), [["//srv/share/a.bat"]]);
    fake.tap(&page(), "//srv/share/a.bat");
    assert!(!world.process.runs().iter().any(|run| run.program == "explorer.exe"));
}

#[test]
fn on_a_mac_a_program_on_a_mounted_share_or_a_link_to_one_is_started_only_when_chosen_again() {
    for chosen in ["/Volumes/Team/Tool.app", "/Users/t/Desktop/Tool.app"] {
        let world = World::mac();
        world.shell.refuse(&[".app"]);
        world.file("/Volumes/Team/Tool.app/Contents/Info.plist");
        world.fs.on_network("/Volumes/Team");
        world.fs.link("/Users/t/Desktop/Tool.app", "/Volumes/Team/Tool.app");
        world.process.set_output("mdfind", Output { code: Some(0), stdout: format!("{chosen}\n"), ..Output::default() });
        world.process.set_output("open", printed(&[]));
        let mut fake = world.fake().system("macos").start();
        fake.show(&page());
        fake.type_into(&page(), "q", "tool");
        let started = || world.process.runs().iter().filter(|run| run.program == "open").count();
        fake.tap(&page(), chosen);
        assert_eq!(started(), 0, "{chosen}");
        assert!(fake.texts(&page()).join("\n").contains("网络位置上"), "{chosen}");
        fake.tap(&page(), chosen);
        assert_eq!(started(), 1, "{chosen}");
        fake.tap(&page(), chosen);
        assert_eq!(started(), 2, "{chosen}");
    }
}

#[test]
fn opening_folds_the_island_and_showing_in_the_folder_does_too() {
    for collapse in [true, false] {
        let world = World::windows();
        world.file("C:/w/a.txt");
        world.es(&["C:\\w\\a.txt"]);
        let mut fake = world.fake().serve::<IslandV1>(world.island.clone()).setting("autoCollapse", collapse).start();
        fake.show(&page());
        fake.type_into(&page(), "q", "a");
        fake.tap(&page(), "C:/w/a.txt");
        fake.click(&page(), "打开所在文件夹");
        assert_eq!(world.shell.opened(), ["C:/w/a.txt"]);
        assert_eq!(world.shell.revealed(), [["C:/w/a.txt"]]);
        assert_eq!(world.island.asked().len(), if collapse { 2 } else { 0 });
    }
}

#[test]
fn recent_files_are_the_newest_of_desktop_downloads_and_documents() {
    let world = World::windows();
    let entry = |path: &str, modified_ms: u64, dir: bool| Branch { path: path.into(), dir, modified_ms, ..Branch::default() };
    let desktop: Vec<Branch> = (0..10).map(|at| entry(&format!("d{at}.txt"), 100 + at, false)).collect();
    for at in 0..10 {
        world.file(&format!("{HOME}/Desktop/d{at}.txt"));
    }
    world.file(&format!("{DOWNLOADS}/folder/x"));
    world.scan.answer_tree(TreePage { entries: desktop, ..TreePage::default() });
    let downloads = vec![entry("folder", 900, true), entry("desktop.ini", 999, false), entry("~$a.docx", 998, false), entry("gone.txt", 997, false)];
    world.scan.answer_tree(TreePage { entries: downloads, ..TreePage::default() });
    let mut fake = world.open();
    let shown = rows(&mut fake);
    assert_eq!(shown.len(), 8);
    assert_eq!(shown[0], format!("{DOWNLOADS}/folder"));
    assert_eq!(shown[1], format!("{HOME}/Desktop/d9.txt"));
    let asked = world.scan.asked_trees();
    assert_eq!(asked.len(), 3);
    assert!(asked.iter().all(|tree| tree.max_depth == 1 && tree.folders));
    assert_eq!(asked[1].path, DOWNLOADS);
    let texts = fake.texts(&page());
    assert!(texts.contains(&"最近修改".to_owned()) && texts.contains(&"8".to_owned()), "{texts:?}");
}

#[test]
fn no_recent_files_are_read_when_the_setting_is_off() {
    let world = World::windows();
    let mut fake = world.fake().setting("showRecent", false).start();
    fake.show(&page());
    assert!(world.scan.asked_trees().is_empty());
    assert!(rows(&mut fake).is_empty());
}

#[test]
fn an_opened_file_leads_the_recent_list_and_outlives_the_plugin() {
    let world = World::windows();
    world.file("C:/w/a.txt");
    world.es(&["C:\\w\\a.txt"]);
    let mut fake = world.open();
    fake.type_into(&page(), "q", "a");
    fake.tap(&page(), "C:/w/a.txt");
    let state = fake.stop();
    let mut fake: Fake<FileSearch> = world.fake().setting("rememberQuery", false).state(state).start();
    fake.show(&page());
    assert_eq!(rows(&mut fake), ["C:/w/a.txt"]);
}

#[test]
fn the_last_search_comes_back_only_when_remembered() {
    for (remember, value) in [(true, "report"), (false, "")] {
        let world = World::windows();
        world.es(&[]);
        let mut fake = world.fake().setting("rememberQuery", remember).start();
        fake.show(&page());
        fake.type_into(&page(), "q", "report");
        fake.hide(&page());
        fake.show(&page());
        assert_eq!(common::typed(&mut fake), value);
        let state = fake.stop();
        assert_eq!(state["remembered"], value);
    }
}

#[test]
fn clearing_the_box_forgets_the_remembered_search() {
    let world = World::windows();
    world.es(&[]);
    let mut fake = world.open();
    fake.type_into(&page(), "q", "report");
    fake.click(&page(), "清空搜索");
    assert_eq!(common::typed(&mut fake), "");
    assert_eq!(fake.stop()["remembered"], "");
}

#[test]
fn a_quick_filter_replaces_the_words_and_a_second_press_clears_them() {
    let world = World::windows();
    world.es(&[]);
    let mut fake = world.open();
    fake.type_into(&page(), "q", "report");
    fake.click(&page(), "PDF");
    assert_eq!(common::typed(&mut fake), ".pdf");
    assert_eq!(world.process.runs().pop().map(|run| run.args[4..].to_vec()), Some(vec![".pdf".to_owned()]));
    fake.click(&page(), "PDF");
    assert_eq!(common::typed(&mut fake), "");
}

#[test]
fn the_settings_button_asks_for_this_plugins_settings() {
    let world = World::bare();
    let mut fake = world.open();
    fake.click(&page(), "文件搜索设置");
    assert_eq!(world.island.settings_asked(), [""]);
}

#[test]
fn the_settings_page_says_which_tools_are_used() {
    let world = World::windows();
    let mut fake = world.fake().setting("everythingPath", "D:\\portable").start();
    let settings = common::settings();
    fake.show(&settings);
    let texts = fake.texts(&settings).join("\n");
    assert!(texts.contains("填的 Everything 路径下找不到，先用自动找到的：C:\\Program Files\\Everything\\Everything.exe"), "{texts}");
    assert!(texts.contains("es.exe 正在用：C:\\Program Files\\Everything\\es.exe"), "{texts}");

    let world = World::bare();
    let mut fake = world.fake().start();
    fake.show(&settings);
    let texts = fake.texts(&settings).join("\n");
    assert!(texts.contains("没找到 Everything。") && texts.contains("没找到 es.exe"), "{texts}");
}

#[test]
fn a_path_the_plugin_never_gave_out_is_not_opened() {
    let world = World::windows();
    world.file("C:/w/a.txt");
    world.file("C:/w/secret.txt");
    world.es(&["C:\\w\\a.txt"]);
    let mut fake = world.open();
    fake.type_into(&page(), "q", "a");
    for act in [Act::Open("C:/w/secret.txt".into(), "a".into()), Act::Reveal("C:/w/secret.txt".into(), "a".into())] {
        fake.act(&page(), UserAct { action: Action::of(&act), ..UserAct::default() });
    }
    assert!(world.shell.opened().is_empty() && world.shell.revealed().is_empty());
}
