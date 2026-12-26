mod world;

use fuyu_contracts_search::source::{Run, SearchSourceV1};
use fuyu_plugin::Surface;
use fuyu_plugin::api::Point;
use launcher::{LIST, PLUGIN_ID, QUICK};
use serde_json::json;
use world::{World, app, page, shows};

const SHARE: &str = "/Volumes/Team/Tool.app";
const LINK: &str = "/Applications/Tool.app";
const MAPPED: &str = "//server/share/Tool.exe";
const TEMP: &str = "/private/var/folders/ab/T/Tool.app";
const TEMPORARY: &str = "临时文件夹里的程序不能放进快捷启动。";

fn on_card() -> Surface {
    Surface::new(Point::Widget, "quick")
}

fn holding(path: &str) -> World {
    let mut tool = app("Tool", "");
    tool.path = path.into();
    World::with(vec![tool])
}

fn shared(path: &str) -> World {
    let world = holding(path);
    world.fs.put(&format!("{SHARE}/Contents/Info.plist"), "x");
    world.fs.on_network("/Volumes/Team");
    world.fs.link(LINK, SHARE);
    world
}

fn drawn(world: &World) -> Vec<String> {
    world.painter.asked.lock().expect("asked").clone()
}

#[test]
fn a_program_on_a_mounted_share_or_a_link_to_one_asks_once() {
    for path in [SHARE, LINK] {
        let world = shared(path);
        let mut fake = world.open();
        fake.submit(&page(), "search", "tool");
        assert!(world.desk.launched().is_empty(), "{path}");
        assert!(shows(&mut fake, &page(), "打开网络共享里的程序"), "{path}");
        fake.click(&page(), "打开");
        assert_eq!(world.desk.launched(), [path]);
        fake.submit(&page(), "search", "tool");
        assert_eq!(world.desk.launched(), [path, path]);
    }
}

#[test]
fn no_icon_is_read_from_a_share_before_the_program_is_allowed() {
    for path in [SHARE, LINK, MAPPED] {
        let world = shared(path);
        let mut fake = world.fake().setting("emptyView", "all").setting("autoCollapse", false).start();
        fake.show(&page());
        assert!(drawn(&world).is_empty(), "{path}");
        fake.submit(&page(), "search", "tool");
        assert!(drawn(&world).is_empty(), "{path}");
        fake.click(&page(), "打开");
        assert_eq!(drawn(&world), [path]);
    }
}

#[test]
fn no_icon_is_read_while_nobody_can_tell_where_the_program_is() {
    let world = shared("/Applications/Local.app");
    world.fs.silent("/Applications");
    let mut fake = world.fake().setting("emptyView", "all").start();
    fake.show(&page());
    assert!(drawn(&world).is_empty());
}

#[test]
fn an_icon_is_read_for_a_program_on_this_computer() {
    let world = shared("/Applications/Local.app");
    let mut fake = world.fake().setting("emptyView", "all").start();
    fake.show(&page());
    assert_eq!(drawn(&world), ["/Applications/Local.app"]);
}

#[test]
fn a_share_program_on_the_widget_is_asked_about_on_the_page() {
    let world = shared(LINK);
    let quick = json!([{ "path": LINK, "name": "Tool" }]);
    let mut fake = world.fake().state(json!({ "imported": true, "quick": quick })).start();
    fake.show(&on_card());
    assert!(drawn(&world).is_empty());
    fake.click(&on_card(), "Tool");
    assert!(world.desk.launched().is_empty());
    assert_eq!(world.island.asked(), [Some("main".to_owned())]);
    fake.show(&page());
    fake.click(&page(), "打开");
    assert_eq!(world.desk.launched(), [LINK]);
}

#[test]
fn a_share_program_picked_in_the_search_box_brings_up_the_question() {
    let world = World::with(Vec::new());
    world.fs.put(&format!("{SHARE}/Contents/Info.plist"), "x");
    world.fs.on_network("/Volumes/Team");
    let state = json!({ "folders": ["/Volumes/Team"], "imported": true });
    let mut fake = world.fake().system("macos").state(state).start();
    let run = Run::new().with_run(5).with_plugin(PLUGIN_ID.into()).with_source("folders".into()).with_item(SHARE.into());
    fake.emit(SearchSourceV1::run(), &run);
    assert!(world.desk.launched().is_empty());
    let ran = world.search.ran();
    assert_eq!((ran.len(), ran[0].run, ran[0].page.as_str()), (1, 5, "main"));
    fake.show(&page());
    fake.click(&page(), "打开");
    assert_eq!(world.desk.launched(), [SHARE]);
}

#[test]
fn a_link_into_the_temporary_folder_is_neither_kept_nor_opened_from_a_tile() {
    let world = holding(LINK);
    world.fs.put(&format!("{TEMP}/Contents/Info.plist"), "x");
    world.fs.link(LINK, TEMP);
    let mut fake = world.fake().system("macos").setting("emptyView", "all").start();
    fake.show(&page());
    fake.pick_row(&page(), LIST, &[LINK], "放进快捷启动");
    assert!(shows(&mut fake, &page(), TEMPORARY));
    assert_eq!(fake.rows(&page(), QUICK, 0, 16).len(), 4);

    let quick = json!([{ "path": LINK, "name": "Tool" }]);
    let mut fake = world.fake().system("macos").state(json!({ "imported": true, "quick": quick })).start();
    fake.show(&on_card());
    fake.click(&on_card(), "Tool");
    assert!(world.desk.launched().is_empty());
    assert!(shows(&mut fake, &on_card(), TEMPORARY));
}

#[test]
fn a_link_to_a_program_elsewhere_can_be_kept() {
    let world = holding(LINK);
    world.fs.put("/Users/me/Apps/Tool.app/Contents/Info.plist", "x");
    world.fs.link(LINK, "/Users/me/Apps/Tool.app");
    let mut fake = world.fake().system("macos").setting("emptyView", "all").start();
    fake.show(&page());
    fake.pick_row(&page(), LIST, &[LINK], "放进快捷启动");
    assert_eq!(fake.rows(&page(), QUICK, 0, 16).len(), 5);
}
