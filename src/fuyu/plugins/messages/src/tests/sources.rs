use fuyu_system_desktop::apps::App;
use fuyu_system_integration::notify::{MAX_RULES, Sender};

use crate::source::{
    MOST_PICKED, Picked, SOURCES, Spec, can_pick, is_repair_test, of_sender, spec,
};

fn sender(id: &str, name: &str) -> Sender {
    Sender {
        id: id.into(),
        name: name.into(),
    }
}

fn app(file: &str) -> App {
    App {
        name: file.rsplit_once('.').map_or(file, |(name, _)| name).into(),
        file: file.into(),
        path: String::new(),
        own: false,
    }
}

#[test]
fn knows_who_sent_a_notification() {
    let cases = [
        ("QQ", "QQ", Some("qq")),
        (
            "Telegram.TelegramDesktop.4F1A",
            "Telegram Desktop",
            Some("telegram"),
        ),
        (
            "TelegramMessengerLLP.TelegramDesktop_abc!Store",
            "",
            Some("telegram"),
        ),
        ("com.squirrel.Discord.Discord", "Discord", Some("discord")),
        (
            "com.squirrel.DiscordCanary.DiscordCanary",
            "",
            Some("discord"),
        ),
        (
            "5319275A.WhatsAppDesktop_cv1!App",
            "WhatsApp",
            Some("whatsapp"),
        ),
        ("Tencent.TIM", "TIM", Some("tim")),
        ("com.bytedance.Feishu", "", Some("feishu")),
        ("electron.app.Lark", "", Some("feishu")),
        ("whatever", "飞书", Some("feishu")),
        ("DingTalk.App", "钉钉", Some("dingtalk")),
        ("Tencent.WXWork", "", Some("wecom")),
        ("x", "企业微信", Some("wecom")),
        ("NAVER.LINEwin8_x!LINE", "LINE", Some("line")),
        ("jp.naver.line.desktop", "", Some("line")),
        ("C:\\Apps\\LINE\\bin\\LINE.exe", "", Some("line")),
        ("Timeline.App", "Timeline", None),
        ("com.example.online", "Online", None),
        ("com.linear.app", "Linear", None),
        ("Tencent.WeChat", "WeChat", None),
        ("com.example.clark", "Clark", None),
        ("Tencent.QQMusic", "QQ音乐", None),
    ];
    for (id, name, wanted) in cases {
        assert_eq!(
            of_sender(&sender(id, name)).map(|spec| spec.id),
            wanted,
            "{id} {name}"
        );
    }
}

#[test]
fn knows_which_program_it_is() {
    for (file, wanted) in [
        ("Weixin.exe", "wechat"),
        ("wechat.exe", "wechat"),
        ("QQ.exe", "qq"),
        ("DiscordPTB.exe", "discord"),
        ("微信.app", "wechat"),
    ] {
        let found: Vec<_> = SOURCES
            .iter()
            .filter(|spec| spec.is_program(&app(file)))
            .map(|spec| spec.id)
            .collect();
        assert_eq!(found, [wanted], "{file}");
    }
    assert!(
        !SOURCES
            .iter()
            .any(|spec| spec.is_program(&app("QQMusic.exe")))
    );
}

#[test]
fn every_source_has_an_own_id_and_can_be_heard_on_both_systems() {
    for spec in &SOURCES {
        assert!(
            !spec.exes.is_empty() && !spec.bundles.is_empty() && !spec.names.is_empty(),
            "{}",
            spec.id
        );
        assert_eq!(
            SOURCES.iter().filter(|other| other.id == spec.id).count(),
            1
        );
    }
    assert!(SOURCES.iter().flat_map(Spec::asks).count() + MOST_PICKED <= MAX_RULES);
    assert!(
        spec("wechat").unwrap().rules.is_empty(),
        "WeChat shows no notifications"
    );
}

#[test]
fn only_other_programs_can_be_picked() {
    assert!(can_pick(&sender("com.example.reader", "Reader")));
    assert!(
        !can_pick(&sender("com.squirrel.Discord.Discord", "Discord")),
        "it has its own switch"
    );
    assert!(
        !can_pick(&sender("com.tixxin.fuyu", "Fuyu")),
        "Fuyu would answer itself"
    );
    assert!(!can_pick(&sender("", "Nameless")));
    assert!(!can_pick(&sender("a\"b", "Quote")));
    assert!(!can_pick(&sender(&"x".repeat(257), "Long")));
    let picked = Picked {
        id: "Com.Example".into(),
        name: "E".into(),
    };
    assert!(picked.is("com.example"));
    assert_eq!(picked.source(), "app:com.example");
}

#[test]
fn the_test_notices_of_the_repair_are_not_messages() {
    let texts = |lines: &[&str]| {
        lines
            .iter()
            .map(|line| (*line).to_owned())
            .collect::<Vec<_>>()
    };
    let english = "Local channel test; this is not a chat message.";
    assert!(is_repair_test(&texts(&[
        "Fuyu QQ notification diagnostic",
        english
    ])));
    assert!(is_repair_test(&texts(&[
        "FocuSD QQ notification diagnostic",
        "a",
        english
    ])));
    assert!(is_repair_test(&texts(&[
        "FocuSD QQ 通知诊断",
        "这是本机通道测试，不是聊天消息。"
    ])));
    assert!(!is_repair_test(&texts(&[
        "Fuyu QQ notification diagnostic",
        "看看这个"
    ])));
    assert!(!is_repair_test(&texts(&["小林", english])));
}
