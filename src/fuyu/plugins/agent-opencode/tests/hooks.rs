mod support;

use agent_opencode::script_text;
use fuyu_plugin::fake::Fake;
use fuyu_system_relay::{RelayV1, Told};
use support::{MIMO, MIMO_PLUGIN, OLD_PLUGIN, PLUGIN, PROGRAM, World, fakes};

const OLD: &str = "const FUYU_DIR = \"C:/x\";\r\nexport default { id: \"fuyu-island\", server, setup: async () => {} };\r\n";

#[test]
fn installing_writes_a_plugin_only_for_the_agents_that_are_here_and_removing_deletes_it() {
    let mut world = World::new();
    assert!(world.shows("还没接上"), "{:?}", world.texts());
    world.click("安装插件");
    assert!(world.shows("已接上"), "{:?}", world.texts());
    assert_eq!(world.text(PLUGIN), Some(script_text(PROGRAM, "opencode")));
    assert!(world.text(MIMO_PLUGIN).is_none());
    world.twice("移除插件");
    assert!(world.text(PLUGIN).is_none() && world.shows("还没接上"));
}

#[test]
fn both_agents_get_their_own_plugin_with_their_name_in_it() {
    let (relay, fs) = fakes();
    fs.put(MIMO, "");
    let mut world = World::on(relay, fs, Fake::new());
    world.click("安装插件");
    let mimo = world.text(MIMO_PLUGIN).expect("mimo");
    assert!(mimo.contains("const AGENT = \"mimo\";") && mimo.contains(PROGRAM), "{mimo}");
    assert!(world.text(PLUGIN).expect("opencode").contains("const AGENT = \"opencode\";"));
}

#[test]
fn taking_over_the_old_plugin_empties_it_and_removing_gives_it_back_byte_for_byte() {
    let (relay, fs) = fakes();
    fs.put(OLD_PLUGIN, OLD);
    let mut world = World::on(relay, fs, Fake::new());
    assert!(world.shows("旧版"), "{:?}", world.texts());
    world.twice("接管");
    assert!(world.shows("已接上"), "{:?}", world.texts());
    let stub = world.text(OLD_PLUGIN).expect("stub");
    assert!(stub.contains("fuyu-island-off") && !stub.contains("FUYU_DIR"), "{stub}");
    let aside = format!("{OLD_PLUGIN}.before-fuyu-next");
    assert_eq!(world.text(&aside).expect("set aside"), OLD);
    world.twice("移除插件");
    assert_eq!(world.text(OLD_PLUGIN).expect("old"), OLD);
    assert!(world.text(PLUGIN).is_none());
}

#[test]
fn a_file_of_the_same_name_that_someone_else_wrote_is_left_alone() {
    let (relay, fs) = fakes();
    fs.put(PLUGIN, "export default {};\n");
    let mut world = World::on(relay, fs, Fake::new());
    assert!(world.shows("不是本程序写的"), "{:?}", world.texts());
    assert_eq!(world.text(PLUGIN).as_deref(), Some("export default {};\n"));
}

#[test]
fn lines_the_user_added_stay_when_the_plugin_is_removed() {
    let mut world = World::new();
    world.click("安装插件");
    let ours = world.text(PLUGIN).expect("ours");
    world.fs.put(PLUGIN, format!("const mine = 1;\n{ours}"));
    world.twice("移除插件");
    let left = world.text(PLUGIN).expect("kept");
    assert!(left.contains("const mine = 1;") && !left.contains("fuyu-relay"), "{left}");
}

#[test]
fn the_folders_come_from_the_settings_and_from_what_a_hook_reports() {
    let (relay, fs) = fakes();
    fs.put("D:/mimo/x", "");
    fs.put("D:/xdg/opencode/x", "");
    let mut world = World::on(relay, fs, Fake::new().setting("mimoDir", "D:\\mimo"));
    let told = Told {
        channel: "status".to_owned(),
        args: vec!["opencode".to_owned()],
        body: r#"{"session_id":"s","hook_event_name":"SessionStart"}"#.to_owned(),
        env: [("XDG_CONFIG_HOME".to_owned(), "D:\\xdg".to_owned())].into(),
        arrived_ms: 1,
        ..Told::default()
    };
    assert_eq!(world.fake.emit(RelayV1::told(), &told), 1);
    world.click("安装插件");
    assert!(world.text("D:/xdg/opencode/plugin/fuyu-relay.js").is_some(), "{:?}", world.texts());
    assert!(world.text("D:/mimo/plugin/fuyu-relay.js").is_some() && world.text(PLUGIN).is_none());
}

#[test]
fn a_file_that_appeared_after_the_page_was_shown_is_not_overwritten() {
    let mut world = World::new();
    assert!(world.shows("还没接上"), "{:?}", world.texts());
    world.fs.put(PLUGIN, "export default {};\n");
    world.click("安装插件");
    assert_eq!(world.text(PLUGIN).as_deref(), Some("export default {};\n"));
}
