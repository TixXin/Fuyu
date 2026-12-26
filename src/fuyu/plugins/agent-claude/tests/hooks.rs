mod support;

use std::{collections::BTreeMap, sync::Arc};

use support::{CARGO, SETTINGS, World, commands};
use agent_claude::{Claude, HOOKS};
use fuyu_plugin::Surface;
use fuyu_plugin::fake::Fake;
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_relay::{FakeRelay, RelayV1};
use serde_json::Value;

#[test]
fn starting_listens_and_touches_nothing() {
    let mut world = World::new(None);
    assert_eq!(world.relay.listens()[0].agent, "claudeCode");
    assert!(world.fs.file(SETTINGS).is_none());
    assert!(world.shows("还没接上"));
}

#[test]
fn installing_keeps_what_the_user_had_and_removing_takes_only_ours_away() {
    let mine = r#"{
  "model": "opus",
  "hooks": {
    "Stop": [{ "hooks": [{ "type": "command", "command": "say done" }] }]
  },
  "env": { "A": "1" }
}
"#;
    let mut world = World::new(Some(mine));
    world.click("安装钩子");
    let settings = world.settings();
    assert_eq!(commands(&settings["hooks"]["Stop"]), ["say done", "'C:/fuyu-home/bin/fuyu.exe' relay status claudeCode"]);
    assert_eq!(commands(&settings["hooks"]["PermissionRequest"]), ["'C:/fuyu-home/bin/fuyu.exe' relay approval claudeCode"]);
    let written = String::from_utf8(world.fs.file(SETTINGS).expect("settings")).expect("utf-8");
    let at = |key: &str| written.find(key).expect("key");
    assert!(at("\"model\"") < at("\"hooks\"") && at("\"hooks\"") < at("\"env\""), "{written}");
    let count: usize = settings["hooks"].as_object().expect("hooks").values().map(|entries| commands(entries).len()).sum();
    assert_eq!(count, HOOKS + 1);
    let events = settings["hooks"].as_object().expect("hooks").values();
    let hooks = events.flat_map(|entries| entries.as_array().expect("entries")).flat_map(|entry| entry["hooks"].as_array().expect("hooks"));
    for hook in hooks.filter(|hook| hook["command"] != "say done") {
        assert!(hook.get("args").is_none() && hook["shell"] == "bash", "{hook}");
    }
    assert!(world.shows("已接上"));
    world.click("移除钩子");
    world.click("移除钩子");
    assert_eq!(world.settings(), serde_json::from_str::<Value>(mine).expect("json"));
}

#[test]
fn a_program_path_the_shell_quotes_is_still_recognised_and_removed() {
    let relay = Arc::new(FakeRelay::default());
    relay.set_program("C:/Users/O'Connor/.fuyu/bin/fuyu.exe");
    let mut world = World::on(relay, Arc::new(FakeFs::default()));
    world.click("安装钩子");
    assert!(world.shows("已接上"));
    world.fs.turned_off("test-plugin").expect("undone");
    assert!(world.fs.file(SETTINGS).is_none());
}

#[test]
fn a_write_from_outside_is_read_again_and_kept() {
    let theirs = |model: &str| format!("{{\n  \"model\": \"{model}\"\n}}\n");
    let mut world = World::new(Some(&theirs("opus")));
    world.fs.write_before_edits(SETTINGS, &[&theirs("sonnet"), &theirs("haiku")]);
    world.click("安装钩子");
    assert!(world.shows("已接上"));
    assert_eq!(world.settings()["model"], "haiku");

    let mut world = World::new(Some(&theirs("opus")));
    world.fs.write_before_edits(SETTINGS, &[&theirs("a"), &theirs("b"), &theirs("c")]);
    world.click("安装钩子");
    assert!(world.shows("一直在被别的程序改"));
    assert_eq!(world.fs.file(SETTINGS).expect("settings"), theirs("c").as_bytes());
}

#[test]
fn a_byte_order_mark_outlives_installing_and_removing() {
    let mine = "\u{feff}{\n  \"model\": \"opus\"\n}\n";
    let mut world = World::new(Some(mine));
    world.click("安装钩子");
    let installed = world.fs.file(SETTINGS).expect("settings");
    assert!(installed.starts_with("\u{feff}{".as_bytes()));
    let changed = String::from_utf8(installed).expect("utf-8").replace("opus", "sonnet");
    world.fs.put(SETTINGS, changed);
    world.click("移除钩子");
    world.click("移除钩子");
    assert_eq!(world.fs.file(SETTINGS).expect("settings"), mine.replace("opus", "sonnet").as_bytes());
}

