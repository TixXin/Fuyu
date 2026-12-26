use fuyu_plugin::Closed;
use fuyu_system_input::clipboard::Content;
use fuyu_system_base::timer::{Due, TimerV1};
use fuyu_system_machine::power::PowerV1;
use messages::{Act, NEW, SAID, UNREAD};

use super::rig::{QQ, Rig, START, System, build, notice, quiet_rig};

#[test]
fn a_code_can_be_copied_from_the_banner_and_leaves_no_trace() {
    let mut rig = quiet_rig();
    rig.there(&[notice(
        1,
        QQ,
        START,
        &["青禾书店", "登录验证码 418209，5 分钟内有效"],
    )]);
    let labels: Vec<_> = rig
        .fake
        .banner(NEW)
        .unwrap()
        .buttons
        .into_iter()
        .map(|button| button.label)
        .collect();
    assert_eq!(labels, ["复制 418209", "打开", "5 分钟后再提醒"]);
    let id = rig.ids()[0].clone();
    rig.act(&Act::CopyCode("qq".into(), id));
    assert_eq!(rig.system.clipboard.content(), Content::text("418209"));
    assert_eq!(rig.source("qq").unread, 0);
    assert_eq!(rig.fake.banner(SAID).unwrap().title, "已复制");
}

#[test]
fn a_code_is_written_as_not_to_be_recorded_and_plain_words_are_not() {
    let mut fake = fuyu_plugin::fake::Fake::<messages::MessagesPlugin>::new()
        .system("windows")
        .at(START)
        .start();
    let first = fake
        .calls()
        .iter()
        .find(|call| call.method == "cancel")
        .expect("the first question")
        .id;
    fake.reply(first, &false);
    let second = fake
        .calls()
        .iter()
        .find(|call| call.method == "every")
        .expect("the second question")
        .id;
    fake.reply(second, &());
    let told = |notices| fuyu_system_integration::notify::Notices {
        access: fuyu_system_integration::notify::Access::Allowed,
        notices,
    };
    let others = fuyu_system_integration::notify::NotifyV1::others();
    let set = [
        ("qq".to_owned(), true.into()),
        ("otpCopy".to_owned(), true.into()),
    ];
    fake.change_settings(set.into());
    fake.emit(others, &told(Vec::new()));
    fake.emit(
        others,
        &told(vec![notice(1, QQ, START, &["书店", "验证码 418209"])]),
    );
    let id = format!("n1-{START}");
    for (act, wanted) in [
        (Act::CopyCode("qq".into(), id.clone()), true),
        (Act::Copy("qq".into(), id), false),
    ] {
        let act = fuyu_plugin::api::UserAct {
            action: fuyu_plugin::view::Action::of(&act),
            ..Default::default()
        };
        fake.act(&super::rig::page(), act);
        let write = fake
            .calls()
            .iter()
            .rfind(|call| call.method == "write")
            .expect("a copy");
        assert_eq!(write.body["unrecorded"], wanted);
    }
}

#[test]
fn codes_are_left_alone_when_the_user_says_so() {
    let mut rig = build(System::default(), |fake| fake.setting("otpCopy", false));
    rig.there(&[]);
    rig.there(&[notice(1, QQ, START, &["青禾书店", "登录验证码 418209"])]);
    assert_eq!(rig.fake.banner(NEW).unwrap().buttons.len(), 2);
    assert_eq!(rig.fake.plugin().told().messages[0].code, None);
}

#[test]
fn several_at_once_are_one_banner() {
    let mut rig = quiet_rig();
    let mut all = vec![
        notice(1, QQ, START, &["小林", "一"]),
        notice(2, QQ, START + 1, &["小林", "二"]),
    ];
    rig.fake.pass(10);
    rig.there(&all);
    assert_eq!(rig.fake.banner(NEW).unwrap().body, "二（还有 1 条）");
    all.push(notice(3, QQ, START + 2, &["阿远", "三"]));
    rig.there(&all);
    assert_eq!(rig.fake.banner(NEW).unwrap().body, "三（还有 2 条）");
    rig.fake.close_banner(NEW, Closed::Expired);
    all.push(notice(4, QQ, START + 3, &["阿远", "四"]));
    rig.there(&all);
    assert_eq!(rig.fake.banner(NEW).unwrap().body, "四");
}

#[test]
fn a_locked_screen_shows_only_who_and_how_many() {
    let mut rig = quiet_rig();
    rig.there(&[notice(1, QQ, START, &["小林", "看得见"])]);
    rig.fake.emit(PowerV1::lock(), &());
    assert!(rig.fake.banner(NEW).is_none(), "what was up goes away");
    let secret = notice(2, QQ, START + 1, &["青禾书店", "验证码 418209"]);
    rig.there(std::slice::from_ref(&secret));
    let banner = rig.fake.banner(NEW).unwrap();
    assert_eq!(
        (
            banner.title.as_str(),
            banner.body.as_str(),
            banner.buttons.len()
        ),
        ("QQ", "收到 1 条新消息", 0)
    );
    rig.there(&[secret, notice(3, QQ, START + 2, &["小林", "再来"])]);
    assert_eq!(rig.fake.banner(NEW).unwrap().body, "收到 2 条新消息");
    let told = rig.fake.plugin().told().messages;
    assert!(told.iter().all(|message| message.title.is_empty()
        && message.body.is_empty()
        && message.code.is_none()));
    assert!(!rig.shown().iter().any(|text| text.contains("小林")));
    rig.fake.emit(PowerV1::unlock(), &());
    assert_eq!(rig.bodies().len(), 3);
}

