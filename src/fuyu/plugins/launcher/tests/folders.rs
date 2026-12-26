mod world;

use fuyu_contracts_search::source::{Run, SearchSourceV1};
use fuyu_plugin::Surface;
use fuyu_plugin::api::Point;
use fuyu_plugin::fake::Fake;
use fuyu_system_data::fs::{Change, Changed, ChangeKind, Entry, FsV1, Kind, KnownDirs, Listing};
use launcher::{LIST, Launcher, PLUGIN_ID};
use serde_json::json;
use world::{HOME, World, app, page, shows, titles};

fn settings() -> Surface {
    Surface::new(Point::Settings, "manage")
}

fn put(world: &World, path: &str) {
    world.fs.put(&format!("{HOME}/{path}"), "x");
}

fn with_folder(world: &World, folder: &str) -> Fake<Launcher> {
    let mut fake = world.fake().setting("emptyView", "all").start();
    fake.show(&page());
    fake.show(&settings());
    fake.fill(&settings(), "folders", json!([folder]));
    fake
}

#[test]
fn shortcuts_and_programs_in_an_added_folder_are_listed() {
    let world = World::with(vec![app("Paint", "")]);
    put(&world, "Tools/Ripgrep.exe");
    put(&world, "Tools/Site.url");
    put(&world, "Tools/Editors/Vim.lnk");
    put(&world, "Tools/a/b/Deep.exe");
    put(&world, "Tools/a/b/c/TooDeep.exe");
    put(&world, "Tools/notes.txt");
    put(&world, "Tools/.hidden/Secret.exe");
    put(&world, "Tools/Uninstall Foo.exe");
    put(&world, "Tools/Geek Uninstaller.exe");
    let mut fake = with_folder(&world, "~/Tools");
    assert_eq!(titles(&mut fake, LIST), ["Deep", "Geek Uninstaller", "Paint", "Ripgrep", "Site", "Vim"]);
}

