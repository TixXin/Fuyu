mod support;

use fuyu_plugin::api::Point;
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::{Surface, Texts};
use serde_json::json;
use support::{World, fakes};

#[test]
fn texts_match() {
    assert_texts(Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") });
}

#[test]
fn the_page_the_strip_and_the_banners_pass_the_audit_in_both_languages() {
    for (locale, typed, install, allow) in
        [("zh-CN", "修一下登录", "安装钩子", "允许"), ("en", "Fix the login", "Install hooks", "Allow")]
    {
        let (relay, fs) = fakes(None);
        let mut world = World::on(relay, fs, Fake::new().locale(locale));
        let page = world.page();
        world.fake.audit(&page);
        world.click(install);
        world.fake.audit(&page);
        world.says("UserPromptSubmit", json!({ "prompt": typed }));
        world.fake.audit(&Surface::new(Point::Collapsed, "status"));
        world.says("Notification", json!({ "notification_type": "permission_prompt", "message": typed }));
        world.fake.audit(&Surface::new(Point::Banner, "notice"));
        world.ask("1", json!({ "session_id": "s", "tool_name": "Execute", "tool_input": { "command": "ls" } }));
        world.fake.audit(&page);
        world.fake.audit(&Surface::new(Point::Banner, "approval"));
        world.click(allow);
        world.says("Stop", json!({}));
        world.fake.audit(&Surface::new(Point::Banner, "notice"));
    }
}
