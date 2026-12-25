mod support;

use fuyu_plugin::api::Point;
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::{Surface, Texts};
use serde_json::json;
use support::{World, fakes, prompt, record};

#[test]
fn texts_match() {
    assert_texts(Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") });
}

#[test]
fn the_page_the_strip_and_the_banners_pass_the_audit_in_both_languages() {
    for (locale, typed, install, go) in
        [("zh-CN", "修一下登录", "安装钩子", "跳过去"), ("en", "Fix the login", "Install hooks", "Go to it")]
    {
        let (relay, fs) = fakes(None);
        let mut world = World::build(relay, fs, Fake::new().locale(locale), None);
        let page = world.page();
        world.fake.audit(&page);
        world.click(install);
        world.fake.audit(&page);
        world.says("UserPromptSubmit", json!({ "prompt": [{ "type": "text", "text": typed }] }));
        world.fake.audit(&Surface::new(Point::Collapsed, "status"));
        world.says("PermissionRequest", json!({ "tool_name": "Bash", "tool_input": { "command": "ls" } }));
        world.fake.audit(&Surface::new(Point::Collapsed, "status"));
        world.fake.audit(&Surface::new(Point::Banner, "notice"));
        world.click(go);
        world.fake.audit(&page);
    }
}

#[test]
fn sessions_read_from_disk_pass_the_audit() {
    let (relay, fs) = fakes(None);
    let state = json!({ "title": "Login", "lastPrompt": "Fix the login" });
    record(&fs, "session_a", state, &[prompt(1_000, "Fix the login")]);
    let mut world = World::build(relay, fs, Fake::new().locale("en"), None);
    let page = world.page();
    world.fake.audit(&page);
}
