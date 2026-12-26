use fuyu_system_integration::notify::{Access, Badge, Badges, NotifyV1};
use messages::{Act, FEED, NEW};

use super::rig::{CARGO, Rig, START, System, build, notice, page, quiet_rig};

fn mac() -> Rig {
    build(System::default(), |fake| fake.system("macos"))
}

fn dock(rig: &mut Rig, badges: &[(&str, &str)]) {
    let badge = |(app, text): &(&str, &str)| Badge {
        app: (*app).into(),
        running: true,
        text: (*text).into(),
    };
    let told = Badges {
        access: Access::Allowed,
        badges: badges.iter().map(badge).collect(),
    };
    assert_eq!(rig.fake.emit(NotifyV1::badges(), &told), 1);
}

const QQ: &str = "com.tencent.qq";
const WECHAT: &str = "com.tencent.xinWeChat";

#[test]
fn tells_when_a_count_grows() {
    let mut rig = mac();
    dock(&mut rig, &[(QQ, "3"), (WECHAT, "")]);
    assert!(rig.ids().is_empty(), "the first count is where to start");
    dock(&mut rig, &[(QQ, "5"), (WECHAT, "")]);
    assert_eq!(rig.fake.banner(NEW).unwrap().title, "QQ · 5 条未读");
    assert_eq!(rig.source("qq").unread, 5);
    dock(&mut rig, &[(QQ, "6"), (WECHAT, "1")]);
    assert_eq!(
        (rig.source("qq").unread, rig.source("wechat").unread),
        (6, 1)
    );
    dock(&mut rig, &[(QQ, "4"), (WECHAT, "1")]);
    assert_eq!(
        rig.source("qq").unread,
        4,
        "a smaller count is not a look, only a number"
    );
}

#[test]
fn an_empty_badge_clears_but_a_closed_program_does_not() {
    let mut rig = mac();
    dock(&mut rig, &[(QQ, ""), (WECHAT, "")]);
    dock(&mut rig, &[(QQ, "1"), (WECHAT, "2")]);
    let before = rig
        .system
        .timer
        .waits()
        .iter()
        .filter(|wait| **wait == 4_000)
        .count();
    dock(&mut rig, &[(QQ, "")]);
    let after = rig
        .system
        .timer
        .waits()
        .iter()
        .filter(|wait| **wait == 4_000)
        .count();
    assert_eq!(
        after,
        before + 1,
        "it looks a second time before it believes it"
    );
    assert_eq!(
        (rig.source("qq").unread, rig.source("wechat").unread),
        (0, 2)
    );
    dock(&mut rig, &[(QQ, ""), (WECHAT, "2")]);
    assert_eq!(rig.ids(), ["count"], "it came back with its old count");
}

#[test]
fn an_unreadable_dock_changes_nothing() {
    let mut rig = mac();
    dock(&mut rig, &[(QQ, "")]);
    dock(&mut rig, &[(QQ, "2")]);
    rig.fake.emit(
        NotifyV1::badges(),
        &Badges {
            access: Access::Denied,
            badges: Vec::new(),
        },
    );
    assert_eq!(rig.source("qq").unread, 2);
    let shown = rig.shown().join("\n");
    assert!(
        shown.contains("系统设置 → 隐私与安全性 → 辅助功能"),
        "{shown}"
    );
    dock(&mut rig, &[(QQ, "2")]);
    assert_eq!(rig.ids().len(), 1);
}

#[test]
fn says_that_other_programs_cannot_be_read_and_hides_tim() {
    let mut rig = mac();
    assert!(
        !rig.fake
            .plugin()
            .sources()
            .iter()
            .any(|source| source.id == "tim")
    );
    rig.act(&Act::Panel(true));
    let shown = rig.shown().join("\n");
    assert!(shown.contains("Mac 不让别的软件读通知"), "{shown}");
    assert!(shown.contains("只知道未读数变多了"));
}

#[test]
fn every_chat_program_tells_what_a_mac_sees_of_it() {
    let sources = [
        "qq", "wechat", "telegram", "discord", "whatsapp", "tim", "feishu", "dingtalk", "wecom",
        "line",
    ];
    let mut wrong = Vec::new();
    for source in sources {
        let start = format!("{{ key = \"{source}\",");
        let line = CARGO
            .lines()
            .find(|line| line.trim_start().starts_with(&start))
            .expect("a setting");
        let help = line.split_once("help = { zh = \"").expect("help").1;
        let (zh, en) = help.split_once("\", en = \"").expect("both languages");
        let windows = zh.starts_with("Windows 上：") && en.starts_with("On Windows: ");
        let chinese = ["Mac", "程序坞", "辅助功能"].iter().all(|word| zh.contains(word));
        let english = ["Mac", "Dock", "Accessibility"].iter().all(|word| en.contains(word));
        if !(windows && chinese && english) {
            wrong.push(source);
        }
    }
    assert_eq!(wrong, Vec::<&str>::new());
}

fn inbox_rows(rig: &mut Rig) -> String {
    rig.set("layout", "inbox");
    serde_json::to_string(&rig.fake.rows(&page(), FEED, 0, 9)).unwrap()
}

#[test]
fn a_count_on_the_dock_has_nothing_to_copy() {
    let mut rig = mac();
    dock(&mut rig, &[(QQ, "")]);
    dock(&mut rig, &[(QQ, "3")]);
    let rows = inbox_rows(&mut rig);
    assert!(rows.contains("3 条未读"), "{rows}");
    assert!(!rows.contains("复制内容"), "{rows}");
    rig.fake.audit(&page());
}

#[test]
fn a_reminder_without_words_has_nothing_to_copy_and_a_message_has() {
    let mut rig = quiet_rig();
    rig.flash("Weixin.exe");
    let rows = inbox_rows(&mut rig);
    assert!(rows.contains("有新消息"), "{rows}");
    assert!(!rows.contains("复制内容"), "{rows}");
    rig.there(&[notice(1, "QQ", START, &["小林", "到了"])]);
    let rows = rig.fake.rows(&page(), FEED, 0, 9);
    let copies: Vec<bool> = rows
        .iter()
        .map(|row| serde_json::to_string(row).unwrap().contains("复制内容"))
        .collect();
    assert_eq!(copies.iter().filter(|copies| **copies).count(), 1, "{rows:?}");
    let said = rows
        .iter()
        .find(|row| row.title[0].text == "小林")
        .expect("the message");
    assert_eq!(said.buttons.len(), 1);
    assert!(serde_json::to_string(said).unwrap().contains("复制内容"));
}
