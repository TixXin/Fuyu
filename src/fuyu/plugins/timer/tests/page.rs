use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fuyu_plugin::fake::{Fake, LOCALES, assert_texts};
use fuyu_plugin::view::{Clock, Level};
use fuyu_plugin::{Node, Plugin, Point, Surface, parse_texts};
use fuyu_system_base::timer::{Acted, Due, FakeTimer, Now, TimerV1};
use serde_json::{Value, json};
use timer::{NEW_INPUT, Timers};

const CARGO: &str = include_str!("../Cargo.toml");
const NOW: u64 = 1_800_000_000_000;

fn page() -> Surface {
    Surface::page("main")
}

fn start() -> Fake<Timers> {
    Fake::<Timers>::new().manifest(CARGO).at(NOW).start()
}

fn asked(fake: &Fake<Timers>, method: &str) -> Vec<Value> {
    fake.calls().iter().filter(|call| call.method == method).map(|call| call.body.clone()).collect()
}

fn answer_the_clock(fake: &mut Fake<Timers>) {
    let asked = fake.calls().iter().find(|call| call.method == "now").expect("the clock was asked").id;
    fake.reply(asked, &Now { unix_ms: 0, utc_offset_minutes: 0 });
}

fn due(id: &str) -> Due {
    Due { id: id.into(), seq: 1, due_ms: 0, fired_ms: 0, missed: false }
}

#[test]
fn a_typed_length_starts_a_countdown_that_the_host_will_ring() {
    assert_texts(Timers::TEXT);
    let mut fake = start();
    fake.submit(&page(), NEW_INPUT, "1:30");
    let set = &asked(&fake, "after")[0];
    assert_eq!((&set["id"], &set["millis"]), (&json!("t1"), &json!(90_000)));
    assert_eq!(set["notice"]["title"], "01:30 的计时到了");
    assert_eq!(set["notice"]["sound"], "complete");
    assert_eq!(fake.take_edits().len(), 1);
    assert_eq!(fake.trail("timer").unwrap().time, Some(Clock::Countdown(NOW + 90_000)));
    assert!(fake.texts(&page()).contains(&"倒计时 · 01:30".to_owned()));

    fake.submit(&page(), NEW_INPUT, "soon");
    assert!(fake.texts(&page()).iter().any(|line| line.starts_with("看不懂")));
    assert!(fake.take_edits().is_empty());
}

#[test]
fn pausing_takes_the_alarm_back_and_resuming_sets_what_is_left() {
    let mut fake = start();
    fake.click(&page(), "1 分钟");
    fake.pass(10_000);
    fake.click(&page(), "暂停");
    assert_eq!(asked(&fake, "cancel"), [json!({"id": "t1"})]);
    assert_eq!(fake.trail("timer"), None);
    fake.pass(600_000);
    fake.click(&page(), "继续");
    assert_eq!(asked(&fake, "after").last().unwrap()["millis"], 50_000);
    fake.click(&page(), "删除");
    assert!(fake.plugin().timers.is_empty());
    assert_eq!(fake.trail("timer"), None);
}

#[test]
fn a_rung_timer_waits_for_an_answer_from_the_page_or_the_notice() {
    let mut fake = start();
    fake.click(&page(), "1 分钟");
    fake.click(&page(), "3 分钟");
    fake.pass(60_000);
    assert_eq!(fake.emit(TimerV1::due(), &due("t1")), 1);
    assert_eq!(fake.trail("timer").unwrap().level, Level::Urgent);
    fake.click(&page(), "再加 5 分钟");
    assert!(!fake.plugin().timers[0].ringing);
    assert_eq!(asked(&fake, "after").last().unwrap()["millis"], 300_000);

    fake.emit(TimerV1::due(), &due("t2"));
    fake.emit(TimerV1::acted(), &Acted { id: "t2".into(), action: "dismiss".into() });
    assert_eq!(fake.plugin().timers.len(), 1);
    fake.emit(TimerV1::due(), &due("t2"));
    assert_eq!(fake.plugin().timers.len(), 1);
}

