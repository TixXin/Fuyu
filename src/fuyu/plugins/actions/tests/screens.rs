mod support;

use actions::Actions;
use fuyu_plugin::api::{Point, Surface};
use fuyu_plugin::fake::{Fake, LOCALES};
use fuyu_plugin::view::{Align, Node};
use support::{Desk, ID, Services, action, answer, page};

fn stretched(node: &Node, found: &mut Vec<String>) {
    let Node::Stack(stack) = node else { return };
    for child in &stack.children {
        if let Node::Button(button) = child
            && !stack.across
            && stack.align == Align::Stretch
        {
            found.push(button.label.clone());
        }
        stretched(child, found);
    }
}

fn check(fake: &mut Fake<Actions>, surface: &Surface) {
    fake.audit(surface);
    let mut found = Vec::new();
    stretched(&fake.render(surface), &mut found);
    assert!(found.is_empty(), "drawn across the whole page: {found:?}");
}

fn type_input(desk: &mut Desk, text: &str) {
    let tree = serde_json::to_string(&desk.fake.render(&page())).unwrap();
    let at = tree.find("\"input-").expect("an input box") + 1;
    let key: String = tree[at..].chars().take_while(|one| *one != '"').collect();
    desk.fake.type_into(&page(), &key, text);
}

#[test]
fn running_without_the_text_stays_on_the_form_and_keeps_what_was_typed() {
    let mut desk = Desk::new();
    desk.import(&action(ID, r#""accepts":{"input":"text"},"steps":[{"type":"http","method":"GET","url":"https://api.example.com/x","headers":{"Authorization":"{{secret.key}}"}},{"type":"show","text":"{{prev}}"}]"#));
    desk.services.net.answer(answer(200, &[], "answered"));
    desk.click("运行");
    desk.fake.fill(&page(), "key", "value");
    desk.click("运行");
    assert!(
        desk.texts().contains("这个动作要接一段文字") && desk.texts().contains("取消"),
        "{}",
        desk.texts()
    );
    type_input(&mut desk, "words");
    desk.click("运行");
    assert!(desk.texts().contains("answered"), "{}", desk.texts());
}

#[test]
fn every_surface_passes_the_shared_screen_checks() {
    let widget = Surface::new(Point::Widget, "pinned");
    let full = action(
        ID,
        r#""accepts":{"input":"text"},"keybinding":"Ctrl+Alt+K","surfaces":["hotkey","search"],"params":[{"id":"loud","label":{"zh-CN":"大声","en":"Loud"},"type":"boolean"},{"id":"way","label":{"zh-CN":"方式","en":"Way"},"type":"select","options":["a","b"]}],"steps":[{"type":"http","method":"GET","url":"https://api.example.com/x","headers":{"Authorization":"{{secret.key}}"}},{"type":"show","text":"{{prev}}","actions":["copy","paste","todo"]}]"#,
    )
    .replace(r#""试验""#, r#"{"zh-CN":"试验","en":"Trial"}"#);
    for locale in LOCALES {
        let say = |zh: &'static str, en: &'static str| if locale == "en" { en } else { zh };
        let mut desk = Desk::built(Services::default(), None, locale, None);
        check(&mut desk.fake, &page());
        check(&mut desk.fake, &widget);

        desk.click(say("新建", "New"));
        check(&mut desk.fake, &page());
        desk.fake.type_into(&page(), "draft-new", "{ not json");
        desk.click(say("保存", "Save"));
        check(&mut desk.fake, &page());

        desk.click(say("取消", "Cancel"));
        desk.click(say("导入", "Import"));
        check(&mut desk.fake, &page());
        desk.fake.type_into(&page(), "import", &full);
        desk.click(say("查看", "Look"));
        check(&mut desk.fake, &page());
        desk.click(say("导入", "Import"));
        check(&mut desk.fake, &page());

        desk.click(say("放到面板组件", "Add to widget"));
        check(&mut desk.fake, &widget);
        for (kind, value) in [
            ("once", "2027-01-16 09:00"),
            ("interval", "30"),
            ("daily", "09:00 1,5"),
            ("cron", "0 9 * * 1"),
        ] {
            desk.choose(say("定时方式", "Kind of schedule"), kind);
            desk.fake
                .submit(&page(), &format!("schedule-{ID}-{kind}"), value);
            check(&mut desk.fake, &page());
        }

        desk.click(say("运行", "Run"));
        check(&mut desk.fake, &page());
        desk.services.net.answer(answer(200, &[], "done"));
        desk.fake.fill(&page(), "key", "value");
        desk.click(say("运行", "Run"));
        check(&mut desk.fake, &page());
        type_input(&mut desk, "words");
        desk.click(say("运行", "Run"));
        check(&mut desk.fake, &page());
        desk.click(say("复制", "Copy"));
        check(&mut desk.fake, &page());

        desk.home();
        check(&mut desk.fake, &page());
    }
}
