use fuyu_plugin::Plugin;
use fuyu_plugin::fake::assert_texts;
use fuyu_system_input::clipboard::Content;
use messages::{Act, FEED, MessagesPlugin};
use serde_json::json;

use super::rig::{QQ, START, System, build, notice, page, quiet_rig};

const HOUR: u64 = 3_600_000;

#[test]
fn both_languages_have_the_same_words() {
    assert_texts(MessagesPlugin::TEXT);
    let mut rig = build(System::default(), |fake| fake.locale("en"));
    rig.there(&[]);
    assert!(rig.shown().contains(&"All caught up".to_owned()));
    rig.there(&[notice(1, QQ, START, &["Lin", "one"])]);
    assert_eq!(rig.rows()[0], "Lin");
    assert!(rig.shown().contains(&"1 unread".to_owned()));
}

#[test]
fn it_serves_what_it_says() {
    assert_eq!(quiet_rig().fake.serves(), ["messages/v1"]);
}

#[test]
fn without_a_source_it_points_to_the_settings() {
    let mut rig = build(System::default(), |fake| {
        fake.setting("qq", false).setting("wechat", false)
    });
    assert!(rig.shown().contains(&"还没有打开任何消息来源".to_owned()));
    rig.fake.click(&page(), "打开设置");
    assert_eq!(rig.system.island.settings_asked(), [""]);
}

#[test]
fn an_empty_page_tells_about_today() {
    let mut rig = quiet_rig();
    assert!(rig.shown().contains(&"来了新消息会显示在这里".to_owned()));
    rig.there(&[
        notice(1, QQ, START, &["小林", "一"]),
        notice(2, QQ, START, &["小林", "二"]),
    ]);
    rig.act(&Act::Clear(None));
    let shown = rig.shown();
    assert!(
        shown
            .iter()
            .any(|text| text.starts_with("今天收到 2 条") && text.ends_with("来自QQ")),
        "{shown:?}"
    );
    rig.fake.pass(24 * HOUR);
    assert!(rig.shown().contains(&"来了新消息会显示在这里".to_owned()));
    rig.there(&[notice(3, QQ, START, &["小林", "三"])]);
    rig.act(&Act::Clear(None));
    let shown = rig.shown();
    assert!(shown.iter().any(|text| text.starts_with("今天收到 1 条")), "{shown:?}");
}

#[test]
fn three_panes_show_the_chosen_message() {
    let mut rig = quiet_rig();
    rig.there(&[
        notice(1, QQ, START, &["小林", "验证码 418209"]),
        notice(2, QQ, START, &["阿远", "看 https://example.com/a"]),
    ]);
    assert!(rig.shown().contains(&"选一条，在这里看内容".to_owned()));
    let row = rig
        .fake
        .rows(&page(), FEED, 0, 9)
        .into_iter()
        .find(|row| row.title[0].text == "小林")
        .unwrap()
        .id;
    rig.fake.tap(&page(), &row);
    let shown = rig.shown();
    for wanted in ["打开QQ", "验证码 418209", "复制 418209", "从这里去掉"] {
        assert!(shown.contains(&wanted.to_owned()), "{wanted}: {shown:?}");
    }
    assert_eq!(rig.source("qq").unread, 1);
    rig.fake.click(&page(), "复制 418209");
    assert_eq!(rig.system.clipboard.content(), Content::text("418209"));
    rig.fake.click(&page(), "从这里去掉");
    assert_eq!(rig.ids().len(), 1);
    assert!(rig.shown().contains(&"选一条，在这里看内容".to_owned()));
}

#[test]
fn a_reminder_without_words_says_why() {
    let mut rig = quiet_rig();
    rig.flash("Weixin.exe");
    assert!(
        rig.rows()
            .contains(&"只知道有新消息，看不到内容".to_owned())
    );
    rig.act(&Act::Choose("wechat".into(), "hint".into()));
    assert!(
        rig.shown()
            .iter()
            .any(|text| text.starts_with("微信不发 Windows 通知"))
    );
}

