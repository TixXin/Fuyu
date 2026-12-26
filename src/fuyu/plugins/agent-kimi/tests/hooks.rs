mod support;

use agent_kimi::HOOKS;
use fuyu_plugin::fake::Fake;
use fuyu_system_relay::{RelayV1, Told};
use support::{BEGIN, COMMAND, CONFIG, END, World, fakes};

const MINE: &str =
    "\u{feff}# my settings\r\ndefault_model = \"k2\"\r\n\r\n[[hooks]]\r\nevent = \"Stop\"\r\ncommand = \"say done\"\r\n";
const OLD: &str = "default_model = \"k2\"\n\n# BEGIN Fuyu Agent Status Hooks (Kimi Code)\n[[hooks]]\nevent = \"Stop\"\ncommand = \"cmd.exe /c fuyu-agent-status.cmd completed\"\ntimeout = 10\n\n[[hooks]]\nevent = \"Interrupt\"\ncommand = \"cmd.exe /c fuyu-agent-status.cmd completed\"\ntimeout = 10\n# END Fuyu Agent Status Hooks (Kimi Code)\n";
const EVENTS: [&str; 8] = [
    "SessionStart",
    "UserPromptSubmit",
    "PermissionRequest",
    "PermissionResult",
    "Stop",
    "StopFailure",
    "Interrupt",
    "SessionEnd",
];

#[test]
fn installing_adds_one_block_and_removing_gives_the_file_back_byte_for_byte() {
    let mut world = World::new(Some(MINE));
    assert!(world.shows("还没接上"));
    assert_eq!(world.file(), MINE);
    world.click("安装钩子");
    assert!(world.shows("已接上") && world.shows("/reload"), "{}", world.file());
    let written = world.file();
    assert!(written.starts_with('\u{feff}') && written.matches('\n').count() == written.matches("\r\n").count());
    assert_eq!(HOOKS, EVENTS.len());
    for event in EVENTS {
        assert_eq!(world.commands(event).last().map(String::as_str), Some(COMMAND), "{event}");
    }
    assert_eq!(world.commands("Stop"), ["say done", COMMAND]);
    world.twice("移除钩子");
    assert_eq!(world.file(), MINE);
}

#[test]
fn switching_the_plugin_off_takes_the_hooks_out() {
    let mut world = World::new(Some(MINE));
    world.click("安装钩子");
    world.fs.turned_off("test-plugin").expect("undone");
    assert_eq!(world.file(), MINE);
}

#[test]
fn a_file_made_for_the_hooks_goes_with_them() {
    let mut world = World::new(None);
    world.click("安装钩子");
    assert_eq!(world.commands("Stop"), [COMMAND]);
    world.twice("移除钩子");
    assert!(world.fs.file(CONFIG).is_none());
}

#[test]
fn a_file_that_cannot_be_added_to_is_left_alone() {
    for (config, words) in [
        ("default_model = [", "读不懂"),
        ("hooks = []\n", "内联"),
        ("hooks = [{ event = \"Stop\", command = \"x\" }]\n", "内联"),
        ("[hooks]\nevent = \"Stop\"\n", "内联"),
    ] {
        let mut world = World::new(Some(config));
        assert!(world.shows(words), "{config}: {:?}", world.texts());
        assert!(!world.shows("安装钩子"));
        assert_eq!(world.file(), config);
    }
}

#[test]
fn a_changed_hook_is_noticed_and_repaired_without_a_second_block() {
    let mut world = World::new(Some(MINE));
    world.click("安装钩子");
    world.fs.put(CONFIG, world.file().replace("timeout = 10", "timeout = 3"));
    world.look_again();
    assert!(world.shows("钩子不全"));
    world.click("修复钩子");
    assert!(world.shows("已接上"), "{}", world.file());
    assert_eq!((world.file().matches(BEGIN).count(), world.file().matches(END).count()), (1, 1));
    world.twice("移除钩子");
    assert_eq!(world.file(), MINE);
}