#[test]
fn after_a_restart_the_running_ones_are_set_again_and_the_missed_ones_wait() {
    let mut first = start();
    first.click(&page(), "1 分钟");
    first.click(&page(), "10 分钟");
    first.click(&page(), "开秒表");
    let state = first.stop();

    let mut again = Fake::<Timers>::new().manifest(CARGO).state(state).at(NOW + 120_000).start();
    assert!(asked(&again, "ensure").is_empty());
    answer_the_clock(&mut again);
    assert!(asked(&again, "after").is_empty());
    let set = asked(&again, "ensure");
    assert_eq!(set.len(), 1);
    assert_eq!((&set[0]["id"], &set[0]["millis"]), (&json!("t2"), &json!(480_000)));
    assert!(again.plugin().timers[0].ringing);
    assert_eq!(again.plugin().recents, [10, 1]);
    assert!(again.texts(&page()).contains(&"再加 5 分钟".to_owned()));
}

#[test]
fn a_countdown_that_ends_before_the_host_answers_is_not_set_again() {
    let mut first = start();
    first.click(&page(), "1 分钟");
    let state = first.stop();

    let mut again = Fake::<Timers>::new().manifest(CARGO).state(state).at(NOW + 59_000).start();
    again.pass(2_000);
    answer_the_clock(&mut again);
    assert!(asked(&again, "ensure").is_empty() && asked(&again, "after").is_empty());
    assert!(again.plugin().timers[0].ringing);
    assert_eq!(again.trail("timer").unwrap().level, Level::Urgent);
}

#[test]
fn twelve_at_once_is_the_limit_and_sound_can_be_off() {
    let mut fake = Fake::<Timers>::new().manifest(CARGO).setting("sound", false).locale("en").start();
    for _ in 0..13 {
        fake.click(&page(), "1 min");
    }
    assert_eq!(fake.plugin().timers.len(), 12);
    assert_eq!(asked(&fake, "after")[0]["notice"]["sound"], Value::Null);
    assert!(fake.texts(&page()).iter().any(|line| line.starts_with("At most")));
}

#[test]
fn plugin_only_uses_timer_service_and_declared_points_and_rearms_after_host_release() {
    let mut fake = start();
    fake.click(&page(), "10 分钟");
    fake.click(&page(), "开秒表");
    fake.command("open");
    fake.submit(&page(), NEW_INPUT, "soon");
    fake.change_settings(BTreeMap::from([("sound".to_owned(), json!(false))]));
    assert!(fake.calls().iter().all(|call| call.service == "timer/v1"));
    assert!(fake.trail("timer").is_some() && fake.banner("done").is_none());

    let state = fake.stop();
    assert!(asked(&fake, "cancel").is_empty());
    assert!(fake.trail("timer").is_some());
    assert!(state.get("problem").is_none() && state.get("on_bar").is_none());

    let timer = Arc::new(FakeTimer::default());
    let reopened = Fake::<Timers>::new()
        .manifest(CARGO)
        .state(state)
        .at(NOW + 120_000)
        .serve::<TimerV1>(timer.clone())
        .start();
    assert_eq!(timer.set_ids(), ["t1"]);
    assert_eq!(reopened.trail("timer").unwrap().time, Some(Clock::Countdown(NOW + 600_000)));
}

#[test]
fn withdrawing_all_timers_cancels_alarms_and_hides_the_bar() {
    let timer = Arc::new(FakeTimer::default());
    let mut fake = Fake::<Timers>::new().manifest(CARGO).at(NOW).serve::<TimerV1>(timer.clone()).start();
    fake.click(&page(), "1 分钟");
    fake.click(&page(), "开秒表");
    assert_eq!(timer.set_ids(), ["t1"]);
    assert_eq!(fake.trail("timer").unwrap().time, Some(Clock::Countdown(NOW + 60_000)));

    fake.click(&page(), "删除");
    assert!(timer.set_ids().is_empty());
    assert_eq!(fake.trail("timer").unwrap().time, Some(Clock::Elapsed(NOW)));

    fake.click(&page(), "暂停");
    assert_eq!(fake.trail("timer"), None);
    fake.click(&page(), "继续");
    assert!(fake.trail("timer").is_some());
    fake.click(&page(), "删除");
    assert_eq!(fake.trail("timer"), None);
    assert!(timer.set_ids().is_empty() && fake.plugin().timers.is_empty());

    fake.click(&page(), "1 分钟");
    fake.emit(TimerV1::due(), &due("t3"));
    fake.emit(TimerV1::acted(), &Acted { id: "t3".into(), action: "extend".into() });
    assert_eq!(timer.set_ids(), ["t3"]);
    assert_eq!(timer.set_for("t3"), Some(300_000));
    fake.emit(TimerV1::acted(), &Acted { id: "t3".into(), action: "dismiss".into() });
    assert!(timer.set_ids().is_empty());
    assert_eq!(fake.trail("timer"), None);
}

