mod support;

use actions::{Trigger, next_run, parse_cron};
use support::{COPY, Desk, ID, page};

const HOUR: i64 = 3_600_000;

fn scheduled() -> Desk {
    let mut desk = Desk::new();
    desk.click("新建");
    desk.fake.type_into(&page(), "draft-new", &COPY.replace(ID, "local/bbbbbbbb"));
    desk.click("保存");
    desk.fake.submit(&page(), "schedule-local/bbbbbbbb-once", "2027-01-16 09:00");
    desk
}

#[test]
fn a_schedule_of_an_action_written_here_runs_on_time_and_turns_off() {
    let mut desk = scheduled();
    assert!(desk.texts().contains("下次 2027-01-16 09:00"), "{}", desk.texts());
    desk.fake.pass(17 * HOUR as u64 + 10_000);
    desk.ring();
    assert_eq!(desk.clipboard().as_deref(), Some("ran"));
    let texts = desk.texts();
    assert!(texts.contains("成功") && texts.contains("开启"), "{texts}");
}

#[test]
fn a_one_time_schedule_that_was_missed_does_not_run() {
    let mut desk = scheduled();
    desk.fake.pass(48 * HOUR as u64);
    desk.ring();
    assert!(desk.clipboard().is_none());
    assert!(desk.texts().contains("已错过，没有运行"), "{}", desk.texts());
}

#[test]
fn a_deleted_schedule_does_not_run() {
    let mut desk = scheduled();
    desk.click("删除定时");
    desk.click("删除定时");
    desk.fake.pass(17 * HOUR as u64 + 10_000);
    desk.ring();
    assert!(desk.clipboard().is_none());
}

#[test]
fn a_schedule_the_user_turned_off_stays_off() {
    let mut desk = scheduled();
    desk.click("关闭");
    desk.fake.pass(17 * HOUR as u64 + 10_000);
    desk.ring();
    assert!(desk.clipboard().is_none());
    assert!(desk.texts().contains("开启"));
    desk.fake.pass(HOUR as u64);
    desk.click("开启");
    assert!(desk.texts().contains("这个时间已经过了") && desk.texts().contains("已错过"), "{}", desk.texts());
}

#[test]
fn a_time_that_has_passed_is_refused() {
    let mut desk = scheduled();
    desk.fake.submit(&page(), "schedule-local/bbbbbbbb-once", "2020-01-01 09:00");
    assert!(desk.texts().contains("这个时间已经过了"), "{}", desk.texts());
}

#[test]
fn the_next_time_follows_the_local_clock() {
    let now = 1_800_000_000_000;
    let at_nine = Trigger::Daily { hour: 9, minute: 0, weekdays: Vec::new() };
    assert_eq!(next_run(&at_nine, now, 480), Some(now + 17 * HOUR));
    assert_eq!(next_run(&at_nine, now, 0), Some(now + HOUR));
    let monday = Trigger::Daily { hour: 9, minute: 0, weekdays: vec![1] };
    assert_eq!(next_run(&monday, now, 0), Some(now + 3 * 24 * HOUR + HOUR));
    let cron = Trigger::Cron { expr: "30 9 * * 1".into() };
    assert_eq!(next_run(&cron, now, 0), Some(now + 3 * 24 * HOUR + HOUR + HOUR / 2));
    let every = Trigger::Interval { every_minutes: 90, anchor_at: Some(now) };
    assert_eq!(next_run(&every, now + 1, 480), Some(now + 90 * 60_000));
}

#[test]
fn cron_takes_five_fields_in_range() {
    assert!(parse_cron("*/15 9-18 * * 1-5").is_some());
    for bad in ["", "* * * *", "60 * * * *", "* 24 * * *", "* * 0 * *", "* * * 13 *", "* * * * 8", "a * * * *"] {
        assert!(parse_cron(bad).is_none(), "{bad}");
    }
}

#[test]
fn a_schedule_is_read_back_as_it_was_written() {
    let written = [
        r#"{"kind":"once","runAt":5}"#,
        r#"{"kind":"interval","everyMinutes":30}"#,
        r#"{"kind":"interval","everyMinutes":30,"anchorAt":7}"#,
        r#"{"kind":"daily","hour":9,"minute":5}"#,
        r#"{"kind":"daily","hour":9,"minute":5,"weekdays":[1,5]}"#,
        r#"{"kind":"cron","expr":"0 9 * * 1"}"#,
    ];
    for one in written {
        let trigger: actions::Trigger = serde_json::from_str(one).unwrap();
        assert_eq!(serde_json::to_string(&trigger).unwrap(), one);
    }
}

#[test]
fn a_schedule_with_a_part_that_cannot_be_read_is_refused() {
    let broken = [
        r#"{"kind":"daily","hour":9,"minute":5,"weekdays":["monday"]}"#,
        r#"{"kind":"daily","hour":9,"minute":5,"weekdays":1}"#,
        r#"{"kind":"daily","hour":9}"#,
        r#"{"kind":"once","runAt":"tomorrow"}"#,
        r#"{"kind":"weekly","hour":9,"minute":5}"#,
    ];
    for one in broken {
        assert!(serde_json::from_str::<actions::Trigger>(one).is_err(), "{one}");
    }
}