#[test]
fn hooks_kimi_wrote_back_without_the_marks_still_count_and_can_be_removed() {
    let mut world = World::new(Some("default_model = \"k2\"\n"));
    world.click("安装钩子");
    let bare: String = world.file().lines().filter(|line| !line.starts_with('#')).map(|line| format!("{line}\n")).collect();
    world.fs.put(CONFIG, bare);
    world.look_again();
    assert!(world.shows("已接上"), "{}", world.file());
    world.twice("移除钩子");
    assert!(!world.file().contains("relay") && world.file().contains("default_model"), "{}", world.file());
}

#[test]
fn a_table_written_into_the_block_outlives_the_hooks() {
    let mut world = World::new(Some("default_model = \"k2\"\n"));
    world.click("安装钩子");
    let added = "[providers.mine]\ntype = \"openai\"\n";
    world.fs.put(CONFIG, world.file().replace(END, &format!("{added}{END}")));
    world.twice("移除钩子");
    assert!(world.file().contains("[providers.mine]") && !world.file().contains("relay"), "{}", world.file());
}

#[test]
fn taking_over_the_old_fuyu_keeps_a_copy_and_removing_gives_it_back() {
    let mut world = World::new(Some(OLD));
    assert!(world.shows("旧版"));
    assert_eq!(world.file(), OLD);
    world.twice("接管");
    assert!(world.shows("已接上") && !world.file().contains("fuyu-agent-"), "{}", world.file());
    let aside = format!("{CONFIG}.before-fuyu-next");
    assert_eq!(world.fs.file(&aside).expect("set aside"), OLD.as_bytes());
    world.twice("移除钩子");
    assert_eq!(world.file(), OLD);
}

#[test]
fn old_hooks_come_back_after_the_file_was_changed_or_the_plugin_switched_off() {
    let mut world = World::new(Some(OLD));
    world.twice("接管");
    world.fs.turned_off("test-plugin").expect("undone");
    assert_eq!(world.file(), OLD);

    let mut world = World::new(Some(OLD));
    world.twice("接管");
    world.fs.put(CONFIG, world.file().replace("\"k2\"", "\"k3\""));
    world.twice("移除钩子");
    let file = world.file();
    assert!(file.contains("\"k3\"") && !file.contains("relay"), "{file}");
    assert_eq!(world.commands("Stop"), ["cmd.exe /c fuyu-agent-status.cmd completed"]);
    assert_eq!(world.commands("Interrupt").len(), 1);
}

#[test]
fn the_chosen_folder_is_the_one_written() {
    let (relay, fs) = fakes(None);
    let mut world = World::build(relay, fs, Fake::new().setting("configDir", "D:\\kimi"), None);
    world.click("安装钩子");
    assert!(world.fs.file("D:/kimi/config.toml").is_some() && world.fs.file(CONFIG).is_none());
}

#[test]
fn outside_windows_the_hook_is_the_line_the_relay_gives() {
    let (relay, fs) = fakes(None);
    relay.set_program("/Applications/Fuyu.app/Contents/MacOS/fuyu");
    let mut world = World::on(relay, fs, None);
    world.click("安装钩子");
    assert_eq!(world.commands("Stop"), ["'/Applications/Fuyu.app/Contents/MacOS/fuyu' relay status kimiCode"]);
}

#[test]
fn a_file_that_is_not_utf8_is_left_alone() {
    let (relay, fs) = fakes(None);
    fs.put(CONFIG, b"default_model = \"k\xff\"\n".to_vec());
    let mut world = World::on(relay, fs, None);
    assert!(world.shows("读不懂") && !world.shows("安装钩子"));
    assert_eq!(world.fs.file(CONFIG).expect("config"), b"default_model = \"k\xff\"\n");
}

#[test]
fn the_folder_a_hook_reports_is_the_one_written() {
    let mut world = World::new(None);
    let told = Told {
        channel: "status".to_owned(),
        args: vec!["kimiCode".to_owned()],
        body: r#"{"session_id":"s","hook_event_name":"SessionStart"}"#.to_owned(),
        env: [("KIMI_CODE_HOME".to_owned(), "D:\\moved".to_owned())].into(),
        arrived_ms: 1,
        ..Told::default()
    };
    assert_eq!(world.fake.emit(RelayV1::told(), &told), 1);
    world.click("安装钩子");
    assert!(world.fs.file("D:/moved/config.toml").is_some() && world.fs.file(CONFIG).is_none());
}