fn placeholders(text: &str) -> BTreeSet<&str> {
    let mut found = BTreeSet::new();
    let mut rest = text;
    while let Some((_, after)) = rest.split_once('{') {
        let (name, tail) = after.split_once('}').unwrap_or_else(|| panic!("unclosed placeholder in {text}"));
        assert!(!name.is_empty(), "empty placeholder in {text}");
        found.insert(name);
        rest = tail;
    }
    found
}

fn quoted_after<'a>(line: &'a str, marker: &str) -> Option<&'a str> {
    let (_, after) = line.split_once(marker)?;
    let (value, _) = after.split_once('"')?;
    Some(value)
}

#[test]
fn both_languages_have_the_same_keys_placeholders_and_manifest_titles() {
    assert_texts(Timers::TEXT);
    let zh = parse_texts(Timers::TEXT.zh).expect("text/zh.toml");
    let en = parse_texts(Timers::TEXT.en).expect("text/en.toml");
    for (key, zh_value) in &zh {
        let en_value = &en[key];
        assert!(!zh_value.trim().is_empty(), "empty zh value for {key}");
        assert!(!en_value.trim().is_empty(), "empty en value for {key}");
        assert_eq!(placeholders(zh_value), placeholders(en_value), "placeholder mismatch for {key}");
    }
    for line in CARGO.lines() {
        let zh_entry = quoted_after(line, "zh = \"");
        let en_entry = quoted_after(line, "en = \"");
        if zh_entry.is_some() || en_entry.is_some() {
            let zh_text = zh_entry.unwrap_or_else(|| panic!("missing zh in: {line}"));
            let en_text = en_entry.unwrap_or_else(|| panic!("missing en in: {line}"));
            assert!(!zh_text.trim().is_empty(), "empty manifest zh in: {line}");
            assert!(!en_text.trim().is_empty(), "empty manifest en in: {line}");
        }
    }
}

fn push_word(out: &mut Vec<String>, text: &str) {
    if !text.is_empty() {
        out.push(text.to_owned());
    }
}

fn collect_node_words(node: &Node, out: &mut Vec<String>) {
    match node {
        Node::Text(text) => push_word(out, &text.plain()),
        Node::Button(button) => {
            assert!(!button.label.is_empty() || !button.name.is_empty(), "button without text or name: {button:?}");
            push_word(out, &button.label);
            push_word(out, &button.name);
            push_word(out, &button.confirm);
        }
        Node::Input(input) => {
            assert!(!input.name.is_empty() && !input.placeholder.is_empty(), "input missing text: {input:?}");
            push_word(out, &input.name);
            push_word(out, &input.placeholder);
            push_word(out, &input.value);
        }
        Node::Empty(empty) => {
            push_word(out, &empty.title);
            push_word(out, &empty.hint);
            if let Some(action) = &empty.action {
                collect_node_words(&Node::Button((**action).clone()), out);
            }
        }
        Node::Progress(progress) => push_word(out, &progress.name),
        Node::Stack(stack) => {
            push_word(out, &stack.title);
            for child in &stack.children {
                collect_node_words(child, out);
            }
        }
        Node::List(list) => {
            push_word(out, &list.name);
            if let Some(empty) = &list.empty {
                collect_node_words(empty, out);
            }
            for row in &list.rows {
                let title: String = row.title.iter().map(|span| span.text.as_str()).collect();
                push_word(out, &title);
                if let Some(lead) = &row.lead {
                    collect_node_words(lead, out);
                }
                for item in &row.meta {
                    collect_node_words(item, out);
                }
                if let Some(extra) = &row.extra {
                    collect_node_words(extra, out);
                }
                for item in &row.trail {
                    collect_node_words(item, out);
                }
                for button in &row.buttons {
                    collect_node_words(&Node::Button(button.clone()), out);
                }
            }
        }
        _ => {}
    }
}

fn assert_no_missing_words(locale: &str, words: &[String]) {
    const SECTIONS: [&str; 5] = ["page.", "row.", "preset.", "problem.", "notice."];
    for word in words {
        assert!(!SECTIONS.iter().any(|prefix| word.starts_with(prefix)), "{locale}: raw key {word}");
        assert!(!word.contains('{') && !word.contains('}'), "{locale}: unreplaced placeholder {word}");
    }
}

