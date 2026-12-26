mod support;

use agent_antigravity::hooks::{MARKER_BEGIN, MARKER_END, PLUGIN_DIR_NAME, STATUSLINE_NEXT_FILE};
use serde_json::{Value, json};
use support::{Builder, GEMINI, World};

const MANIFEST_PATH: &str = "C:/home/.gemini/config/plugins/fuyu-next/plugin.json";
const HOOKS_PATH: &str = "C:/home/.gemini/config/plugins/fuyu-next/hooks.json";
const RULES_PATH: &str = "C:/home/.gemini/config/plugins/fuyu-next/rules/AGENTS.md";
const AGY_CONFIG_PATH: &str = "C:/home/.gemini/config/config.json";
const OLD_STATUS_PATH: &str = "C:/home/.gemini/config/plugins/fuyu/hooks.json";
const OLD_TOP_PATH: &str = "C:/home/.gemini/config/hooks.json";
const OLD_APPROVAL_PATH: &str = "C:/home/.gemini/config/plugins/fuyu-antigravity-approval/hooks.json";
const CLI_SETTINGS_PATH: &str = "C:/home/.gemini/antigravity-cli/settings.json";

#[test]
fn fresh_start_touches_no_files_and_absent_gemini_will_not_create_dirs() {
    let _ = PLUGIN_DIR_NAME;
    let mut absent = Builder::new().start();
    assert!(absent.shows("没找到 Antigravity"));
    assert!(absent.fs.file(HOOKS_PATH).is_none());

    let mut world = World::new();
    assert_eq!(world.relay.listens()[0].agent, "antigravity");
    assert!(world.shows("还没接上 Antigravity"));
    assert!(world.fs.file(HOOKS_PATH).is_none());
    assert!(world.fs.file(MANIFEST_PATH).is_none());
}

#[test]
fn install_in_turbo_omits_command_hook_and_mode_switch_adds_and_removes_it() {
    let mut world = World::new();
    world.click("安装钩子");
    assert!(world.shows("已接上 Antigravity"));

    let manifest: Value = serde_json::from_str(&world.read_file(MANIFEST_PATH).expect("manifest")).expect("json");
    assert_eq!(manifest["name"], "fuyu-next");

    let hooks_turbo: Value = serde_json::from_str(&world.read_file(HOOKS_PATH).expect("hooks")).expect("json");
    let pre_turbo = hooks_turbo["fuyu-next"]["PreToolUse"].as_array().expect("pre");
    assert_eq!(pre_turbo.len(), 1);
    assert_eq!(pre_turbo[0]["matcher"], "ask_question");
    assert!(!world.read_file(HOOKS_PATH).expect("hooks").contains("fuyu-agent-"));

    world.set_setting("mode", "strict");
    assert!(world.shows("正在按规则拦命令"));
    let hooks_strict: Value = serde_json::from_str(&world.read_file(HOOKS_PATH).expect("hooks")).expect("json");
    let pre_strict = hooks_strict["fuyu-next"]["PreToolUse"].as_array().expect("pre");
    assert_eq!(pre_strict.len(), 2);
    assert_eq!(pre_strict[1]["matcher"], "run_command");
    assert_eq!(pre_strict[1]["hooks"][0]["timeout"], 150);
    assert!(
        pre_strict[1]["hooks"][0]["command"]
            .as_str()
            .expect("cmd")
            .contains("relay approval antigravity")
    );

    world.set_setting("mode", "turbo");
    let hooks_back: Value = serde_json::from_str(&world.read_file(HOOKS_PATH).expect("hooks")).expect("json");
    assert_eq!(hooks_back["fuyu-next"]["PreToolUse"].as_array().expect("pre").len(), 1);
}

