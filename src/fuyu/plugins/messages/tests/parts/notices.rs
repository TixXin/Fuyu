use fuyu_system_integration::notify::{Access, Notices, NotifyV1};
use messages::NEW;

use super::rig::{
    DISCORD, QQ, START, System, build, has_run_before, holds_a_timer, notice, quiet_rig, rig,
};

#[test]
fn what_is_there_at_the_start_is_not_news() {
    let mut rig = rig();
    rig.there(&[notice(1, QQ, START - 5_000, &["小林", "昨天的事"])]);
    assert!(rig.fake.banner(NEW).is_none());
    assert!(rig.bodies().is_empty());
    rig.there(&[
        notice(1, QQ, START - 5_000, &["小林", "昨天的事"]),
        notice(2, QQ, START, &["小林", "奶茶到了", "下楼拿"]),
    ]);
    assert_eq!(rig.bodies(), ["奶茶到了\n下楼拿"]);
    assert_eq!(rig.fake.banner(NEW).unwrap().title, "QQ · 小林");
    assert_eq!(rig.source("qq").unread, 1);
}

#[test]
fn nothing_is_told_twice() {
    let mut rig = quiet_rig();
    let one = notice(1, QQ, START, &["小林", "在吗"]);
    rig.there(std::slice::from_ref(&one));
    rig.fake.close_banner(NEW, fuyu_plugin::Closed::Expired);
    rig.there(&[
        one.clone(),
        notice(9, "com.example.other", START, &["别人", "不归这里管"]),
    ]);
    rig.there(&[one]);
    assert_eq!(rig.bodies(), ["在吗"]);
    rig.there(&[notice(1, QQ, START + 50, &["小林", "号码又用了一次"])]);
    assert_eq!(
        rig.bodies(),
        ["号码又用了一次"],
        "the notification was replaced"
    );
    rig.there(&[notice(1, QQ, START + 50, &["小林", "只改了字"])]);
    assert_eq!(rig.bodies(), ["只改了字"]);
    assert_eq!(rig.source("qq").unread, 1);
}

#[test]
fn a_rest_or_a_crash_neither_repeats_nor_loses_a_message() {
    let mut rig = quiet_rig();
    assert!(holds_a_timer(&rig.system.timer));
    let old = notice(1, QQ, START, &["小林", "一"]);
    rig.there(std::slice::from_ref(&old));
    let mut rig = rig.again();
    rig.there(&[
        old.clone(),
        notice(2, QQ, START + 1, &["小林", "歇着时来的"]),
    ]);
    assert_eq!(
        rig.bodies(),
        ["歇着时来的"],
        "the old one is known, the other is news"
    );
    assert!(rig.fake.banner(NEW).is_some());
}

#[test]
fn an_empty_look_is_remembered_over_a_rest() {
    let mut rig = quiet_rig().again();
    rig.there(&[notice(1, QQ, START, &["小林", "第一条"])]);
    assert_eq!(rig.bodies(), ["第一条"]);
}

#[test]
fn when_fuyu_itself_started_again_all_of_it_is_old() {
    let mut rig = quiet_rig();
    rig.there(&[notice(1, QQ, START, &["小林", "一"])]);
    let mut rig = rig.after_a_restart();
    rig.there(&[
        notice(1, QQ, START, &["小林", "一"]),
        notice(2, QQ, START + 1, &["小林", "关着时来的"]),
    ]);
    assert!(rig.bodies().is_empty());
    assert!(rig.fake.banner(NEW).is_none());
}

#[test]
fn a_state_from_nowhere_with_marks_missing_starts_over() {
    let system = System::default();
    has_run_before(&system.timer);
    let mut rig = build(system, |fake| fake.state(serde_json::json!({})));
    rig.there(&[notice(1, QQ, START, &["小林", "一"])]);
    assert!(rig.bodies().is_empty(), "never stored is not stored empty");
}

#[test]
fn nothing_of_a_message_is_saved() {
    let mut rig = quiet_rig();
    rig.there(&[notice(7, QQ, START, &["小林的群", "验证码 481920"])]);
    let saved = rig.fake.stop().to_string();
    assert!(saved.contains(&format!("[7,{START}]")), "{saved}");
    for words in ["小林", "481920", "验证码"] {
        assert!(!saved.contains(words), "{saved}");
    }
}

#[test]
fn a_source_just_turned_on_starts_with_what_is_there() {
    let mut rig = quiet_rig();
    let old = notice(3, DISCORD, START - 9_000, &["阿远", "旧的"]);
    rig.there(std::slice::from_ref(&old));
    assert!(rig.bodies().is_empty(), "it is off");
    rig.set("discord", true);
    rig.there(std::slice::from_ref(&old));
    assert!(rig.bodies().is_empty());
    rig.there(&[old, notice(4, DISCORD, START, &["阿远", "新的"])]);
    assert_eq!(rig.bodies(), ["新的"]);
}

#[test]
fn a_source_turned_off_takes_its_messages_along() {
    let mut rig = quiet_rig();
    rig.there(&[notice(1, QQ, START, &["小林", "在吗"])]);
    rig.set("qq", false);
    assert!(rig.bodies().is_empty());
    assert_eq!((rig.source("qq").on, rig.source("qq").unread), (false, 0));
    assert!(rig.fake.banner(NEW).is_none());
    rig.set("qq", true);
    rig.there(&[notice(1, QQ, START, &["小林", "在吗"])]);
    assert!(rig.bodies().is_empty(), "it starts over");
}

#[test]
fn the_repair_test_of_qq_is_not_a_message() {
    let mut rig = quiet_rig();
    let test = [
        "Fuyu QQ notification diagnostic",
        "Local channel test; this is not a chat message.",
    ];
    rig.there(&[notice(1, QQ, START, &test)]);
    assert!(rig.bodies().is_empty());
}

#[test]
fn losing_the_permission_starts_over_when_it_is_back() {
    let mut rig = quiet_rig();
    rig.set("discord", true);
    rig.there(&[]);
    rig.there(&[
        notice(1, QQ, START, &["小林", "一"]),
        notice(2, DISCORD, START, &["阿远", "二"]),
    ]);
    rig.fake.emit(
        NotifyV1::others(),
        &Notices {
            access: Access::Denied,
            notices: Vec::new(),
        },
    );
    assert_eq!(rig.bodies(), ["二"], "the list of QQ goes, the others stay");
    rig.there(&[
        notice(1, QQ, START, &["小林", "一"]),
        notice(3, QQ, START + 1, &["小林", "三"]),
    ]);
    assert_eq!(rig.bodies(), ["二"]);
}