#[test]
fn it_asks_whether_the_screen_is_locked_already() {
    let system = System::default();
    system.power.set_locked(true);
    let mut rig = build(system, |fake| fake);
    rig.there(&[]);
    rig.there(&[notice(1, QQ, START, &["小林", "看不见"])]);
    assert_eq!(rig.fake.banner(NEW).unwrap().title, "QQ");
}

#[test]
fn until_the_lock_is_known_the_words_stay_hidden() {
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
        fake.reply(id, &());
    }
    let mut notices = Vec::new();
    let mut arrive = |fake: &mut fuyu_plugin::fake::Fake<messages::MessagesPlugin>, id| {
        let told = fuyu_system_integration::notify::Notices {
            access: fuyu_system_integration::notify::Access::Allowed,
            notices: notices.clone(),
        };
        fake.emit(fuyu_system_integration::notify::NotifyV1::others(), &told);
        notices.push(notice(id, QQ, START, &["小林", "先别给人看"]));
    };
    arrive(&mut fake, 1);
    arrive(&mut fake, 2);
    assert_eq!(fake.banner(NEW).unwrap().title, "QQ");
    assert!(fake.plugin().told().messages[0].body.is_empty());
    let asked = fake
        .calls()
        .iter()
        .find(|call| call.service == "power/v1")
        .expect("the lock")
        .id;
    fake.reply(asked, &serde_json::json!({ "locked": false }));
    arrive(&mut fake, 3);
    assert!(fake.banner(NEW).unwrap().title.contains("小林"));
}

#[test]
fn the_bar_counts_only_when_asked_to() {
    let mut rig = quiet_rig();
    rig.there(&[
        notice(1, QQ, START, &["小林", "一"]),
        notice(2, QQ, START, &["小林", "二"]),
    ]);
    assert!(
        rig.fake.trail(UNREAD).is_none(),
        "off by default, as before"
    );
    rig.set("showInBar", true);
    let trail = rig.fake.trail(UNREAD).unwrap();
    assert_eq!(
        (trail.text.as_str(), trail.name.as_str()),
        ("2", "2 条未读消息")
    );
    rig.act(&Act::See(None));
    assert!(rig.fake.trail(UNREAD).is_none());
    rig.flash("Weixin.exe");
    assert_eq!(rig.fake.trail(UNREAD).unwrap().text, "新");
}

fn due(rig: &mut Rig) {
    let at = i64::try_from(rig.fake.now()).unwrap();
    let due = Due { id: "later".into(), seq: 1, due_ms: at, fired_ms: at, missed: false };
    rig.fake.emit(TimerV1::due(), &due);
}

#[test]
fn a_banner_put_off_comes_back_after_five_minutes_unless_it_was_seen() {
    let mut rig = quiet_rig();
    let mut all = vec![notice(1, QQ, START, &["小林", "一"])];
    rig.there(&all);
    let first = rig.ids()[0].clone();
    rig.act(&Act::Later("qq".into(), first.clone()));
    assert!(rig.fake.banner(NEW).is_none());
    assert_eq!(rig.system.timer.set_for("later"), Some(300_000));
    assert_eq!(rig.source("qq").unread, 1, "putting off is not reading");

    rig.fake.pass(100_000);
    due(&mut rig);
    assert!(rig.fake.banner(NEW).is_none(), "too early");
    rig.fake.pass(200_000);
    due(&mut rig);
    assert_eq!(rig.fake.banner(NEW).unwrap().body, "一");

    rig.act(&Act::Later("qq".into(), first.clone()));
    all.push(notice(2, QQ, START + 1, &["阿远", "二"]));
    rig.there(&all);
    assert_eq!(rig.fake.banner(NEW).unwrap().body, "二");
    rig.act(&Act::SeeThread("qq".into(), first));
    rig.fake.close_banner(NEW, Closed::Expired);
    rig.fake.pass(300_000);
    due(&mut rig);
    assert!(rig.fake.banner(NEW).is_none(), "it was read in the meantime");
}

#[test]
fn a_banner_that_comes_back_on_a_locked_screen_hides_the_words() {
    let mut rig = quiet_rig();
    rig.there(&[notice(1, QQ, START, &["小林", "看得见"])]);
    let id = rig.ids()[0].clone();
    rig.act(&Act::Later("qq".into(), id));
    rig.fake.emit(PowerV1::lock(), &());
    rig.fake.pass(300_000);
    due(&mut rig);
    let banner = rig.fake.banner(NEW).unwrap();
    assert_eq!((banner.title.as_str(), banner.body.as_str(), banner.buttons.len()), ("QQ", "收到 1 条新消息", 0));
}