#[test]
fn takes_over_three_old_hook_files_backs_them_up_and_restores_byte_for_byte() {
    let old_status = "{\n  \"fuyu\": { \"Stop\": [{ \"type\": \"command\", \"command\": \"fuyu-agent-status\" }] }\n}\n";
    let old_top = "\u{feff}{\n  \"mine\": { \"Stop\": [] },\n  \"fuyu\": { \"SessionStart\": [] }\n}\n";
    let old_approval = "{\n  \"fuyu-antigravity-approval\": { \"PreToolUse\": [{ \"matcher\": \"run_command\", \"hooks\": [{ \"command\": \"node gate.mjs\" }] }] }\n}\n";

    let builder = Builder::new().with_gemini_dir().setting("mode", "strict");
    builder.fs.put(OLD_STATUS_PATH, old_status);
    builder.fs.put(OLD_TOP_PATH, old_top);
    builder.fs.put(OLD_APPROVAL_PATH, old_approval);
    let mut world = builder.start();

    assert!(world.shows("现在接的是旧版浮屿或旧审批插件"));
    assert!(world.shows("接管前请先在旧版浮屿关掉"));

    world.click("接管");
    assert!(world.fs.file(HOOKS_PATH).is_none(), "single click only asks confirm");
    world.click("接管");

    assert!(world.shows("正在按规则拦命令"));
    assert!(world.shows("旧版浮屿与旧审批插件的钩子已收好"));

    assert_eq!(
        world.read_file(&format!("{OLD_STATUS_PATH}.before-fuyu-next")).as_deref(),
        Some(old_status)
    );
    assert_eq!(
        world.read_file(&format!("{OLD_TOP_PATH}.before-fuyu-next")).as_deref(),
        Some(old_top)
    );
    assert_eq!(
        world.read_file(&format!("{OLD_APPROVAL_PATH}.before-fuyu-next")).as_deref(),
        Some(old_approval)
    );

    let top_after = world.read_file(OLD_TOP_PATH).expect("top");
    assert!(top_after.starts_with('\u{feff}') && top_after.contains("\"mine\""));
    assert!(!top_after.contains("\"fuyu\""));

    world.click("移除钩子");
    world.click("移除钩子");

    assert_eq!(world.read_file(OLD_STATUS_PATH).as_deref(), Some(old_status));
    assert_eq!(world.read_file(OLD_TOP_PATH).as_deref(), Some(old_top));
    assert_eq!(world.read_file(OLD_APPROVAL_PATH).as_deref(), Some(old_approval));
    assert!(world.fs.file(HOOKS_PATH).is_none());
    assert!(world.fs.file(MANIFEST_PATH).is_none());

    let old_status_v2 = "{\n  \"fuyu\": { \"Stop\": [{ \"type\": \"command\", \"command\": \"v2\" }] }\n}\n";
    world.fs.put(OLD_STATUS_PATH, old_status_v2);
    world.click("接管");
    world.click("接管");
    assert_eq!(
        world.read_file(&format!("{OLD_STATUS_PATH}.before-fuyu-next")).as_deref(),
        Some(old_status)
    );
    assert_eq!(
        world.read_file(&format!("{OLD_STATUS_PATH}.before-fuyu-next-2")).as_deref(),
        Some(old_status_v2)
    );

    world.fs.turned_off("test-plugin").expect("turned off");
    assert_eq!(world.read_file(OLD_STATUS_PATH).as_deref(), Some(old_status_v2));
    assert!(world.fs.file(HOOKS_PATH).is_none());
}

