mod support;

use std::{collections::BTreeMap, sync::Arc};

use agent_codex::{Codex, HOOKS};
use fuyu_plugin::Surface;
use fuyu_plugin::fake::Fake;
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_relay::{FakeRelay, RelayV1};
use serde_json::json;
use support::{APPROVAL, BEGIN, CARGO, CONFIG, END, STATUS, World, fakes};

const EVENTS: [&str; 7] =
    ["SessionStart", "UserPromptSubmit", "PermissionRequest", "PostToolUse", "Stop", "Interrupt", "SessionEnd"];

const MINE: &str = "model = \"gpt-5\"\n\n[tui]\nnotifications = true\n\n[[hooks.Stop]]\n\n[[hooks.Stop.hooks]]\ntype = \"command\"\ncommand = \"say done\"\n\n# trusted folders\n[projects.'C:/work']\ntrust_level = \"trusted\"\n";

const OLD: &str = "# BEGIN Fuyu Agent Status Hooks\n\n[[hooks.UserPromptSubmit]]\n[[hooks.UserPromptSubmit.hooks]]\ntype = \"command\"\ncommand = \"powershell.exe -Command \\\"& 'C:/Users/u/.fuyu/fuyu-agent-running.cmd' codex\\\"\"\ntimeout = 5\nstatusMessage = \"Updating Fuyu agent status\"\n\n[[hooks.PermissionRequest]]\n[[hooks.PermissionRequest.hooks]]\ntype = \"command\"\ncommand = \"powershell.exe -Command \\\"& 'C:/Users/u/.fuyu/fuyu-agent-approval.ps1' codex permission\\\"\"\ntimeout = 150\n\n[hooks.state.\"C:/home/.codex/config.toml:user_prompt_submit:0:0\"]\ntrusted_hash = \"sha256:old\"\n\n# END Fuyu Agent Status Hooks";

fn taken_config() -> String {
    format!("model = \"gpt-5\"\n\n[tui]\nnotifications = true\n\n{OLD}")
}

fn trust(world: &World, hash: &str) -> String {
    let table = format!("[hooks.state.\"{CONFIG}:session_start:0:0\"]\ntrusted_hash = \"{hash}\"\n\n");
    world.file().replace(END, &format!("{table}{END}"))
}

#[test]
fn starting_listens_for_approvals_and_status_and_touches_nothing() {
    let mut world = World::new(None);
    let listen = &world.relay.listens()[0];
    assert_eq!((listen.agent.as_str(), listen.channels.clone()), ("codex", vec!["approval".to_owned(), "status".to_owned()]));
    assert!(world.fs.file(CONFIG).is_none());
    assert!(world.shows("还没接上"));
}

#[test]
fn installing_writes_every_hook_and_says_to_trust_them() {
    let mut world = World::new(None);
    world.click("安装钩子");
    for event in EVENTS {
        let wanted = if event == "PermissionRequest" { APPROVAL } else { STATUS };
        assert_eq!(world.commands(event), [wanted], "{event}");
    }
    assert_eq!(EVENTS.len(), HOOKS);
    let config = world.config();
    let hook = |event: &str| config["hooks"][event][0]["hooks"][0].clone();
    assert_eq!(hook("PermissionRequest")["timeout"].as_integer(), Some(150));
    assert_eq!(hook("PermissionRequest").get("async"), None);
    assert_eq!(hook("SessionStart")["async"].as_bool(), Some(true));
    assert_eq!(hook("PostToolUse")["async"].as_bool(), Some(true));
    assert_eq!(hook("Stop")["command_windows"], hook("Stop")["command"]);
    assert!(!world.file().contains("fuyu-agent-") && !world.file().contains("# BEGIN Fuyu "));
    assert!(world.shows("已接上") && world.shows("Trust all and continue"));
    world.says("SessionStart", json!({ "source": "startup" }));
    assert!(world.shows("已接上") && !world.shows("Trust all and continue"));
}

#[test]
fn what_the_user_had_stays_and_turning_off_gives_it_back_byte_for_byte() {
    for mine in [MINE.to_owned(), format!("\u{feff}{}", MINE.replace('\n', "\r\n")), "model = \"a\"".to_owned()] {
        let mut world = World::new(Some(&mine));
        world.click("安装钩子");
        assert_eq!(world.commands("Stop").len(), if mine.contains("say done") { 2 } else { 1 });
        let written = world.file();
        if mine.contains("say done") {
            let at = |part: &str| written.find(part).expect("part");
            assert!(at("say done") < at(BEGIN) && at(END) < at("# trusted folders"), "{written}");
        }
        if mine.contains("\r\n") {
            assert_eq!(written.matches('\n').count(), written.matches("\r\n").count(), "{written:?}");
        }
        assert!(world.shows("已接上"), "{written}");
        world.fs.turned_off("test-plugin").expect("undone");
        assert_eq!(world.file(), mine);
    }
}

