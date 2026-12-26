use fuyu_contracts_messages::{MAX_LETTERS, Post};
use fuyu_contracts_plugins::commands::CommandsV1;
use messages::{Act, NEW};
use serde_json::json;

use super::rig::{Rig, START, quiet_rig};

const MAIL: &str = "@fuyu/mail";

fn letter(id: &str, title: &str) -> Post {
    Post {
        source: "work".into(),
        name: "工作邮箱".into(),
        id: id.into(),
        title: title.into(),
        body: "正文".into(),
        ..Post::default()
    }
}

fn with_mail() -> Rig {
    let mut rig = quiet_rig();
    rig.plugins(&[MAIL]);
    rig
}

#[test]
fn messages_of_plugins_join_the_line() {
    let mut rig = with_mail();
    rig.post(MAIL, &letter("1", "周报"));
    let source = rig.source("@fuyu/mail/work");
    assert_eq!(
        (source.name.as_str(), source.unread, source.on),
        ("工作邮箱", 1, true)
    );
    assert_eq!(rig.fake.banner(NEW).unwrap().title, "工作邮箱 · 周报");
    assert_eq!(
        rig.fake.plugin().told().messages[0].at_ms,
        i64::try_from(START).unwrap()
    );
    rig.fake.close_banner(NEW, fuyu_plugin::Closed::Expired);
    rig.post(
        MAIL,
        &Post {
            body: "改过的".into(),
            quiet: true,
            ..letter("1", "周报")
        },
    );
    assert_eq!(rig.bodies(), ["改过的"]);
    assert_eq!(
        rig.source("@fuyu/mail/work").unread,
        0,
        "it was read elsewhere"
    );
}

#[test]
fn quiet_ones_are_kept_without_a_word() {
    let mut rig = with_mail();
    rig.post(
        MAIL,
        &Post {
            quiet: true,
            ..letter("1", "旧邮件")
        },
    );
    assert!(rig.fake.banner(NEW).is_none());
    assert_eq!(
        (rig.bodies().len(), rig.source("@fuyu/mail/work").unread),
        (1, 0)
    );
}

#[test]
fn opening_one_is_left_to_its_plugin() {
    let mut rig = with_mail();
    rig.post(MAIL, &letter("1", "周报"));
    rig.act(&Act::Open("@fuyu/mail/work".into(), "1".into()));
    assert_eq!(
        (rig.bodies().len(), rig.source("@fuyu/mail/work").unread),
        (1, 0)
    );
    assert!(rig.system.shell.opened().is_empty() && rig.system.apps.launched().is_empty());
}

#[test]
fn a_plugin_that_goes_takes_its_sources_along() {
    let mut rig = with_mail();
    rig.post(MAIL, &letter("1", "周报"));
    rig.fake.emit(CommandsV1::changed(), &());
    assert_eq!(rig.bodies().len(), 1);
    rig.plugins(&["@fuyu/other"]);
    rig.fake.emit(CommandsV1::changed(), &());
    assert!(rig.bodies().is_empty());
    assert_eq!(
        rig.source("@fuyu/mail/work"),
        fuyu_contracts_messages::Source::default()
    );
}

#[test]
fn bad_posts_are_refused_and_long_ones_cut() {
    let mut rig = with_mail();
    rig.post(
        MAIL,
        &Post {
            source: "Work".into(),
            ..letter("1", "a")
        },
    );
    rig.post(
        MAIL,
        &Post {
            source: "a/b".into(),
            ..letter("1", "a")
        },
    );
    rig.post(
        MAIL,
        &Post {
            source: "x".repeat(64),
            ..letter("1", "a")
        },
    );
    rig.post(MAIL, &letter("", "a"));
    assert!(rig.ids().is_empty());
    rig.post(
        MAIL,
        &Post {
            body: "长".repeat(MAX_LETTERS + 5),
            ..letter("1", "a")
        },
    );
    assert_eq!(rig.bodies()[0].chars().count(), MAX_LETTERS);
    for number in 0..40 {
        rig.post(
            MAIL,
            &Post {
                source: format!("box-{number}"),
                ..letter("1", "a")
            },
        );
    }
    assert_eq!(
        rig.fake
            .plugin()
            .sources()
            .iter()
            .filter(|source| source.id.starts_with(MAIL))
            .count(),
        16
    );
}

#[test]
fn others_can_mark_and_clear() {
    let mut rig = with_mail();
    rig.post(MAIL, &letter("1", "一"));
    rig.post(
        MAIL,
        &Post {
            source: "home".into(),
            ..letter("1", "二")
        },
    );
    rig.call("@fuyu/x", "seen", &json!({ "source": "@fuyu/mail/work" }));
    assert_eq!(
        (
            rig.source("@fuyu/mail/work").unread,
            rig.source("@fuyu/mail/home").unread
        ),
        (0, 1)
    );
    rig.call("@fuyu/x", "clear", &json!({ "source": "@fuyu/mail/work" }));
    assert_eq!(rig.ids().len(), 1);
    rig.call("@fuyu/x", "clear", &json!({}));
    assert!(rig.ids().is_empty());
}

#[test]
fn a_message_that_was_read_stays_read_when_it_changes() {
    let mut rig = with_mail();
    rig.post(MAIL, &letter("1", "周报"));
    rig.act(&Act::See(None));
    rig.post(MAIL, &letter("1", "周报（改）"));
    assert_eq!(rig.source("@fuyu/mail/work").unread, 0);
    assert!(rig.fake.banner(NEW).is_none());
}
