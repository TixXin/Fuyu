use super::{named_title, Click, Cover, MessageNotice, SentNotices, ID_PREFIX};
use crate::{locale::Locale, outlet::Passing};

const PLUGIN: &str = "@fuyu/pomodoro";
const OPEN: Cover = Cover { locked: false, hide_content: true };

fn notice(title: &str, actions: &[&str]) -> MessageNotice {
    MessageNotice { sender: PLUGIN.into(), title: title.into(), body: "2/8".into(), actions: actions.iter().map(|action| (*action).to_owned()).collect(), brief: false }
}

#[test]
fn the_title_names_the_plugin_unless_it_already_does() {
    assert_eq!(named_title(Some("番茄钟"), "专注完成"), "番茄钟 · 专注完成");
    assert_eq!(named_title(Some("闹钟"), "闹钟 07:00"), "闹钟 07:00");
    assert_eq!(named_title(Some(" "), "Done"), "Done");
    assert_eq!(named_title(None, "Done"), "Done");
}

#[test]
fn buttons_and_the_body_of_a_toast_lead_back_to_the_plugin() {
    let mut sent = SentNotices::new();
    let toast = sent.compose(PLUGIN, Some("番茄钟"), notice("专注完成", &["开始休息", " ", "跳过", "a", "b"]), OPEN, Locale::Chinese, 0);
    assert!(toast.id.starts_with(ID_PREFIX));
    assert_eq!((toast.title.as_str(), toast.body.as_str()), ("番茄钟 · 专注完成", "2/8"));
    assert_eq!(toast.actions.iter().map(|button| button.title.as_str()).collect::<Vec<_>>(), ["开始休息", "跳过", "a"]);
    assert_eq!(sent.click(&toast.id, Some(&toast.actions[1].id)), Some(Click::Press { sender: PLUGIN.into(), action: "跳过".into() }));
    assert_eq!(sent.click(&toast.id, None), Some(Click::OpenPage { plugin_id: PLUGIN.into() }));
    assert_eq!(sent.click(&toast.id, Some("choice-9")), None);
    assert_eq!(sent.click("notice:gone", None), None);
}

#[test]
fn a_locked_screen_gets_no_buttons_and_no_content_when_the_user_hides_it() {
    let mut sent = SentNotices::new();
    let shown = sent.compose(PLUGIN, Some("Pomodoro"), notice("Focus done", &["Allow"]), Cover { locked: true, hide_content: false }, Locale::English, 0);
    assert_eq!((shown.title.as_str(), shown.body.as_str(), shown.actions.len()), ("Pomodoro · Focus done", "2/8", 0));
    let hidden = sent.compose(PLUGIN, Some("Pomodoro"), notice("Focus done", &["Allow"]), Cover { locked: true, hide_content: true }, Locale::English, 0);
    assert_eq!((hidden.title.as_str(), hidden.body.as_str(), hidden.actions.len()), ("Pomodoro", "1 new notice", 0));
    let nameless = sent.compose(PLUGIN, None, notice("Focus done", &[]), Cover { locked: true, hide_content: true }, Locale::Chinese, 0);
    assert_eq!((nameless.title.as_str(), nameless.body.as_str()), ("插件提醒", "有一条新提醒"));
}

#[test]
fn different_notices_stack_while_a_repeat_replaces_itself() {
    let mut sent = SentNotices::new();
    let mut id = |title: &str| sent.compose(PLUGIN, None, notice(title, &[]), OPEN, Locale::Chinese, 0).id;
    let (one, two, again) = (id("one"), id("two"), id("one"));
    assert_ne!(one, two);
    assert_eq!(one, again);
}

#[test]
fn a_brief_notice_only_ever_shows_on_the_island() {
    let brief = MessageNotice { brief: true, ..notice("Next song", &[]) };
    assert_eq!(brief.route(Passing::Toast), Passing::Held);
    assert_eq!(brief.route(Passing::Island), Passing::Island);
    assert_eq!(brief.route(Passing::Held), Passing::Held);
    for passing in [Passing::Toast, Passing::Island, Passing::Held] {
        assert_eq!(notice("Focus done", &[]).route(passing), passing);
    }
}

#[test]
fn a_reminder_with_the_same_words_takes_the_place_of_the_notice_just_sent() {
    let mut sent = SentNotices::new();
    let toast = sent.compose("@fuyu/alarm", Some("闹钟"), notice("起床", &[]), OPEN, Locale::Chinese, 1_000);
    assert_eq!(sent.take_twin("@fuyu/other", "闹钟 · 起床", "2/8", 2_000), None);
    assert_eq!(sent.take_twin("@fuyu/alarm", "闹钟 · 起床", "later", 2_000), None);
    assert_eq!(sent.take_twin("@fuyu/alarm", "闹钟 · 起床", "2/8", 60_000), None);
    assert_eq!(sent.take_twin("@fuyu/alarm", "闹钟 · 起床", "2/8", 2_000), Some(toast.id));
    assert_eq!(sent.take_twin("@fuyu/alarm", "闹钟 · 起床", "2/8", 2_000), None);
}

#[test]
fn old_notices_make_room() {
    let mut sent = SentNotices::new();
    let first = sent.compose(PLUGIN, None, notice("0", &[]), OPEN, Locale::Chinese, 0);
    for index in 1..=super::KEPT {
        sent.compose(PLUGIN, None, notice(&index.to_string(), &[]), OPEN, Locale::Chinese, 0);
    }
    assert_eq!(sent.click(&first.id, None), None);
    assert_eq!(sent.kept.len(), super::KEPT);
}