#[test]
fn old_hooks_come_back_even_when_the_plugin_forgot_them() {
    let mut world = World::new(Some(&taken_config()));
    world.click("接管");
    world.click("接管");
    assert!(!world.file().contains("fuyu-agent-"));
    let mut world = World::on(world.relay.clone(), world.fs.clone(), None);
    world.twice("移除钩子");
    assert!(world.file().contains("fuyu-agent-running.cmd") && !world.file().contains(BEGIN), "{}", world.file());
}

#[test]
fn removing_takes_only_ours_away() {
    let mut world = World::new(Some(MINE));
    world.click("安装钩子");
    world.twice("移除钩子");
    assert_eq!(world.file(), MINE);
    assert!(world.shows("还没接上"));

    let mut world = World::new(None);
    world.click("安装钩子");
    world.twice("移除钩子");
    assert!(world.fs.file(CONFIG).is_none());
}

#[test]
fn trust_codex_wrote_inside_the_block_survives_a_repair_and_goes_with_the_hooks() {
    let mut world = World::new(Some(MINE));
    world.click("安装钩子");
    world.fs.put(CONFIG, trust(&world, "sha256:kept"));
    world.look_again();
    assert!(world.shows("已接上") && !world.shows("钩子不全"));
    let stale = world.file().replace("timeout = 150", "timeout = 9");
    world.fs.put(CONFIG, stale);
    world.look_again();
    assert!(world.shows("钩子不全"));
    world.click("修复钩子");
    assert!(world.shows("已接上"));
    assert!(world.file().contains("sha256:kept") && world.file().contains("timeout = 150"));
    let written = world.file();
    world.click("移除钩子");
    world.click("移除钩子");
    assert!(written.contains("sha256:kept") && !world.file().contains("sha256:kept"), "{}", world.file());
}

#[test]
fn a_note_after_the_trust_table_stays_once_through_repairs() {
    let mut world = World::new(None);
    world.click("安装钩子");
    let noted = trust(&world, "sha256:kept").replace(END, &format!("# my note\n{END}"));
    world.fs.put(CONFIG, noted);
    for timeout in ["timeout = 9", "timeout = 8"] {
        world.fs.put(CONFIG, world.file().replace("timeout = 150", timeout));
        world.look_again();
        world.click("修复钩子");
        assert_eq!(world.file().matches("# my note").count(), 1, "{}", world.file());
        assert_eq!(world.file().matches("sha256:kept").count(), 1, "{}", world.file());
    }
}

#[test]
fn a_block_that_lost_its_end_line_can_be_repaired_or_removed() {
    for label in ["修复钩子", "移除钩子"] {
        let mut world = World::new(Some(MINE));
        world.click("安装钩子");
        world.fs.put(CONFIG, world.file().replace(&format!("{END}\n"), ""));
        world.look_again();
        assert!(world.shows("钩子不全"), "{}", world.file());
        world.click(label);
        if label == "移除钩子" {
            world.click(label);
            assert!(!world.file().contains("relay") && !world.file().contains(BEGIN), "{}", world.file());
        } else {
            assert!(world.shows("已接上"), "{}", world.file());
            assert_eq!(world.file().matches(BEGIN).count(), 1, "{}", world.file());
        }
        assert_eq!(world.commands("Stop").first().map(String::as_str), Some("say done"));
        assert!(world.file().contains("# trusted folders") && world.file().contains("trust_level"));
    }
}

#[test]
fn tables_codex_adds_inside_the_block_are_moved_out_and_outlive_the_hooks() {
    let added = "[projects.'C:/new']\ntrust_level = \"trusted\"\n\n";
    let mut world = World::new(Some("model = \"a\"\n"));
    world.click("安装钩子");
    world.fs.put(CONFIG, world.file().replace(END, &format!("{added}{END}")));
    world.says("SessionStart", json!({ "source": "startup" }));
    let written = world.file();
    assert!(written.find(END).expect("end") < written.find("[projects").expect("table"), "{written}");
    assert!(world.shows("已接上"));
    world.fs.turned_off("test-plugin").expect("undone");
    assert!(world.file().contains("[projects.'C:/new']") && !world.file().contains("relay"), "{}", world.file());
}

#[test]
fn a_hook_of_the_user_added_inside_the_block_is_kept() {
    let added = "[[hooks.Stop]]\n\n[[hooks.Stop.hooks]]\ntype = \"command\"\ncommand = \"say mine\"\n\n";
    let mut world = World::new(None);
    world.click("安装钩子");
    world.fs.put(CONFIG, world.file().replace(END, &format!("{added}{END}")));
    world.twice("移除钩子");
    assert_eq!(world.commands("Stop"), ["say mine"]);
}

