mod support;

use agent_antigravity::Antigravity;
use fuyu_contracts_agents::jump::{Landed, Reach, Why};
use fuyu_contracts_ai::ai::{AiV1, Status as AiStatus};
use fuyu_plugin::{
    Frame, Plugin, Point, Surface,
    api::Inbound,
    fake::{LOCALES, assert_texts},
    view::check,
};
use serde_json::json;
use support::{Builder, GEMINI, World};

fn assert_narrow_renders(world: &mut World) {
    let surface = world.page();
    let mut next_id = 90_000u64;
    for width in [360, 320, 280] {
        for dark in [true, false] {
            next_id += 1;
            let frame = Frame {
                width,
                height: 420,
                dark,
            };
            world.fake.send(Inbound::Render {
                id: next_id,
                surface: surface.clone(),
                frame,
            });
            let tree = world.fake.render(&surface);
            check(&tree).expect("valid UI tree");
        }
    }
}

#[test]
fn bilingual_texts_have_identical_keys() {
    assert_texts(Antigravity::TEXT);
}

#[test]
fn every_surface_and_state_passes_audit_in_chinese_and_english_and_narrow_frames() {
    for locale in LOCALES {
        let mut absent = Builder::new().locale(locale).start();
        let page = absent.page();
        absent.fake.audit(&page);
        assert_narrow_renders(&mut absent);

        let disabled_b = Builder::new().with_gemini_dir().locale(locale);
        disabled_b.fs.put(
            &format!("{GEMINI}/config/config.json"),
            r#"{"plugins":{"fuyu-next":{"enabled":false}}}"#,
        );
        let mut disabled = disabled_b.start();
        disabled.fake.audit(&page);

        let old_b = Builder::new().with_gemini_dir().locale(locale).setting("mode", "triage");
        old_b.fs.put(
            &format!("{GEMINI}/config/plugins/fuyu/hooks.json"),
            r#"{"fuyu":{"Stop":[]}}"#,
        );
        let mut old_hooks = old_b.start();
        old_hooks.fake.audit(&page);

        let broken_b = Builder::new().with_gemini_dir().locale(locale);
        broken_b.fs.put(
            &format!("{GEMINI}/config/plugins/fuyu-next/hooks.json"),
            "{ broken",
        );
        broken_b.relay.hold_elsewhere();
        let mut broken = broken_b.start();
        broken.fake.audit(&page);

        let lost_b = Builder::new().with_gemini_dir().locale(locale);
        lost_b.legacy.set_home("C:/old-fuyu");
        lost_b.fs.put(
            "C:/old-fuyu/plugins-v3/data/@fuyu/antigravity-approval/config.json",
            "{ damaged",
        );
        let mut lost = lost_b.start();
        lost.fake.audit(&page);

        let rich_b = Builder::new()
            .with_gemini_dir()
            .locale(locale)
            .setting("mode", "triage")
            .setting("allowPrefixes", "  pnpm test  \n\ncargo check");
        let mut rich = rich_b.start();
        let install_label = if locale == "en" { "Install hooks" } else { "安装钩子" };
        rich.click(install_label);
        rich.ai.set_status(AiStatus {
            engine: "local".to_owned(),
            ready: true,
            local: true,
            ..AiStatus::default()
        });
        rich.fake.emit(AiV1::changed(), &());
        rich.fake.audit(&page);

        rich.set_setting("mode", "strict");
        rich.told_status(
            "running",
            json!({
                "conversationId": "s-work",
                "cwd": "C:/work/alpha",
                "lastUserInput": "Refactor router module",
                "modelName": "gemini-3.8-pro-high"
            }),
        );
        rich.fake.audit(&Surface::new(Point::Collapsed, "status"));

        rich.told_status(
            "ask",
            json!({
                "conversationId": "s-wait",
                "cwd": "C:/work/beta",
                "lastUserInput": "Choose database driver",
                "toolCall": { "name": "ask_question", "args": {} }
            }),
        );
        rich.fake.audit(&Surface::new(Point::Collapsed, "status"));
        rich.fake.audit(&Surface::new(Point::Banner, "notice"));

        rich.told_status(
            "stop",
            json!({
                "conversationId": "s-done",
                "cwd": "C:/work/gamma",
                "lastUserInput": "Update release script",
                "last_assistant_message": "Updated successfully.\n✓"
            }),
        );
        rich.told_status(
            "end",
            json!({
                "conversationId": "s-done",
                "hookEventName": "SessionEnd"
            }),
        );

        rich.ask_cmd("c1", "s-work", "npm publish --access public");
        rich.ask_cmd("c2", "s-wait", &format!("python -c \"{}\"", "a".repeat(17_000)));
        rich.fake.audit(&page);
        rich.fake.audit(&Surface::new(Point::Collapsed, "status"));
        rich.fake.audit(&Surface::new(Point::Banner, "approval"));
        assert_narrow_renders(&mut rich);

        rich.terminals.answer(Landed {
            reach: Reach::Nowhere,
            why: Some(Why::Hidden),
            extension: "VS Code".to_owned(),
            ..Landed::default()
        });
        let back_label = if locale == "en" {
            "Leave to Antigravity"
        } else {
            "交回 Antigravity"
        };
        rich.press_banner("approval", back_label);
        rich.fake.audit(&Surface::new(Point::Banner, "jump"));
        rich.fake.audit(&Surface::new(Point::Banner, "approval-next"));

        let go_label = if locale == "en" { "Go to it" } else { "跳过去" };
        rich.click(go_label);
        rich.fake.audit(&page);
    }
}
