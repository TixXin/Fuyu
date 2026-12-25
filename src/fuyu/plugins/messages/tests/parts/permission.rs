use fuyu_system_integration::notify::{Access, Allowed, Badges, Notices, NotifyV1, Sender};
use fuyu_system_machine::process::Output;
use messages::Act;
use serde_json::json;

use super::rig::{Rig, START, System, build, notice, page, quiet_rig, rig};

fn told(rig: &mut Rig, access: Access) {
    rig.fake.emit(
        NotifyV1::others(),
        &Notices {
            access,
            notices: Vec::new(),
        },
    );
}

fn has(rig: &mut Rig, words: &str) -> bool {
    rig.shown().iter().any(|text| text.contains(words))
}

#[test]
fn never_asked_offers_a_button_and_asks_only_then() {
    let mut rig = rig();
    told(&mut rig, Access::Undecided);
    assert!(has(&mut rig, "请求允许"));
    assert_eq!(rig.system.notify.asked(), 0);
    rig.system.notify.will_answer(Allowed {
        others: Access::Allowed,
        badges: Access::Unsupported,
    });
    rig.fake.click(&page(), "请求允许");
    assert_eq!(rig.system.notify.asked(), 1);
    assert!(!has(&mut rig, "请求允许"));
    rig.there(&[]);
    rig.there(&[notice(1, "QQ", START, &["小林", "通了"])]);
    assert_eq!(rig.bodies(), ["通了"]);
}

#[test]
fn while_asking_the_button_waits_and_a_second_question_is_explained() {
    let mut fake = fuyu_plugin::fake::Fake::<messages::MessagesPlugin>::new()
        .system("windows")
        .at(START)
        .setting("qq", true)
        .start();
    for method in ["cancel", "every"] {
        let id = fake
            .calls()
            .iter()
            .find(|call| call.method == method)
            .expect(method)
            .id;
        fake.reply(id, &false);
    }
    fake.emit(
        NotifyV1::others(),
        &Notices {
            access: Access::Undecided,
            notices: Vec::new(),
        },
    );
    let ask = || fuyu_plugin::api::UserAct {
        action: fuyu_plugin::view::Action::of(&Act::Ask),
        ..Default::default()
    };
    fake.act(&page(), ask());
    fake.act(&page(), ask());
    let asked: Vec<u64> = fake
        .calls()
        .iter()
        .filter(|call| call.method == "ask")
        .map(|call| call.id)
        .collect();
    assert_eq!(asked.len(), 1);
    assert!(
        serde_json::to_string(&fake.render(&page()))
            .unwrap()
            .contains("\"busy\":true")
    );
    fake.fail(asked[0], "busy", "asking already");
    assert!(
        fake.banner(messages::SAID).is_some()
            || fake
                .texts(&page())
                .iter()
                .any(|text| text == "已经在问了，看看屏幕上弹出的窗口")
    );
    assert!(
        !serde_json::to_string(&fake.render(&page()))
            .unwrap()
            .contains("\"busy\":true")
    );
}

#[test]
fn a_no_is_explained_and_recovers_by_itself() {
    let mut rig = rig();
    told(&mut rig, Access::Denied);
    assert!(has(&mut rig, "设置 → 隐私和安全性 → 通知"));
    assert!(!has(&mut rig, "请求允许"), "Windows does not ask twice");
    rig.fake.click(&page(), "打开系统设置");
    assert_eq!(
        rig.system.shell.opened(),
        ["ms-settings:privacy-notifications"]
    );
    assert_eq!(rig.system.notify.asked(), 0);
    rig.act(&Act::Panel(true));
    assert!(
        has(&mut rig, "等系统允许"),
        "it is told next to the source too"
    );
    rig.there(&[]);
    assert!(!has(&mut rig, "等系统允许"));
}

#[test]
fn an_old_windows_says_so_without_buttons() {
    let mut rig = rig();
    told(&mut rig, Access::Unsupported);
    assert!(has(&mut rig, "现在读不到 Windows 的通知"));
    assert!(!has(&mut rig, "打开系统设置"));
    rig.there(&[notice(1, "QQ", START, &["小林", "早就在了"])]);
    assert!(!has(&mut rig, "现在读不到 Windows 的通知"));
    assert!(
        rig.bodies().is_empty(),
        "what is there when it recovers is old"
    );
}

#[test]
fn wechat_alone_needs_no_permission() {
    let mut rig = rig();
    told(&mut rig, Access::Denied);
    rig.set("qq", false);
    assert!(!has(&mut rig, "打开系统设置"));
}