fn render_words(fake: &mut Fake<Timers>, locale: &str) -> Vec<String> {
    let tree = fake.render(&page());
    let mut words = Vec::new();
    collect_node_words(&tree, &mut words);
    assert_no_missing_words(locale, &words);
    words
}

#[test]
fn no_word_is_missing_in_either_language_across_states() {
    let cases = [
        (
            "zh-CN",
            "输入时长开始倒计时，或开一个秒表",
            "1 分钟",
            "3 分钟",
            "开秒表",
            "最近",
            "暂停",
            "继续",
            "时间到",
            "再加 5 分钟",
            "知道了",
            "最多同时 12 个计时",
        ),
        (
            "en",
            "Type a duration to start a countdown, or start a stopwatch",
            "1 min",
            "3 min",
            "Stopwatch",
            "Recent",
            "Pause",
            "Resume",
            "Time is up",
            "Add 5 minutes",
            "Got it",
            "At most 12 timers at once",
        ),
    ];
    for (locale, empty_text, one_min, three_min, stopwatch, recent, pause, resume, over, more, done, full) in cases {
        let mut fake = Fake::<Timers>::new().manifest(CARGO).at(NOW).locale(locale).start();
        let empty_words = render_words(&mut fake, locale);
        assert!(empty_words.iter().any(|word| word == empty_text), "{locale}: {empty_words:?}");

        fake.submit(&page(), NEW_INPUT, "soon");
        let bad_words = render_words(&mut fake, locale);
        assert!(bad_words.len() > empty_words.len(), "{locale}: expected unreadable message");

        fake.click(&page(), one_min);
        let after_call = fake.calls().iter().rfind(|call| call.method == "after").expect("after call").clone();
        let notice = &after_call.body["notice"];
        let mut notice_words = vec![notice["title"].as_str().expect("notice title").to_owned()];
        for action in notice["actions"].as_array().expect("notice actions") {
            notice_words.push(action["label"].as_str().expect("action label").to_owned());
        }
        assert!(notice_words.iter().all(|word| !word.trim().is_empty()), "{locale}: {notice_words:?}");
        assert_no_missing_words(locale, &notice_words);
        assert!(notice_words.iter().any(|word| word == more) && notice_words.iter().any(|word| word == done));

        fake.fail(after_call.id, "failed", "disk");
        let unset_words = render_words(&mut fake, locale);
        assert!(unset_words.iter().any(|word| word.contains("disk")), "{locale}: {unset_words:?}");

        let running_trail = fake.trail("timer").expect("running trail");
        assert!(!running_trail.name.trim().is_empty());
        assert_no_missing_words(locale, &[running_trail.name]);

        fake.click(&page(), stopwatch);
        let running_words = render_words(&mut fake, locale);
        assert!(running_words.iter().any(|word| word == recent), "{locale}: {running_words:?}");
        assert!(running_words.iter().any(|word| word == pause), "{locale}: {running_words:?}");

        fake.click(&page(), pause);
        let paused_words = render_words(&mut fake, locale);
        assert!(paused_words.iter().any(|word| word == resume), "{locale}: {paused_words:?}");

        fake.click(&page(), three_min);
        fake.emit(TimerV1::due(), &due("t3"));
        let ringing_words = render_words(&mut fake, locale);
        assert!(
            ringing_words.iter().any(|word| word == over)
                && ringing_words.iter().any(|word| word == more)
                && ringing_words.iter().any(|word| word == done),
            "{locale}: {ringing_words:?}"
        );
        let ringing_trail = fake.trail("timer").expect("ringing trail");
        assert_eq!(ringing_trail.text, over);
        assert_no_missing_words(locale, &[ringing_trail.name, ringing_trail.text]);

        for _ in 0..10 {
            fake.click(&page(), one_min);
        }
        let full_words = render_words(&mut fake, locale);
        assert!(full_words.iter().any(|word| word == full), "{locale}: {full_words:?}");
    }
}

#[test]
fn every_surface_passes_the_shared_screen_checks() {
    for locale in LOCALES {
        let mut fake = Fake::<Timers>::new().manifest(CARGO).at(NOW).locale(locale).start();
        fake.audit(&page());
        fake.submit(&page(), NEW_INPUT, "1:30");
        fake.submit(&page(), NEW_INPUT, "5:00");
        fake.audit(&page());
        fake.audit(&Surface::new(Point::Collapsed, "timer"));
        fake.pass(90_000);
        fake.emit(TimerV1::due(), &due("t1"));
        fake.audit(&page());
    }
}