#[test]
fn taking_over_the_old_fuyu_replaces_its_block_and_removing_gives_it_back() {
    let old = taken_config();
    let mut world = World::new(Some(&old));
    assert!(world.shows("旧版"));
    world.twice("接管");
    assert!(!world.file().contains("fuyu-agent-") && !world.file().contains("sha256:old"), "{}", world.file());
    assert!(world.file().contains("notifications = true") && world.shows("已接上"));
    let aside = format!("{CONFIG}.before-fuyu-next");
    assert_eq!(world.fs.file(&aside).expect("set aside"), old.as_bytes());
    world.twice("移除钩子");
    assert_eq!(world.file(), old);
}

#[test]
fn old_hooks_without_markers_are_taken_over_too() {
    let old = "[[hooks.Stop]]\n[[hooks.Stop.hooks]]\ntype = \"command\"\ncommand = \"sh /x/focusd-agent-status.sh codex\"\n\n[[hooks.Stop.hooks]]\ntype = \"command\"\ncommand = \"say done\"\n";
    let mut world = World::new(Some(old));
    world.twice("接管");
    assert_eq!(world.commands("Stop"), ["say done", STATUS]);
    world.twice("移除钩子");
    assert!(world.file().contains("focusd-agent-") && world.file().contains("say done"), "{}", world.file());
    assert_eq!(world.commands("Stop").len(), 2);
}

#[test]
fn switching_the_plugin_off_gives_the_old_hooks_back() {
    let old = taken_config();
    let mut world = World::new(Some(&old));
    world.twice("接管");
    world.fs.turned_off("test-plugin").expect("undone");
    assert_eq!(world.file(), old);
}

#[test]
fn switching_off_gives_old_hooks_without_markers_back_into_their_group() {
    let old = "[[hooks.Stop]]\n[[hooks.Stop.hooks]]\ntype = \"command\"\ncommand = \"sh /x/focusd-agent-status.sh codex\"\n\n[[hooks.Stop.hooks]]\ntype = \"command\"\ncommand = \"say done\"\n";
    let mut world = World::new(Some(old));
    world.twice("接管");
    world.twice("移除钩子");
    let removed = world.file();
    world.twice("接管");
    world.fs.turned_off("test-plugin").expect("undone");
    for file in [removed, world.file()] {
        world.fs.put(CONFIG, file);
        let mut commands = world.commands("Stop");
        commands.sort();
        assert_eq!(commands, ["say done", "sh /x/focusd-agent-status.sh codex"], "{}", world.file());
    }
}

const SHARED: &str = "model = \"gpt-5\"\n\n[[hooks.Stop]]\nmatcher = \"x\"\n\n[[hooks.Stop.hooks]]\ntype = \"command\"\ncommand = \"sh /x/focusd-agent-status.sh codex\"\n\n[[hooks.Stop.hooks]]\ntype = \"command\"\ncommand = \"say done\"\n";

fn old_hook_group(world: &World) -> Option<String> {
    let config = world.config();
    let groups = config["hooks"]["Stop"].as_array().expect("Stop stays a list");
    let holds = |group: &&toml::Value| {
        let hooks = group.get("hooks").and_then(toml::Value::as_array);
        hooks.into_iter().flatten().any(|hook| hook["command"].as_str().is_some_and(|command| command.contains("focusd-")))
    };
    let group = groups.iter().find(holds).expect("the old hook is back");
    group.get("matcher").and_then(toml::Value::as_str).map(str::to_owned)
}

#[test]
fn an_old_hook_sharing_a_group_comes_back_byte_for_byte_when_nobody_touched_the_file() {
    for off in [false, true] {
        let mut world = World::new(Some(SHARED));
        world.twice("接管");
        if off {
            world.fs.turned_off("test-plugin").expect("undone");
        } else {
            world.twice("移除钩子");
        }
        assert_eq!(world.file(), SHARED, "turned off: {off}");
    }
}

#[test]
fn an_old_hook_keeps_its_group_when_the_user_changed_the_rest_of_it() {
    let others = "\n[[hooks.Stop]]\nmatcher = \"y\"\n\n[[hooks.Stop.hooks]]\ntype = \"command\"\ncommand = \"say other\"\n";
    let mine = "[[hooks.Stop]]\nmatcher = \"x\"\n\n[[hooks.Stop.hooks]]\ntype = \"command\"\ncommand = \"say done\"\n";
    for (after, off) in [("", false), ("", true), (others, false), (others, true)] {
        let mut world = World::new(Some(SHARED));
        world.twice("接管");
        let written = world.file();
        assert!(written.contains(mine), "{written}");
        world.fs.put(CONFIG, written.replace(mine, after));
        if off {
            world.fs.turned_off("test-plugin").expect("undone");
        } else {
            world.twice("移除钩子");
        }
        assert_eq!(old_hook_group(&world).as_deref(), Some("x"), "{}", world.file());
    }
}