#[test]
fn a_quoted_or_backslashed_folder_path_works_and_a_missing_one_is_refused() {
    let world = World::with(Vec::new());
    put(&world, "Tools/Tool.exe");
    let mut fake = with_folder(&world, r#""C:\Users\me\Tools""#);
    assert_eq!(titles(&mut fake, LIST), ["Tool"]);
    fake.fill(&settings(), "folder", "C:/nowhere");
    assert!(shows(&mut fake, &settings(), "这个文件夹不存在。"));
    let saved = fake.saved().expect("state");
    assert_eq!(saved["folders"], json!([r"C:\Users\me\Tools"]));
    fake.fill(&settings(), "folders", json!([]));
    assert!(titles(&mut fake, LIST).is_empty());
}

#[test]
fn the_same_name_in_two_folders_is_listed_twice() {
    let world = World::with(Vec::new());
    put(&world, "Tools/One/App.exe");
    put(&world, "Tools/Two/App.exe");
    let mut fake = with_folder(&world, "~/Tools");
    assert_eq!(titles(&mut fake, LIST), ["App", "App"]);
    let texts = fake.row_texts(&page(), LIST, 0, 2);
    assert!(texts.contains(&"One".to_owned()) && texts.contains(&"Two".to_owned()));
}

#[test]
fn a_change_in_the_folder_is_picked_up() {
    let world = World::with(Vec::new());
    put(&world, "Tools/One.exe");
    let mut fake = with_folder(&world, "~/Tools");
    put(&world, "Tools/Two.exe");
    let changed = Changed {
        path: format!("{HOME}/Tools"),
        changes: vec![Change { path: format!("{HOME}/Tools/Two.exe"), kind: ChangeKind::Created, dir: false }],
        gone: false,
    };
    assert_eq!(fake.emit(FsV1::changed(), &changed), 1);
    assert_eq!(titles(&mut fake, LIST), ["One", "Two"]);
}

#[test]
fn extra_folders_stop_at_five_hundred_and_keep_the_installed_apps() {
    let world = World::with(vec![app("Zzz", "")]);
    for at in 0..510 {
        put(&world, &format!("Tools/T{at:03}.exe"));
    }
    let mut fake = with_folder(&world, "~/Tools");
    fake.type_into(&page(), "search", "zzz");
    assert_eq!(titles(&mut fake, LIST), ["Zzz"]);
    assert!(shows(&mut fake, &settings(), "找到 501 个应用"));
}

#[test]
fn folder_apps_are_offered_to_search_and_run_from_there() {
    let world = World::with(vec![app("Paint", "")]);
    put(&world, "Tools/Ripgrep.exe");
    let mut fake = with_folder(&world, "~/Tools");
    let items = world.search.items("folders");
    assert_eq!(items.iter().map(|item| item.title.as_str()).collect::<Vec<_>>(), ["Ripgrep"]);
    let run = Run {
        run: 7,
        plugin: PLUGIN_ID.into(),
        source: "folders".into(),
        item: items[0].id.clone(),
        title: "Ripgrep".into(),
        ..Run::default()
    };
    fake.emit(SearchSourceV1::run(), &run);
    assert_eq!(world.desk.launched(), [format!("{HOME}/Tools/Ripgrep.exe")]);
    let ran = world.search.ran();
    assert_eq!((ran.len(), ran[0].run, ran[0].problem.clone()), (1, 7, None));
    assert!(world.island.asked().is_empty());
    fake.pick_row(&page(), LIST, &[&items[0].id], "在启动台里隐藏");
    assert!(world.search.items("folders").is_empty());
    fake.emit(SearchSourceV1::run(), &run);
    assert_eq!(world.desk.launched().len(), 1);
    assert_eq!(world.search.ran()[1].problem.as_deref(), Some("这个应用已经不在了。"));
}

#[test]
fn a_run_that_wakes_the_plugin_still_opens_the_program() {
    let world = World::with(Vec::new());
    put(&world, "Tools/Ripgrep.exe");
    let path = format!("{HOME}/Tools/Ripgrep.exe");
    let mut fake = world.fake().state(json!({ "folders": ["~/Tools"], "imported": true })).start();
    let run = Run { run: 1, plugin: PLUGIN_ID.into(), source: "folders".into(), item: path.clone(), ..Run::default() };
    fake.emit(SearchSourceV1::run(), &run);
    assert_eq!(world.desk.launched(), [path]);
}

#[test]
fn with_no_added_folder_nothing_is_offered_to_search() {
    let world = World::with(vec![app("Paint", "")]);
    let _fake = world.open();
    assert!(world.search.sources().is_empty());
}

#[test]
fn a_folder_that_is_taken_away_is_not_watched_any_more_and_twenty_are_the_most() {
    let world = World::with(Vec::new());
    put(&world, "Tools/One.exe");
    let mut fake = with_folder(&world, "~/Tools");
    fake.fill(&settings(), "folders", json!([]));
    let changed = Changed { path: format!("{HOME}/Tools"), changes: Vec::new(), gone: false };
    assert_eq!(fake.emit(FsV1::changed(), &changed), 0);
    let many: Vec<String> = (0..25).map(|at| format!("~/F{at:02}")).collect();
    for at in 0..25 {
        put(&world, &format!("F{at:02}/Tool {at:02}.exe"));
    }
    fake.fill(&settings(), "folders", json!(many));
    assert_eq!(titles(&mut fake, LIST).len(), 20);
}

#[test]
fn search_gets_the_other_apps_as_soon_as_one_is_left_out_and_none_when_it_is_back() {
    let world = World::with(vec![app("Paint", ""), app("Notes", ""), app("Mail", "")]);
    put(&world, "Tools/Ripgrep.exe");
    let mut fake = with_folder(&world, "~/Tools");
    let names = |id: &str| world.search.items(id).into_iter().map(|item| item.title).collect::<Vec<_>>();
    assert!(names("apps").is_empty());
    fake.pick_row(&page(), LIST, &[&world::path("Paint")], "在启动台里隐藏");
    assert_eq!((names("apps"), names("folders")), (vec!["Mail".to_owned(), "Notes".to_owned()], vec!["Ripgrep".to_owned()]));

    world.search.forget();
    assert_eq!(fake.emit(SearchSourceV1::wanted(), &()), 1);
    assert_eq!(names("apps"), ["Mail", "Notes"]);

    let run = Run { run: 3, plugin: PLUGIN_ID.into(), source: "apps".into(), item: world::path("Notes"), ..Run::default() };
    fake.emit(SearchSourceV1::run(), &run);
    assert_eq!(world.desk.launched(), [world::path("Notes")]);

    fake.fill(&settings(), &format!("include:{}", world::path("Paint")), serde_json::Value::Null);
    assert_eq!(world.search.sources().into_iter().map(|source| source.id).collect::<Vec<_>>(), ["folders"]);
}

#[test]
fn a_launcher_that_starts_with_apps_left_out_tells_search() {
    let world = World::with(vec![app("Paint", ""), app("Notes", "")]);
    let state = json!({ "imported": true, "excluded": [world::path("Paint")] });
    let _fake = world.fake().state(state).start();
    assert_eq!(world.search.items("apps").iter().map(|item| item.title.as_str()).collect::<Vec<_>>(), ["Notes"]);
}

fn waiting(fake: &Fake<Launcher>, method: &str) -> Vec<u64> {
    fake.calls().iter().filter(|call| call.method == method).map(|call| call.id).collect()
}

#[test]
fn a_scan_that_was_overtaken_changes_nothing() {
    let world = World::with(Vec::new());
    let state = json!({ "imported": true, "folders": ["C:/Tools"] });
    let mut fake = world.without(fuyu_system_data::fs::SERVICE).setting("emptyView", "all").state(state).start();
    fake.show(&page());
    let scans = waiting(&fake, "known_dirs");
    assert_eq!(scans.len(), 2);
    for (scan, name) in scans.into_iter().rev().zip(["New.exe", "Old.exe"]) {
        fake.reply(scan, &KnownDirs::default());
        let list = waiting(&fake, "list")[0];
        let entries = vec![Entry { name: name.into(), kind: Kind::File, size: 1, modified_ms: None }];
        fake.reply(list, &Listing { entries, truncated: false });
        assert_eq!(titles(&mut fake, LIST), ["New"]);
    }
}

#[test]
fn apps_that_search_did_not_take_are_offered_again() {
    let world = World::with(Vec::new());
    put(&world, "Tools/One.exe");
    let state = json!({ "imported": true, "folders": ["~/Tools"] });
    let mut fake = world.without(fuyu_contracts_search::source::SERVICE).state(state).start();
    fake.show(&settings());
    let first = waiting(&fake, "register");
    assert_eq!(first.len(), 1);
    fake.fail(first[0], "not-ready", "search is off");
    fake.fill(&settings(), "rescan", serde_json::Value::Null);
    assert_eq!(waiting(&fake, "register").len(), 1);
}