#[test]
fn other_programs_are_heard_once_picked() {
    let mut rig = quiet_rig();
    let sender = |id: &str, name: &str| Sender {
        id: id.into(),
        name: name.into(),
    };
    rig.system.notify.set_senders(vec![
        sender("com.example.Reader", "晨读"),
        sender("com.squirrel.Discord.Discord", "Discord"),
    ]);
    rig.act(&Act::Panel(true));
    assert!(has(&mut rig, "晨读"));
    assert!(
        !rig.shown().contains(&"Discord".to_owned()),
        "it has its own switch"
    );
    rig.fake.toggle(&page(), "晨读", true);
    let old = notice(1, "com.example.reader", START - 1, &["旧文章"]);
    rig.there(std::slice::from_ref(&old));
    assert!(rig.bodies().is_empty());
    let long = "长".repeat(500);
    rig.there(&[
        old,
        notice(2, "com.example.Reader", START, &["新文章", &long]),
    ]);
    assert_eq!(rig.bodies()[0].chars().count(), 300);
    let banner = rig.fake.banner(messages::NEW).unwrap();
    assert_eq!(
        (banner.title.as_str(), banner.ttl_ms),
        ("晨读 · 新文章", 6_000)
    );
    let saved = rig.fake.saved().unwrap()["picked"].clone();
    assert_eq!(
        saved,
        json!([{ "id": "com.example.Reader", "name": "晨读" }])
    );
    rig.fake.toggle(&page(), "晨读", false);
    assert!(rig.bodies().is_empty());
}

#[test]
fn fifty_programs_are_the_most() {
    let picked: Vec<_> = (0..50).map(|number| json!({ "id": format!("com.example.{number}"), "name": format!("应用{number}") })).collect();
    let mut rig = build(System::default(), |fake| {
        fake.state(json!({ "picked": picked }))
    });
    rig.there(&[]);
    rig.system.notify.set_senders(vec![Sender {
        id: "com.example.more".into(),
        name: "再来一个".into(),
    }]);
    rig.act(&Act::Panel(true));
    assert!(has(&mut rig, "最多打开 50 个") && !has(&mut rig, "再来一个"));
    rig.act_with(&Act::Pick("com.example.more".into()), json!(true));
    assert!(!rig.fake.stop().to_string().contains("com.example.more"));
}

#[test]
fn only_what_was_offered_can_be_picked() {
    let mut rig = quiet_rig();
    rig.act_with(&Act::Pick("com.example.unknown".into()), json!(true));
    assert_eq!(
        rig.fake
            .saved()
            .and_then(|state| state["picked"].as_array().map(Vec::len))
            .unwrap_or(0),
        0
    );
}

#[test]
fn the_channel_of_qq_is_checked_and_repaired_only_when_asked() {
    let start = "收不到 QQ 消息？查一下";
    let mut rig = quiet_rig();
    rig.fake.show(&page());
    rig.act(&Act::Panel(true));
    assert!(rig.system.process.runs().is_empty());
    for (said, words) in [
        ("fine\r\n", "Windows 能收到 QQ 的通知"),
        ("off\r\n", "Windows 里关着 QQ 的通知"),
        ("missing\r\n", "没找到 QQ"),
        ("repaired\r\n", "修好了"),
        ("", "没修好"),
    ] {
        let output = Output {
            stdout: said.into(),
            ..Output::default()
        };
        rig.system.process.set_output("powershell.exe", output);
        rig.fake.click(&page(), start);
        assert!(has(&mut rig, words), "{said}");
    }
    let runs = rig.system.process.runs();
    assert_eq!(runs.len(), 5);
    assert_eq!(runs[0].program, "powershell.exe");
    let script = runs[0].args.last().unwrap();
    assert!(script.contains("CreateToastNotifier('QQ')"));

    told(&mut rig, Access::Denied);
    assert!(!has(&mut rig, start));
    rig.there(&[]);
    rig.set("qq", false);
    assert!(!has(&mut rig, start));
}

#[test]
fn only_windows_has_a_channel_to_repair() {
    let mut rig = build(System::default(), |fake| fake.system("macos"));
    let told = Badges {
        access: Access::Allowed,
        badges: Vec::new(),
    };
    rig.fake.emit(NotifyV1::badges(), &told);
    rig.act(&Act::Panel(true));
    assert!(!has(&mut rig, "收不到 QQ 消息"));
}