#[test]
fn the_unified_inbox_opens_on_a_press_and_filters_by_source() {
    let mut rig = build(System::default(), |fake| fake.setting("layout", "inbox"));
    rig.there(&[]);
    rig.system
        .windows
        .set_windows(vec![super::rig::window(2, "QQ.exe")]);
    rig.there(&[notice(1, QQ, START, &["小林", "第一行\n第二行"])]);
    rig.flash("Weixin.exe");
    assert_eq!(rig.fake.rows(&page(), FEED, 0, 9).len(), 2);
    let long = rig
        .fake
        .rows(&page(), FEED, 0, 9)
        .into_iter()
        .find(|row| row.title[0].text == "小林")
        .unwrap();
    assert_eq!((long.children.len(), long.buttons.len()), (1, 1));
    rig.act_with(&Act::Filter(None), json!("qq"));
    assert_eq!(rig.fake.rows(&page(), FEED, 0, 9).len(), 1);
    rig.act_with(&Act::Filter(None), json!(""));
    assert_eq!(rig.fake.rows(&page(), FEED, 0, 9).len(), 2);
    rig.fake
        .pick_row(&page(), FEED, &[long.id.as_str()], "标为已读");
    assert_eq!(rig.source("qq").unread, 0);
    rig.fake.tap(&page(), &long.id);
    assert_eq!(
        rig.ids(),
        ["hint"],
        "pressed is opened, opened is looked at"
    );
}

#[test]
fn one_chat_is_one_row_and_old_ones_are_grouped() {
    let mut rig = quiet_rig();
    rig.there(&[notice(1, QQ, START, &["小林", "一"])]);
    rig.fake.pass(60_000);
    rig.there(&[
        notice(1, QQ, START, &["小林", "一"]),
        notice(2, QQ, START + 60_000, &["小林", "二"]),
    ]);
    let rows = rig.rows();
    assert!(
        rows.contains(&"2 条".to_owned()) && rows.contains(&"二".to_owned()),
        "{rows:?}"
    );
    rig.act(&Act::Choose("qq".into(), format!("n2-{}", START + 60_000)));
    let shown = rig.shown();
    assert!(shown.contains(&"一".to_owned()) && shown.contains(&"二".to_owned()));
}

#[test]
fn many_long_messages_still_fit() {
    for layout in ["reader", "inbox"] {
        let mut rig = build(System::default(), |fake| fake.setting("layout", layout));
        rig.there(&[]);
        let long = "很长的一句话。".repeat(600);
        let all: Vec<_> = (0..30)
            .map(|id| notice(id, QQ, START, &["小林", &long]))
            .collect();
        rig.there(&all);
        rig.act(&Act::Choose("qq".into(), rig.ids()[0].clone()));
        let tree = serde_json::to_vec(&rig.fake.render(&page())).unwrap();
        assert!(
            tree.len() < fuyu_plugin::view::BYTE_LIMIT,
            "{layout}: {}",
            tree.len()
        );
        let rows = serde_json::to_vec(&rig.fake.rows(&page(), FEED, 0, 60)).unwrap();
        assert!(
            rows.len() < fuyu_plugin::view::BYTE_LIMIT,
            "{layout}: {}",
            rows.len()
        );
    }
}

#[test]
fn the_widget_counts_by_source_and_opens_what_is_there() {
    let widget = fuyu_plugin::Surface::new(fuyu_plugin::Point::Widget, "unread");
    let mut rig = quiet_rig();
    rig.fake.show(&widget);
    assert_eq!(rig.fake.texts(&widget), ["没有未读"]);
    rig.there(&[
        notice(1, "QQ", START, &["小林", "到了"]),
        notice(2, "QQ", START + 1, &["阿禾", "在吗"]),
    ]);
    assert_eq!(rig.fake.texts(&widget), ["2", "QQ 2"]);
    rig.act(&Act::Show(Some("qq".into())));
    assert_eq!(rig.system.island.asked(), [Some("main".to_owned())]);
    rig.flash("Weixin.exe");
    let texts = rig.fake.texts(&widget);
    assert_eq!(texts, ["2", "QQ 2", "微信 新消息"]);
    rig.act(&Act::Clear(None));
    assert_eq!(rig.fake.texts(&widget), ["没有未读"]);
}