#[test]
fn taking_over_the_old_fuyu_can_be_given_back() {
    let old = r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"sh C:/x/fuyu-agent-status.sh claudeCode completed"}]}]}}"#;
    let mut world = World::new(Some(old));
    assert!(world.shows("旧版") && world.shows("要还回去"));
    world.click("接管");
    world.click("接管");
    assert!(world.shows("旧浮屿的钩子收在这里") && !world.shows("要还回去"));
    let aside = format!("{SETTINGS}.before-fuyu-next");
    assert_eq!(world.fs.file(&aside).expect("set aside"), old.as_bytes());
    assert!(!world.fs.file(SETTINGS).is_some_and(|bytes| String::from_utf8_lossy(&bytes).contains("fuyu-agent-")));
    world.click("移除钩子");
    world.click("移除钩子");
    assert_eq!(world.settings(), serde_json::from_str::<Value>(old).expect("json"));
    assert_eq!(world.fs.file(&aside).expect("kept for good"), old.as_bytes());
}

#[test]
fn an_old_hook_sharing_a_group_comes_back_byte_for_byte() {
    let old = "{\r\n  \"model\": \"opus\",\r\n  \"hooks\": {\"Stop\": [{\"hooks\": [\r\n    {\"type\": \"command\", \"command\": \"sh C:/x/fuyu-agent-status.sh claudeCode completed\"},\r\n    {\"type\": \"command\", \"command\": \"say done\"}\r\n  ]}]}\r\n}";
    for off in [false, true] {
        let mut world = World::new(Some(old));
        world.click("接管");
        world.click("接管");
        assert!(!world.file().contains("fuyu-agent-"), "{}", world.file());
        if off {
            world.fs.turned_off("test-plugin").expect("undone");
        } else {
            world.click("移除钩子");
            world.click("移除钩子");
        }
        assert_eq!(world.file(), old, "turned off: {off}");
    }
}

#[test]
fn taking_over_again_keeps_the_first_copy() {
    let old = |model: &str| format!(r#"{{"model":"{model}","hooks":{{"Stop":[{{"hooks":[{{"type":"command","command":"sh C:/x/fuyu-agent-status.sh claudeCode completed"}}]}}]}}}}"#);
    let (first, second) = (old("opus"), old("sonnet"));
    let mut world = World::new(Some(&first));
    let aside = |world: &World, end: &str| world.fs.file(&format!("{SETTINGS}.before-fuyu-next{end}")).map(|bytes| String::from_utf8(bytes).expect("utf-8"));
    let mut again = |content: &str| {
        world.fs.put(SETTINGS, content);
        world.click("接管");
        world.click("接管");
        let kept = [aside(&world, ""), aside(&world, "-2"), aside(&world, "-3")];
        world.click("移除钩子");
        world.click("移除钩子");
        kept
    };
    assert_eq!(again(&first), [Some(first.clone()), None, None]);
    assert_eq!(again(&second), [Some(first.clone()), Some(second.clone()), None]);
    assert_eq!(again(&first), [Some(first.clone()), Some(second.clone()), None]);
}

#[test]
fn a_broken_settings_file_is_left_alone() {
    let mut world = World::new(Some("{ // mine\n}"));
    assert!(world.shows("读不懂"));
    assert_eq!(world.fs.file(SETTINGS).expect("settings"), b"{ // mine\n}");
}

#[test]
fn settings_can_point_at_another_folder() {
    let relay = Arc::new(FakeRelay::default());
    let fs = Arc::new(FakeFs::default());
    fs.set_known(KnownDirs { home: Some("C:/home".to_owned()), ..KnownDirs::default() });
    let mut fake: Fake<Claude> = Fake::new()
        .manifest(CARGO)
        .setting("configDir", "D:\\claude")
        .serve::<RelayV1>(relay)
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .serve::<FsV1>(fs.clone())
        .start();
    fake.change_settings(BTreeMap::new());
    fake.click(&Surface::page("sessions"), "安装钩子");
    assert!(fs.file("D:/claude/settings.json").is_some());
    assert!(fs.file(SETTINGS).is_none());
}

#[test]
fn hooks_left_at_an_old_place_are_replaced_not_doubled() {
    let old = r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"'D:/was/bin/fuyu.exe' relay status claudeCode"}]}]}}"#;
    let mut world = World::new(Some(old));
    assert!(world.shows("钩子不全"));
    world.click("修复钩子");
    assert!(!world.file().contains("D:/was"));
    assert_eq!(commands(&world.settings()["hooks"]["Stop"]).len(), 1);
    assert!(world.shows("已接上"));
}

