mod support;

use support::{Desk, Services, page};

const BASE: &str = "C:/old/plugins-v3/data/actions";
const ONE: &str = "local/dddddddd";
const TWO: &str = "local/eeeeeeee";

fn old_action(id: &str, title: &str, text: &str) -> String {
    format!(r#"{{"format":1,"id":"{id}","title":"{title}","accepts":{{"input":"none"}},"surfaces":["hotkey","search"],"keybinding":"Ctrl+Alt+J","steps":[{{"type":"copy","text":"{text}"}}]}}"#)
}

fn old_data() -> Services {
    let services = Services::default();
    services.legacy.set_home("C:/old");
    services.files.put(&format!("{BASE}/actions/local_dddddddd.fuyu-action.json"), old_action(ONE, "旧一", "one"));
    services.files.put(&format!("{BASE}/actions/local_eeeeeeee.fuyu-action.json"), format!("\u{feff}{}", old_action(TWO, "旧二", "two")));
    services.files.put(&format!("{BASE}/actions/broken.fuyu-action.json"), "{ not json");
    services.files.put(&format!("{BASE}/state.json"), format!(r#"{{"disabled":{{"{TWO}":true}},"params":{{}}}}"#));
    services.files.put(
        &format!("{BASE}/schedules.json"),
        format!(r#"{{"schedules":[{{"id":"sch_1","actionId":"{ONE}","enabled":true,"trigger":{{"kind":"interval","everyMinutes":60,"anchorAt":1800000000000}},"catchUpMissed":false,"notifyOnFailure":true,"input":"","createdAt":1,"updatedAt":1}}],"lastTickAt":1800000000000}}"#),
    );
    services
}

#[test]
fn old_actions_come_over_and_none_of_them_runs_unconfirmed() {
    let mut desk = Desk::with(old_data(), None);
    let texts = desk.texts();
    assert!(texts.contains("旧一") && texts.contains("旧二") && texts.contains("broken.fuyu-action.json"), "{texts}");
    assert!(texts.contains("待确认") && texts.contains("已停用"), "{texts}");
    assert!(desk.services.hotkeys.held().is_empty());

    desk.press(ONE);
    desk.picked(ONE, "");
    desk.fake.pass(3_600_000);
    desk.ring();
    assert!(desk.clipboard().is_none(), "an old action ran without a click");
    assert_eq!(desk.fake.banner("result").map(|banner| banner.body), Some("需要先确认，定时运行没有执行".to_owned()));

    desk.open(ONE);
    desk.click("运行");
    desk.click("运行");
    assert_eq!(desk.clipboard().as_deref(), Some("one"));
    assert_eq!(desk.services.hotkeys.held().len(), 1);
}

#[test]
fn old_data_is_read_once() {
    let mut desk = Desk::with(old_data(), None);
    desk.open(ONE);
    desk.click("删除");
    desk.click("删除");
    let state = desk.fake.saved().cloned();
    let mut again = Desk::with(old_data(), state);
    assert!(!again.fake.texts(&page()).iter().any(|text| text == "旧一"));
}

#[test]
fn a_secret_that_cannot_be_moved_does_not_hold_the_actions_back() {
    let services = old_data();
    services.legacy.set_refusing(true);
    let mut desk = Desk::with(services, None);
    assert!(desk.texts().contains("旧一"));
    let state = desk.fake.saved().cloned();

    let refused = old_data();
    refused.legacy.set_refusing(true);
    let still = Desk::with(refused, state);
    assert_eq!(still.services.legacy.asked(), 1);
    let state = still.fake.saved().cloned();

    let moved = Desk::with(old_data(), state);
    assert_eq!(moved.services.legacy.asked(), 1);
    let state = moved.fake.saved().cloned();
    let after = Desk::with(old_data(), state);
    assert_eq!(after.services.legacy.asked(), 0);
}

#[test]
fn it_says_that_secrets_are_missing_and_gives_up_after_three_more_tries() {
    let refusing = || {
        let services = old_data();
        services.legacy.set_refusing(true);
        services
    };
    let mut desk = Desk::with(refusing(), None);
    assert!(desk.texts().contains("旧动作存的密钥没有全搬过来"));
    for asked in [1, 1, 1, 0, 0] {
        let state = desk.fake.saved().cloned();
        desk = Desk::with(refusing(), state);
        assert_eq!(desk.services.legacy.asked(), asked);
        assert!(!desk.texts().contains("旧动作存的密钥"));
    }
}
