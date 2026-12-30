use app_kit::form::SEARCH_SETTLES;
use gpui::WindowHandle;

use super::*;

const KEY: &str = "first layout";
const REFRESH: &str = "first options layout";

pub(super) fn typing_interval() -> Duration {
    SEARCH_SETTLES * 2 / 5
}

pub(super) fn type_word(page: WindowHandle<Page>, key: &'static str, word: &str, cx: &mut TestAppContext) {
    page.update(cx, |page, _, cx| {
        page.form.update(cx, |_, cx| cx.emit(FormSearched { key: key.into(), query: word.to_owned().into() }));
    }).unwrap();
    cx.run_until_parked();
}

pub(super) fn advance(cx: &mut TestAppContext, elapsed: Duration) {
    cx.executor().advance_clock(elapsed);
    cx.run_until_parked();
}

pub(super) fn received(page: WindowHandle<Page>, cx: &mut TestAppContext, refreshes: usize, items: &[&str]) {
    page.update(cx, |page, _, _| {
        assert_eq!(page.refreshes, refreshes);
        let entry = &page.entries[0];
        assert_eq!(entry.settings[1].options, choices("layout", items).items);
        assert!(entry.ready(&entry.settings[1]));
        assert_eq!(entry.values.queried["layout"].query, "");
        assert_eq!(entry.values.drafts["note"], "uncommitted");
        assert_select(field(&page.shown.sections[0].fields, &spec::key(&entry.plugin, "layout")),
            entry.values["layout"].as_str().unwrap(), items);
    }).unwrap();
}

struct Call {
    query: SettingsQuery,
    reply: Option<oneshot::Sender<SettingsOptions>>,
}

#[derive(Clone, Default)]
struct Calls(Rc<RefCell<Vec<Call>>>);

impl Calls {
    fn connect(&self, page: WindowHandle<Page>, cx: &mut TestAppContext) {
        let sent = self.clone();
        page.update(cx, |page, window, cx| {
            page.connect_plugin_options(move |plugin, query| {
                assert_eq!(plugin, "first");
                assert_eq!(query.key, "layout");
                assert_eq!(query.options_from, "layouts");
                let (reply, answer) = oneshot::channel();
                sent.0.borrow_mut().push(Call { query, reply: Some(reply) });
                Box::pin(async move { Ok(answer.await.unwrap()) })
            }, window, cx);
        }).unwrap();
        cx.run_until_parked();
    }

    fn reply(&self, index: usize, item: &str, cx: &mut TestAppContext) {
        self.0.borrow_mut()[index].reply.take().unwrap().send(choices("layout", &[item])).unwrap();
        cx.run_until_parked();
    }

    fn expect(&self, words: &[&str], cancelled: &[usize]) {
        let calls = self.0.borrow();
        assert_eq!(calls.iter().map(|call| call.query.query.as_str()).collect::<Vec<_>>(), words);
        let gone: Vec<_> = calls.iter().enumerate().filter_map(|(i, call)| {
            call.reply.as_ref().is_some_and(oneshot::Sender::is_canceled).then_some(i)
        }).collect();
        assert_eq!(gone, cancelled);
    }
}

fn searchable() -> Entry {
    let mut entry = screens("first");
    entry.settings[0] = setting("screen", SettingKind::Text, json!("primary"));
    entry.settings[1].extra.insert("searchable".into(), json!(true));
    entry
}

fn opened(cx: &mut TestAppContext) -> (WindowHandle<Page>, Calls) {
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let (_, visual) = cx.add_window_view(|window, cx| {
        Page::new(Arc::new(Told::default()), vec![searchable()], window, cx)
    });
    visual.run_until_parked();
    let page = visual.update(|window, _| window.window_handle().downcast::<Page>().unwrap());
    let calls = Calls::default();
    calls.connect(page, cx);
    calls.expect(&[""], &[]);
    calls.reply(0, "base", cx);
    received(page, cx, 1, &["base"]);
    (page, calls)
}