#[test]
fn removing_keeps_both_the_old_hooks_and_one_added_inside_the_block() {
    let added = "[[hooks.Stop]]\n\n[[hooks.Stop.hooks]]\ntype = \"command\"\ncommand = \"say mine\"\n\n";
    let mut world = World::new(Some(&taken_config()));
    world.twice("接管");
    world.fs.put(CONFIG, world.file().replace(END, &format!("{added}{END}")));
    world.twice("移除钩子");
    let file = world.file();
    assert!(file.contains("say mine") && file.contains("fuyu-agent-") && !file.contains("relay"), "{file}");
    assert_eq!(file.matches("# BEGIN Fuyu Agent Status Hooks").count(), 1, "{file}");
}

#[test]
fn turning_off_takes_the_hooks_out_and_turning_on_puts_them_back() {
    let mut world = World::new(Some(&taken_config()));
    world.twice("接管");
    let state = world.fake.stop();
    world.fs.turned_off("test-plugin").expect("undone");
    assert!(!world.file().contains("relay"));
    let mut again = World::on(world.relay.clone(), world.fs.clone(), Some(state));
    assert_eq!(again.file(), taken_config(), "nobody asked to take over again");
    assert!(again.shows("旧版"));
    again.twice("接管");
    assert_eq!(again.commands("Stop"), [STATUS]);
    assert!(again.shows("已接上") && again.shows("Trust all and continue"));
    again.twice("移除钩子");
    assert_eq!(again.file(), taken_config());
    let state = again.fake.stop();
    let after = World::on(again.relay.clone(), again.fs.clone(), Some(state));
    assert!(!after.file().contains("relay status"));
}

#[test]
fn hooks_written_for_another_place_of_fuyu_are_replaced_not_doubled() {
    let mut world = World::new(None);
    world.click("安装钩子");
    world.fs.put(CONFIG, world.file().replace("C:/fuyu-home", "D:/was"));
    world.look_again();
    assert!(world.shows("钩子不全"));
    world.click("修复钩子");
    assert_eq!(world.commands("Stop"), [STATUS]);
}

#[test]
fn a_config_that_cannot_be_edited_is_left_alone() {
    let inline = "hooks = { Stop = [] }\n";
    for (config, words) in [(inline, "内联表"), ("model = [", "读不懂")] {
        let mut world = World::new(Some(config));
        assert!(world.shows(words), "{config}: {:?}", world.texts());
        assert_eq!(world.file(), config);
    }
    let (relay, fs) = fakes(None);
    let utf16: Vec<u8> = "\u{feff}a = 1".encode_utf16().flat_map(u16::to_le_bytes).collect();
    fs.put(CONFIG, utf16.clone());
    let mut world = World::on(relay, fs, None);
    assert!(world.shows("读不懂"));
    assert_eq!(world.fs.file(CONFIG).expect("config"), utf16);
}

#[test]
fn text_that_only_looks_like_a_table_or_a_marker_is_not_touched() {
    let mine = "notes = \"\"\"\n# BEGIN fuyu next hooks\n[[hooks.Stop]]\n\"\"\"\n\n[tui]\ntheme = \"a\"\n";
    let mut world = World::new(Some(mine));
    world.click("安装钩子");
    assert_eq!(world.config()["notes"].as_str(), Some("# BEGIN fuyu next hooks\n[[hooks.Stop]]\n"));
}

#[test]
fn settings_can_point_at_another_folder() {
    let relay = Arc::new(FakeRelay::default());
    let fs = Arc::new(FakeFs::default());
    fs.set_known(KnownDirs { home: Some("C:/home".to_owned()), ..KnownDirs::default() });
    let mut fake: Fake<Codex> = Fake::new()
        .manifest(CARGO)
        .setting("configDir", "D:\\codex")
        .serve::<RelayV1>(relay)
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .serve::<FsV1>(fs.clone())
        .start();
    fake.change_settings(BTreeMap::new());
    fake.click(&Surface::page("sessions"), "安装钩子");
    assert!(fs.file("D:/codex/config.toml").is_some());
    assert!(fs.file(CONFIG).is_none());
}

#[test]
fn hooks_of_the_old_fuyu_written_back_are_left_alone_until_the_user_takes_over() {
    let mut world = World::new(None);
    world.click("安装钩子");
    let state = world.fake.stop();
    world.fs.put(CONFIG, taken_config());
    let mut again = World::on(world.relay.clone(), world.fs.clone(), Some(state));
    assert_eq!(again.file(), taken_config());
    assert!(again.shows("旧版"));
}
