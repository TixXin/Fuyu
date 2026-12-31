mod support;

use fuyu_contracts_agents::harness::Hooks;
use agent_opencode::script_text;
use fuyu_plugin::fake::Fake;
use fuyu_system_relay::{RelayV1, Told};
use support::{MIMO, MIMO_PLUGIN, OLD_PLUGIN, PLUGIN, PROGRAM, World, fakes};
use fuyu_plugin::Texts;
use fuyu_plugin::fake::assert_texts;

const OLD: &str = "const FUYU_DIR = \"C:/x\";\r\nexport default { id: \"fuyu-island\", server, setup: async () => {} };\r\n";

#[test]
fn texts_match() {
    assert_texts(Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") });
}

#[test]
fn installing_writes_a_plugin_only_for_the_agents_that_are_here_and_removing_deletes_it() {
    let mut world = World::new();
    assert!(world.hooks() == Hooks::Missing, "{:?}", world.about());
    world.install();
    assert!(world.hooks() == Hooks::Ours, "{:?}", world.about());
    assert_eq!(world.text(PLUGIN), Some(script_text(PROGRAM, "opencode")));
    assert!(world.text(MIMO_PLUGIN).is_none());
    world.uninstall();
    assert!(world.text(PLUGIN).is_none() && world.hooks() == Hooks::Missing);
}

#[test]
fn both_agents_get_their_own_plugin_with_their_name_in_it() {
    let (relay, fs) = fakes();
    fs.put(MIMO, "");
    let mut world = World::on(relay, fs, Fake::new());
    world.install();
    let mimo = world.text(MIMO_PLUGIN).expect("mimo");
    assert!(mimo.contains("const AGENT = \"mimo\";") && mimo.contains(PROGRAM), "{mimo}");
    assert!(world.text(PLUGIN).expect("opencode").contains("const AGENT = \"opencode\";"));
}

#[test]
fn taking_over_the_old_plugin_empties_it_and_removing_gives_it_back_byte_for_byte() {
    let (relay, fs) = fakes();
    fs.put(OLD_PLUGIN, OLD);
    let mut world = World::on(relay, fs, Fake::new());
    assert!(world.hooks() == Hooks::Old, "{:?}", world.about());
    world.install();
    assert!(world.hooks() == Hooks::Ours, "{:?}", world.about());
    let stub = world.text(OLD_PLUGIN).expect("stub");
    assert!(stub.contains("fuyu-island-off") && !stub.contains("FUYU_DIR"), "{stub}");
    let aside = format!("{OLD_PLUGIN}.before-fuyu-next");
    assert_eq!(world.text(&aside).expect("set aside"), OLD);
    world.uninstall();
    assert_eq!(world.text(OLD_PLUGIN).expect("old"), OLD);
    assert!(world.text(PLUGIN).is_none());
}

#[test]
fn a_file_of_the_same_name_that_someone_else_wrote_is_left_alone() {
    let (relay, fs) = fakes();
    fs.put(PLUGIN, "export default {};\n");
    let world = World::on(relay, fs, Fake::new());
    assert!(world.note().contains("不是本程序写的"), "{:?}", world.about());
    assert_eq!(world.text(PLUGIN).as_deref(), Some("export default {};\n"));
}

#[test]
fn lines_the_user_added_stay_when_the_plugin_is_removed() {
    let mut world = World::new();
    world.install();
    let ours = world.text(PLUGIN).expect("ours");
    world.fs.put(PLUGIN, format!("const mine = 1;\n{ours}"));
    world.uninstall();
    let left = world.text(PLUGIN).expect("kept");
    assert!(left.contains("const mine = 1;") && !left.contains("fuyu-relay"), "{left}");
}

#[test]
fn the_folders_come_from_the_settings_and_from_what_a_hook_reports() {
    let (relay, fs) = fakes();
    fs.put("D:/mimo/x", "");
    fs.put("D:/xdg/opencode/x", "");
    let mut world = World::on(relay, fs, Fake::new().setting("mimoDir", "D:\\mimo"));
    let told = Told::new()
        .with_channel("status".to_owned())
        .with_args(vec!["opencode".to_owned()])
        .with_body(r#"{"session_id":"s","hook_event_name":"SessionStart"}"#.to_owned())
        .with_env([("XDG_CONFIG_HOME".to_owned(), "D:\\xdg".to_owned())].into())
        .with_arrived_ms(1);
    assert_eq!(world.fake.emit(RelayV1::told(), &told), 1);
    world.install();
    assert!(world.text("D:/xdg/opencode/plugin/fuyu-relay.js").is_some(), "{:?}", world.about());
    assert!(world.text("D:/mimo/plugin/fuyu-relay.js").is_some() && world.text(PLUGIN).is_none());
}

#[test]
fn a_file_that_appeared_after_the_page_was_shown_is_not_overwritten() {
    let mut world = World::new();
    assert!(world.hooks() == Hooks::Missing, "{:?}", world.about());
    world.fs.put(PLUGIN, "export default {};\n");
    world.install();
    assert_eq!(world.text(PLUGIN).as_deref(), Some("export default {};\n"));
}