#[gpui::test]
fn reload_retires_the_word_before_it_can_displace_the_new_first_question(cx: &mut TestAppContext) {
    let (page, calls) = opened(cx);
    type_word(page, KEY, "red", cx);
    advance(cx, typing_interval());
    page.update(cx, |page, window, cx| {
        page.entries[0] = searchable();
        page.entries[0].values.read_at = Some(std::time::Instant::now());
        page.load.reloaded(cx);
        page.rebuild(window, cx);
    }).unwrap();
    cx.run_until_parked();
    calls.expect(&["", ""], &[]);
    advance(cx, SEARCH_SETTLES);
    calls.expect(&["", ""], &[]);
    calls.reply(1, "fresh", cx);
    received(page, cx, 2, &["fresh"]);
    type_word(page, KEY, "red", cx);
    advance(cx, SEARCH_SETTLES);
    calls.expect(&["", "", "red"], &[]);
    calls.reply(2, "new red", cx);
    received(page, cx, 3, &["fresh", "new red"]);
}

#[gpui::test]
fn cancellation_source_switch_and_field_retry_each_leave_only_the_new_question(cx: &mut TestAppContext) {
    let (page, first) = opened(cx);
    type_word(page, KEY, "red", cx);
    page.update(cx, |page, _, cx| page.load.cancel(cx)).unwrap();
    advance(cx, SEARCH_SETTLES);
    first.expect(&["", ""], &[]);
    first.reply(1, "retry", cx);
    type_word(page, KEY, "red", cx);
    let next = Calls::default();
    next.connect(page, cx);
    advance(cx, SEARCH_SETTLES);
    first.expect(&["", ""], &[]);
    next.expect(&[""], &[]);
    next.reply(0, "other", cx);
    type_word(page, KEY, "red", cx);
    advance(cx, SEARCH_SETTLES);
    next.expect(&["", "red"], &[]);
    page.update(cx, |page, _, cx| page.form.update(cx, |form, cx| form.retry(REFRESH, cx))).unwrap();
    cx.run_until_parked();
    next.expect(&["", "red", ""], &[1]);
    next.reply(2, "refreshed", cx);
    received(page, cx, 4, &["refreshed"]);
}

#[gpui::test]
fn the_current_read_and_installation_are_checked_even_without_a_rebuild(cx: &mut TestAppContext) {
    let (page, calls) = opened(cx);
    type_word(page, KEY, "red", cx);
    page.update(cx, |page, _, _| page.installed = false).unwrap();
    advance(cx, SEARCH_SETTLES);
    calls.expect(&[""], &[]);
    page.update(cx, |page, _, _| page.installed = true).unwrap();
    type_word(page, KEY, "red", cx);
    page.update(cx, |page, _, _| page.entries[0].values.read_at = Some(std::time::Instant::now())).unwrap();
    advance(cx, SEARCH_SETTLES);
    calls.expect(&[""], &[]);
    type_word(page, KEY, "red", cx);
    advance(cx, SEARCH_SETTLES);
    calls.expect(&["", "red"], &[]);
    page.update(cx, |page, _, _| page.installed = false).unwrap();
    calls.reply(1, "late", cx);
    received(page, cx, 1, &["base"]);
}

#[gpui::test]
fn a_changed_field_or_dependency_rejects_the_word_without_waiting_for_the_next_render(cx: &mut TestAppContext) {
    let (page, calls) = opened(cx);
    type_word(page, KEY, "red", cx);
    page.update(cx, |page, _, _| {
        page.entries[0].settings[1].extra.remove("searchable");
    }).unwrap();
    advance(cx, SEARCH_SETTLES);
    calls.expect(&[""], &[]);
    page.update(cx, |page, _, _| {
        page.entries[0].settings[1].extra.insert("searchable".into(), json!(true));
    }).unwrap();
    type_word(page, KEY, "blue", cx);
    page.update(cx, |page, _, _| {
        page.entries[0].values.insert("screen".into(), json!("left"));
    }).unwrap();
    advance(cx, SEARCH_SETTLES);
    calls.expect(&[""], &[]);
    page.update(cx, |page, _, _| {
        page.entries[0].values.insert("screen".into(), json!("primary"));
    }).unwrap();
    type_word(page, KEY, "red", cx);
    advance(cx, SEARCH_SETTLES);
    calls.expect(&["", "red"], &[]);
    page.update(cx, |page, _, _| {
        page.entries[0].set_current("screen", json!("left"));
    }).unwrap();
    calls.reply(1, "stale", cx);
    page.update(cx, |page, _, _| {
        assert_eq!(page.refreshes, 1);
        assert!(page.entries[0].settings[1].options.is_empty());
        assert!(!page.entries[0].values.queried.contains_key("layout"));
    }).unwrap();
}