#[test]
fn removing_gives_the_file_back_byte_for_byte() {
    let mine = "\u{feff}{\r\n    \"model\": \"opus\"\r\n}\r\n";
    let mut world = World::new(Some(mine));
    world.click("安装钩子");
    let installed = world.file();
    assert_eq!(installed.matches('\n').count(), installed.matches("\r\n").count(), "{installed:?}");
    world.remove_hooks();
    assert_eq!(world.file(), mine);
}

#[test]
fn a_change_made_after_installing_stays() {
    let mut world = World::new(Some("{\r\n  \"model\": \"opus\"\r\n}\r\n"));
    world.click("安装钩子");
    world.fs.put(SETTINGS, world.file().replace("opus", "sonnet"));
    world.remove_hooks();
    assert_eq!(world.file(), "{\r\n  \"model\": \"sonnet\"\r\n}\r\n");
}

#[test]
fn a_file_the_install_made_is_gone_after_removing() {
    let mut world = World::new(None);
    world.click("安装钩子");
    world.remove_hooks();
    assert!(world.fs.file(SETTINGS).is_none());
}

#[test]
fn removing_leaves_a_file_without_our_hooks_as_it_is() {
    let mut world = World::new(None);
    world.click("安装钩子");
    world.fs.put(SETTINGS, "{\"model\":\"opus\"}");
    world.remove_hooks();
    assert_eq!(world.file(), "{\"model\":\"opus\"}");
}

fn restart(relay: &Arc<FakeRelay>, fs: &Arc<FakeFs>, state: Value) -> World {
    let fake = Fake::new()
        .manifest(CARGO)
        .state(state)
        .serve::<RelayV1>(relay.clone())
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .serve::<FsV1>(fs.clone())
        .start();
    World { fake, relay: relay.clone(), fs: fs.clone(), terminals: Default::default(), others: Default::default() }
}

#[test]
fn turning_off_takes_the_hooks_out_and_turning_on_puts_them_back() {
    let old = r#"{"model":"opus","hooks":{"Stop":[{"hooks":[{"type":"command","command":"sh C:/x/fuyu-agent-status.sh claudeCode completed"}]}]}}"#;
    let mut world = World::new(Some(old));
    world.click("接管");
    world.click("接管");
    let state = world.fake.stop();
    world.fs.turned_off("test-plugin").expect("undone");
    assert_eq!(world.file(), old);
    let mut again = restart(&world.relay, &world.fs, state);
    assert_eq!(again.file(), old, "nobody asked to take over again");
    assert!(again.shows("旧版"));
    again.click("接管");
    again.click("接管");
    assert!(again.file().contains("relay status claudeCode") && !again.file().contains("fuyu-agent-"));
    assert!(again.shows("已接上"));
    again.remove_hooks();
    assert_eq!(again.settings(), serde_json::from_str::<Value>(old).expect("json"));
    let state = again.fake.stop();
    let after = restart(&again.relay, &again.fs, state);
    assert!(!after.file().contains("relay status"));
}

#[test]
fn hooks_nobody_remembers_writing_can_still_be_removed() {
    let ours = r#"{
  "hooks": {
    "Stop": [{ "hooks": [{ "type": "command", "command": "'D:/was/bin/fuyu.exe' relay status claudeCode" }, { "type": "command", "command": "say done" }] }]
  }
}"#;
    let mut world = World::new(Some(ours));
    world.remove_hooks();
    assert_eq!(commands(&world.settings()["hooks"]["Stop"]), ["say done"]);
    let state = world.fake.stop();
    world.fs.turned_off("test-plugin").expect("nothing left to undo");
    assert_eq!(commands(&world.settings()["hooks"]["Stop"]), ["say done"]);
    let after = restart(&world.relay, &world.fs, state);
    assert!(!after.file().contains("relay status"));
}

#[test]
fn a_settings_file_in_another_encoding_is_left_alone() {
    let relay = Arc::new(FakeRelay::default());
    let fs = Arc::new(FakeFs::default());
    fs.set_known(KnownDirs { home: Some("C:/home".to_owned()), ..KnownDirs::default() });
    let utf16: Vec<u8> = "\u{feff}{}".encode_utf16().flat_map(u16::to_le_bytes).collect();
    fs.put(SETTINGS, utf16.clone());
    let mut fake: Fake<Claude> = Fake::new().manifest(CARGO).serve::<RelayV1>(relay).serve::<LegacyV1>(Arc::new(FakeLegacy::default())).serve::<FsV1>(fs.clone()).start();
    let texts = fake.texts(&Surface::page("sessions"));
    assert!(texts.iter().any(|words| words.contains("读不懂")), "{texts:?}");
    assert_eq!(fs.file(SETTINGS).expect("settings"), utf16);
}

