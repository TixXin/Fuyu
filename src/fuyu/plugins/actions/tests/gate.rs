mod support;

use fuyu_plugin::api::{Point, Surface};
use support::{COPY, Desk, ID, Services, action, page};

const FIRST: &str = "第一次运行前请看一眼它会做什么";
const CHANGED: &str = "步骤和上次确认时不一样了";
const EVERY: &str = "它会在你的电脑上做事，每次运行前确认";

fn imported() -> Desk {
    let mut desk = Desk::new();
    desk.import(COPY);
    desk
}

#[test]
fn an_imported_action_needs_one_click_even_without_any_risk() {
    let mut desk = imported();
    assert!(!desk.ran(), "importing ran it");
    desk.click("运行");
    assert!(!desk.ran(), "the first press ran it unconfirmed");
    assert!(desk.texts().contains(FIRST));
    desk.click("运行");
    assert_eq!(desk.clipboard().as_deref(), Some("ran"));
    desk.open(ID);
    desk.click("运行");
    assert!(!desk.texts().contains(FIRST), "asked again though nothing changed");
}

#[test]
fn searching_never_runs_an_unconfirmed_action() {
    let mut desk = imported();
    desk.picked(ID, "");
    assert!(!desk.ran());
    assert!(desk.texts().contains(FIRST));
    let ran = desk.services.search.ran();
    assert_eq!(ran.last().map(|ran| ran.page.as_str()), Some("main"));
}

#[test]
fn a_hotkey_is_not_claimed_and_never_runs_an_unconfirmed_action() {
    let mut desk = imported();
    assert!(desk.services.hotkeys.held().is_empty());
    desk.press(ID);
    assert!(!desk.ran());
    assert_eq!(desk.services.island.asked(), [Some("main".to_owned())]);
    desk.click("运行");
    assert_eq!(desk.services.hotkeys.held().len(), 1, "claimed once it is confirmed");
}

#[test]
fn a_schedule_never_runs_an_unconfirmed_action() {
    let mut desk = imported();
    desk.fake.submit(&page(), &format!("schedule-{ID}-once"), "2027-01-16 09:00");
    desk.click("现在运行");
    assert!(!desk.ran());
    assert_eq!(desk.fake.banner("result").map(|banner| banner.body), Some("需要先确认，定时运行没有执行".to_owned()));
    desk.fake.pass(24 * 3_600_000);
    desk.ring();
    assert!(!desk.ran());
}

#[test]
fn importing_again_forgets_the_confirmation() {
    let mut desk = imported();
    desk.click("运行");
    desk.click("运行");
    desk.forget_clipboard();
    desk.import(COPY);
    desk.click("运行");
    assert!(desk.clipboard().is_none());
    assert!(desk.texts().contains(FIRST));
}

#[test]
fn a_confirmation_covers_only_the_steps_that_were_shown() {
    let mut desk = imported();
    desk.click("运行");
    desk.click("运行");
    desk.forget_clipboard();
    desk.open(ID);
    desk.click("编辑");
    desk.fake.type_into(&page(), &format!("draft-{ID}"), &COPY.replace("\"ran\"", "\"other\""));
    desk.click("保存");
    desk.click("运行");
    assert!(desk.clipboard().is_none());
    assert!(desk.texts().contains(CHANGED), "an edited import asks again");
}

#[test]
fn what_is_written_here_runs_at_once_when_it_is_harmless() {
    let mut desk = Desk::new();
    desk.click("新建");
    desk.click("保存");
    desk.click("运行");
    desk.fake.type_into(&page(), "input-1", "abc");
    desk.click("运行");
    assert!(desk.texts().contains("ABC"));
    assert!(!desk.texts().contains(FIRST));
}

#[test]
fn something_that_runs_programs_asks_every_time_unless_told_not_to() {
    let mut desk = Desk::new();
    desk.services.process.set_output("cmd", fuyu_system_machine::process::Output { code: Some(0), ..Default::default() });
    desk.services.process.set_output("git", fuyu_system_machine::process::Output { code: Some(0), ..Default::default() });
    desk.import(&action(ID, r#""accepts":{"input":"none"},"steps":[{"type":"run","program":"git","args":["status"]}]"#));
    desk.click("运行");
    assert!(desk.services.process.runs().is_empty());
    assert!(desk.texts().contains("git status"));
    desk.click("运行");
    assert_eq!(desk.services.process.runs().iter().filter(|run| run.program == "git").count(), 1);
    desk.open(ID);
    desk.click("运行");
    assert!(desk.texts().contains(EVERY));
    desk.click("以后都直接运行");
    desk.open(ID);
    desk.click("运行");
    assert_eq!(desk.services.process.runs().iter().filter(|run| run.program == "git").count(), 3);
}

#[test]
fn the_widget_never_runs_an_unconfirmed_action() {
    let mut desk = imported();
    desk.click("放到面板组件");
    let widget = Surface::new(Point::Widget, "picked");
    desk.fake.click(&widget, "试验");
    assert!(!desk.ran());
    assert_eq!(desk.services.island.asked(), [Some("main".to_owned())]);
    assert!(desk.texts().contains(FIRST));
    desk.click("运行");
    desk.forget_clipboard();
    desk.fake.click(&widget, "试验");
    assert_eq!(desk.clipboard().as_deref(), Some("ran"));
}

#[test]
fn a_cancelled_question_runs_nothing() {
    let mut desk = imported();
    desk.click("运行");
    desk.click("取消");
    assert!(!desk.ran());
    desk.picked(ID, "");
    assert!(!desk.ran());
}

#[test]
fn the_shortcut_of_an_action_is_written_the_way_the_system_writes_it() {
    for (on_mac, written) in [(false, "快捷键 Ctrl+Alt+K"), (true, "快捷键 ⌃⌥K")] {
        let mut desk = Desk::with(Services { on_mac, ..Services::default() }, None);
        desk.import(COPY);
        desk.open(ID);
        assert!(desk.texts().contains(written), "{}", desk.texts());
    }
}