#[test]
fn disabled_in_antigravity_and_broken_configs_and_busy_writes_are_handled_safely() {
    let disabled = Builder::new().with_gemini_dir();
    disabled.fs.put(
        AGY_CONFIG_PATH,
        r#"{"plugins":{"fuyu-next":{"enabled":false}}}"#,
    );
    let mut w_dis = disabled.start();
    assert!(w_dis.shows("已在 Antigravity 里关闭浮屿插件"));

    let broken = Builder::new().with_gemini_dir();
    broken.fs.put(HOOKS_PATH, b"\xff\xfe\x00bad".to_vec());
    let mut w_bad = broken.start();
    assert!(w_bad.shows("读不懂 Antigravity 的配置文件"));
    assert_eq!(w_bad.fs.file(HOOKS_PATH).expect("untouched"), b"\xff\xfe\x00bad");

    let busy = Builder::new().with_gemini_dir();
    busy.fs.put(HOOKS_PATH, "{\n  \"other\": {}\n}\n");
    busy.fs.write_before_edits(
        HOOKS_PATH,
        &[
            "{\n  \"other\": { \"n\": 1 }\n}\n",
            "{\n  \"other\": { \"n\": 2 }\n}\n",
            "{\n  \"other\": { \"n\": 3 }\n}\n",
        ],
    );
    let mut w_busy = busy.start();
    w_busy.click("安装钩子");
    assert!(w_busy.shows("一直在被别的程序改"));
    assert_eq!(
        w_busy.read_file(HOOKS_PATH).as_deref(),
        Some("{\n  \"other\": { \"n\": 3 }\n}\n")
    );
}

#[test]
fn reply_marker_and_cli_statusline_and_config_dir_switching_restore_cleanly() {
    let user_rules = "# My Team Rules\n\nKeep code clean.\n";
    let cli_orig = "{\n  \"statusLine\": {\n    \"type\": \"command\",\n    \"command\": \"my-statusline --color\"\n  }\n}\n";

    let builder = Builder::new()
        .with_gemini_dir()
        .setting("replyMarker", true);
    builder.fs.put(RULES_PATH, user_rules);
    builder.fs.put(CLI_SETTINGS_PATH, cli_orig);

    let mut world = builder.start();
    world.click("安装钩子");

    let rules_after = world.read_file(RULES_PATH).expect("rules");
    assert!(rules_after.contains("Keep code clean."));
    assert!(rules_after.contains(MARKER_BEGIN) && rules_after.contains(MARKER_END));

    let next_file = world
        .read_file(&format!("C:/Fuyu/{STATUSLINE_NEXT_FILE}"))
        .expect("next statusline");
    assert_eq!(next_file.trim(), "my-statusline --color");
    let cli_after: Value = serde_json::from_str(&world.read_file(CLI_SETTINGS_PATH).expect("cli")).expect("json");
    assert!(
        cli_after["statusLine"]["command"]
            .as_str()
            .expect("cmd")
            .contains("relay statusline antigravity")
    );

    world.set_setting("replyMarker", false);
    let rules_off = world.read_file(RULES_PATH).expect("rules");
    assert!(rules_off.contains("Keep code clean."));
    assert!(!rules_off.contains(MARKER_BEGIN));

    world.fs.put("D:/second-gemini/.keep", "");
    world.fs.put("D:/second-gemini/antigravity-cli/.keep", "");
    world.set_setting("configDir", "D:/second-gemini");

    assert_eq!(world.read_file(CLI_SETTINGS_PATH).as_deref(), Some(cli_orig));
    assert!(world.fs.file(HOOKS_PATH).is_none());
    assert!(world.shows("还没接上 Antigravity"));

    world.click("安装钩子");
    let second_cli: Value = serde_json::from_str(
        &world
            .read_file("D:/second-gemini/antigravity-cli/settings.json")
            .expect("second cli"),
    )
    .expect("json");
    let _ = GEMINI;
    let _ = json!({});
    assert!(
        second_cli["statusLine"]["command"]
            .as_str()
            .expect("cmd")
            .contains("relay statusline antigravity")
    );
}

#[test]
fn moved_fuyu_program_shows_partial_and_repairs_in_place() {
    let mut world = World::new();
    world.click("安装钩子");
    assert!(world.shows("已接上 Antigravity"));

    world.relay.set_program("D:/NewFuyu/bin/fuyu.exe");
    world.click("打开设置");
    let page = world.page();
    world.fake.show(&page);
    assert!(world.shows("钩子不全"));

    world.click("修复钩子");
    assert!(world.shows("已接上 Antigravity"));
    assert!(world.read_file(HOOKS_PATH).expect("hooks").contains("D:/NewFuyu/bin/fuyu.exe"));
}