#[gpui::test]
fn no_dispatch_or_append_during_writes_and_no_replay_after_a_failed_save(cx: &mut TestAppContext) {
    let (page, calls) = opened(cx);
    type_word(page, KEY, "red", cx);
    page.update(cx, |page, _, _| page.load.writing()).unwrap();
    advance(cx, SEARCH_SETTLES);
    calls.expect(&[""], &[]);
    page.update(cx, |page, _, cx| page.load.written(true, cx)).unwrap();
    type_word(page, KEY, "blue", cx);
    advance(cx, SEARCH_SETTLES);
    page.update(cx, |page, _, cx| {
        page.load.writing();
        page.load.writing();
        page.load.written(true, cx);
    }).unwrap();
    calls.reply(1, "late", cx);
    page.update(cx, |page, _, cx| page.load.written(false, cx)).unwrap();
    type_word(page, KEY, "red", cx);
    advance(cx, SEARCH_SETTLES);
    calls.expect(&["", "blue"], &[]);
    received(page, cx, 1, &["base"]);
    page.update(cx, |page, _, cx| page.load.reloaded(cx)).unwrap();
    cx.run_until_parked();
    calls.expect(&["", "blue", ""], &[]);
    calls.reply(2, "fresh", cx);
    received(page, cx, 2, &["fresh"]);
}

#[gpui::test]
fn changed_dependencies_drop_a_sent_search_even_if_the_same_value_returns(cx: &mut TestAppContext) {
    let (page, calls) = opened(cx);
    type_word(page, KEY, "red", cx);
    advance(cx, SEARCH_SETTLES);
    calls.expect(&["", "red"], &[]);
    for screen in ["left", "primary"] {
        page.update(cx, |page, window, cx| {
            page.load.writing();
            page.entries[0].set_current("screen", json!(screen));
            page.load.written(true, cx);
            page.rebuild(window, cx);
        }).unwrap();
        cx.run_until_parked();
    }
    calls.expect(&["", "red", "", ""], &[1, 2]);
    let sent = calls.0.borrow();
    assert_eq!(sent[2].query.values["screen"], "left");
    assert_eq!(sent[3].query.values["screen"], "primary");
    drop(sent);
    calls.reply(3, "current", cx);
    received(page, cx, 2, &["current"]);
}

#[gpui::test]
fn leaving_and_returning_to_the_same_slot_does_not_rearm_the_word(cx: &mut TestAppContext) {
    let (page, calls) = opened(cx);
    type_word(page, KEY, "red", cx);
    page.update(cx, |page, window, cx| {
        page.go(Target::Overview, window, cx);
        page.go(Target::Plugin("first".into()), window, cx);
    }).unwrap();
    cx.run_until_parked();
    calls.reply(1, "again", cx);
    advance(cx, SEARCH_SETTLES);
    calls.expect(&["", ""], &[]);
    received(page, cx, 2, &["again"]);
}

#[gpui::test]
fn each_input_has_its_own_delay_and_unrelated_edits_keep_the_last_one(cx: &mut TestAppContext) {
    let (page, calls) = opened(cx);
    let interval = typing_interval();
    for word in ["red", "blue", " red "] {
        type_word(page, KEY, word, cx);
        advance(cx, interval);
    }
    page.update(cx, |page, window, cx| {
        page.load.writing();
        page.entries[0].set_current("note", json!("saved"));
        page.load.written(true, cx);
        page.rebuild(window, cx);
    }).unwrap();
    let last_step = interval / 100;
    advance(cx, SEARCH_SETTLES - interval - last_step);
    calls.expect(&[""], &[]);
    advance(cx, last_step);
    calls.expect(&["", "red"], &[]);
    type_word(page, KEY, "blue", cx);
    type_word(page, KEY, "red", cx);
    advance(cx, SEARCH_SETTLES);
    calls.expect(&["", "red", "red"], &[1]);
    calls.reply(2, "latest", cx);
    received(page, cx, 2, &["base", "latest"]);
    type_word(page, KEY, "blue", cx);
    type_word(page, KEY, "", cx);
    advance(cx, SEARCH_SETTLES);
    calls.expect(&["", "red", "red"], &[1]);
}