#[test]
fn hooks_of_the_old_fuyu_written_back_are_left_alone_until_the_user_takes_over() {
    let old = r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"sh C:/x/fuyu-agent-status.sh claudeCode completed"}]}]}}"#;
    let mut world = World::new(None);
    world.click("安装钩子");
    let state = world.fake.stop();
    world.fs.put(SETTINGS, old);
    let mut again = restart(&world.relay, &world.fs, state);
    assert_eq!(again.file(), old);
    assert!(again.shows("旧版"));
}

#[test]
fn hooks_that_went_missing_are_put_back_at_the_next_start() {
    let mut world = World::new(None);
    world.click("安装钩子");
    let state = world.fake.stop();
    world.fs.put(SETTINGS, "{\"model\":\"opus\"}");
    let again = restart(&world.relay, &world.fs, state);
    assert!(again.file().contains("relay status claudeCode") && again.file().contains("opus"));
}

#[test]
fn hooks_follow_the_relay_program_when_the_data_folder_has_moved() {
    let mut world = World::new(None);
    world.click("安装钩子");
    let state = world.fake.stop();
    world.relay.set_program("D:/moved data/bin/fuyu.exe");
    let mut again = restart(&world.relay, &world.fs, state);
    assert!(again.file().contains("D:/moved data/bin/fuyu.exe") && !again.file().contains("C:/fuyu-home"));
    assert!(again.shows("已接上"));
}

#[test]
fn hooks_another_copy_wrote_are_not_taken_back_by_themselves() {
    let mut world = World::new(None);
    world.click("安装钩子");
    let state = world.fake.stop();
    let theirs = world.file().replace("C:/fuyu-home", "E:/another-copy");
    world.fs.put(SETTINGS, theirs.as_str());
    world.relay.set_program("D:/moved/bin/fuyu.exe");
    let again = restart(&world.relay, &world.fs, state);
    assert_eq!(again.file(), theirs);
}

#[test]
fn hooks_written_where_nothing_was_taken_promise_nothing_to_give_back() {
    let mut world = World::new(None);
    world.click("安装钩子");
    assert!(world.shows("已接上") && !world.shows("旧浮屿"));
    assert!(world.fs.file(&format!("{SETTINGS}.before-fuyu-next")).is_none());
}

#[test]
fn the_folder_chosen_in_the_old_fuyu_is_taken_over() {
    let relay = Arc::new(FakeRelay::default());
    let fs = Arc::new(FakeFs::default());
    fs.set_known(KnownDirs { home: Some("C:/home".to_owned()), ..KnownDirs::default() });
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home("C:/old");
    fs.put("C:/old/agent-config-dirs.json", r#"{"version":1,"overrides":{"claudeCode":"~/elsewhere","codex":"x"}}"#);
    let _fake: Fake<Claude> =
        Fake::new().manifest(CARGO).serve::<RelayV1>(relay).serve::<FsV1>(fs).serve::<LegacyV1>(legacy.clone()).start();
    assert_eq!(legacy.carried()["configDir"], "C:/home/elsewhere");
}

#[test]
fn only_the_first_whole_folder_of_a_listed_claude_config_dir_is_used() {
    use agent_claude::ClaudeCode;
    use fuyu_libs_agents::Harness;
    assert_eq!(ClaudeCode::path("", "/a,/b", "/h"), "/a/settings.json");
    assert_eq!(ClaudeCode::path("", " ,/b", "/h"), "/b/settings.json");
    assert_eq!(ClaudeCode::path("", "a/b", "/h"), "/h/.claude/settings.json");
    assert_eq!(ClaudeCode::path("/chosen,x", "/a", "/h"), "/chosen,x/settings.json");
}

#[test]
fn a_file_that_held_only_leftover_hooks_goes_with_them() {
    let old = r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"D:/was/bin/fuyu.exe relay status claudeCode"}]}]}}"#;
    let mut world = World::new(Some(old));
    world.click("移除钩子");
    world.click("移除钩子");
    assert!(world.fs.file(SETTINGS).is_none(), "{:?}", world.fs.file(SETTINGS));
}
