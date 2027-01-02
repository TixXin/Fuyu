mod press;

use std::{
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use super::{
    Answer, BackendEvent, BackendFactory, EventSink, Toast, ToastBackend, ToastButton, ToastIdentity, ToastTold, Toasts, lock,
    text::{
        CATEGORY_PREFIX, MAX_BODY, MAX_BUTTON_LABEL, MAX_BUTTONS, MAX_TAGS, MAX_TITLE, PreparedToast, TAG_PREFIX, TagTable, category_key,
        decode_action_arg, encode_action_arg, escape_xml, prepare, tag_of, toast_xml, truncate_chars,
    },
};

fn sample_identity() -> ToastIdentity {
    ToastIdentity { id: "com.tixxin.fuyu.test".to_owned(), name: "Fuyu Test".to_owned(), icon: None }
}

fn sample_toast(id: &str, title: &str, body: &str) -> Toast {
    Toast { id: id.to_owned(), title: title.to_owned(), body: body.to_owned(), buttons: Vec::new(), silent: false, passive: false }
}

#[test]
fn toasts_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Toasts>();
}

#[test]
fn tag_is_stable_prefixed_and_within_limit() {
    let long_id = "长标识🚀".repeat(500);
    let tag = tag_of(&long_id);
    assert!(tag.starts_with(TAG_PREFIX));
    assert!(tag.len() <= 64);
    assert_eq!(tag, tag_of(&long_id));
    assert_ne!(tag, tag_of("other"));
    assert!(tag_of("").starts_with(TAG_PREFIX));
}

#[test]
fn category_key_depends_on_button_content_and_order() {
    let one = [ToastButton { action: "open".to_owned(), label: "打开".to_owned() }];
    let two = [
        ToastButton { action: "open".to_owned(), label: "打开".to_owned() },
        ToastButton { action: "later".to_owned(), label: "稍后".to_owned() },
    ];
    let split_a = [ToastButton { action: "ab".to_owned(), label: "c".to_owned() }];
    let split_b = [ToastButton { action: "a".to_owned(), label: "bc".to_owned() }];
    assert!(category_key(&one).starts_with(CATEGORY_PREFIX));
    assert_eq!(category_key(&one), category_key(&one));
    assert_ne!(category_key(&one), category_key(&two));
    assert_ne!(category_key(&split_a), category_key(&split_b));
}

#[test]
fn truncation_counts_unicode_characters_not_bytes() {
    let title = "中🎉".repeat(150);
    let body = "浮屿✨".repeat(500);
    let label = "按钮🔥".repeat(30);
    let long_action = "a=1&b=2\n".repeat(40);
    let (_, prepared) = prepare(Toast {
        id: "id-1".to_owned(),
        title,
        body,
        buttons: vec![
            ToastButton { action: long_action.clone(), label: label.clone() },
            ToastButton { action: "two".to_owned(), label: "二".to_owned() },
            ToastButton { action: "three".to_owned(), label: "三".to_owned() },
            ToastButton { action: "four".to_owned(), label: "四".to_owned() },
        ],
        silent: true,
        passive: false,
    });
    assert_eq!(prepared.title.chars().count(), MAX_TITLE);
    assert_eq!(prepared.body.chars().count(), MAX_BODY);
    assert_eq!(prepared.buttons.len(), MAX_BUTTONS);
    assert_eq!(prepared.buttons[0].label.chars().count(), MAX_BUTTON_LABEL);
    assert_eq!(prepared.buttons[0].action, long_action);
    assert!(!prepared.passive && prepare(Toast { passive: true, ..sample_toast("one", "", "") }).1.passive);
    assert_eq!(truncate_chars("你好🌟世界", 3), "你好🌟");
}

#[test]
fn escape_xml_escapes_entities_and_strips_disallowed_control_chars() {
    let input = "A & <B> \"C\" 'D'\0\x01\x07\x08\x0B\x0C\x1F\x7F\u{0085}\u{009F}\u{FFFE}\u{FFFF}\t\n\r中文🎉";
    assert_eq!(escape_xml(input), "A &amp; &lt;B&gt; &quot;C&quot; &apos;D&apos;\t\n\r中文🎉");
}

#[test]
fn action_arguments_round_trip_with_special_characters() {
    let cases = [
        "",
        "simple",
        "a=1&b=2",
        "line1\nline2\r\nline3",
        "quote\"and'single'",
        "<tag>&amp;=100%",
        "回复&状态=已完成\n\"确认\"'取消'🎉",
        "null\0byte",
    ];
    for action in cases {
        let encoded = encode_action_arg(action);
        assert!(!encoded.contains(['&', '<', '>', '"', '\'', '\n', '\r', '\0']));
        assert_eq!(decode_action_arg(&encoded).as_deref(), Some(action));
    }
    assert_eq!(decode_action_arg(""), None);
    assert_eq!(decode_action_arg("other=1"), None);
    assert_eq!(decode_action_arg("action=%2"), None);
    assert_eq!(decode_action_arg("action=%ZZ"), None);
    assert_eq!(decode_action_arg("action=%FF"), None);
}

#[test]
fn toast_xml_handles_empty_body_chinese_emoji_buttons_and_silent() {
    let (_, minimal) = prepare(Toast {
        id: "empty-body".to_owned(),
        title: "你好 <浮屿> & \"测试\" '🎉'".to_owned(),
        body: String::new(),
        buttons: Vec::new(),
        silent: false,
        passive: false,
    });
    let xml = toast_xml(&minimal);
    assert_eq!(
        xml,
        "<toast><visual><binding template=\"ToastGeneric\"><text>你好 &lt;浮屿&gt; &amp; &quot;测试&quot; &apos;🎉&apos;</text></binding></visual></toast>"
    );

    let tricky_action = "reply&mode=quick\n\"yes\"'ok'";
    let (_, full) = prepare(Toast {
        id: "full".to_owned(),
        title: "标题🎉".to_owned(),
        body: "正文\n第二行\0".to_owned(),
        buttons: vec![ToastButton { action: tricky_action.to_owned(), label: "立即 & 回复".to_owned() }],
        silent: true,
        passive: false,
    });
    let xml = toast_xml(&full);
    let encoded = encode_action_arg(tricky_action);
    assert!(xml.contains("<text>标题🎉</text><text>正文\n第二行</text>"));
    assert!(xml.contains(&format!(
        "<actions><action content=\"立即 &amp; 回复\" arguments=\"{encoded}\" activationType=\"foreground\"/></actions>"
    )));
    assert!(xml.contains("<audio silent=\"true\"/>"));
    assert_eq!(decode_action_arg(&encoded).as_deref(), Some(tricky_action));
}

#[test]
fn tag_table_evicts_oldest_after_256_and_replaces_existing() {
    let mut table = TagTable::new();
    for index in 0..MAX_TAGS {
        let id = format!("id-{index}");
        table.remember(&tag_of(&id), &id, 1);
    }
    assert_eq!(table.len(), MAX_TAGS);
    table.remember(&tag_of("id-0"), "id-0", 1);
    assert_eq!(table.len(), MAX_TAGS);
    table.remember(&tag_of("id-extra"), "id-extra", 1);
    assert_eq!(table.len(), MAX_TAGS);
    assert_eq!(table.lookup(&tag_of("id-0")).as_deref(), Some("id-0"));
    assert_eq!(table.lookup(&tag_of("id-1")), None);
    assert_eq!(table.lookup(&tag_of("id-extra")).as_deref(), Some("id-extra"));
}

#[test]
fn a_late_refusal_never_takes_the_entry_of_the_newer_words() {
    let mut table = TagTable::new();
    for turn in [1, 2] {
        table.remember("tag", "one", turn);
    }
    assert_eq!((table.lookup_turn("tag", 1), table.forget_turn("tag", 1)), (None, None));
    assert_eq!(table.lookup_turn("tag", 2).as_deref(), Some("one"));
    assert_eq!(table.forget_turn("tag", 2).as_deref(), Some("one"));
    assert_eq!(table.len(), 0);
}

type Gate = Arc<(Mutex<bool>, Condvar)>;

#[derive(Default)]
struct FakeRecord {
    factory_calls: AtomicUsize,
    thread_name: Mutex<Option<String>>,
    shown: Mutex<Vec<PreparedToast>>,
    closed: Mutex<Vec<String>>,
    cleared: AtomicUsize,
    sink: Mutex<Option<EventSink>>,
    answer_next: Mutex<Option<Answer>>,
    waiting: Mutex<Vec<String>>,
    show_notify: (Mutex<usize>, Condvar),
    close_notify: (Mutex<usize>, Condvar),
    clear_notify: (Mutex<usize>, Condvar),
    block_show: Mutex<Option<(mpsc::Sender<()>, Gate)>>,
}

impl FakeRecord {
    fn wait_shown(&self, expected: usize) {
        let (count, cvar) = &self.show_notify;
        let guard = lock(count);
        let (guard, _) = cvar.wait_timeout_while(guard, Duration::from_secs(2), |value| *value < expected).unwrap();
        assert!(*guard >= expected);
    }

    fn wait_closed(&self, expected: usize) {
        let (count, cvar) = &self.close_notify;
        let guard = lock(count);
        let (guard, _) = cvar.wait_timeout_while(guard, Duration::from_secs(2), |value| *value < expected).unwrap();
        assert!(*guard >= expected);
    }

    fn wait_cleared(&self, expected: usize) {
        let (count, cvar) = &self.clear_notify;
        let guard = lock(count);
        let (guard, _) = cvar.wait_timeout_while(guard, Duration::from_secs(2), |value| *value < expected).unwrap();
        assert!(*guard >= expected);
    }

    fn emit(&self, event: BackendEvent) {
        let sink = lock(&self.sink).clone().unwrap();
        sink(event);
    }
}

struct FakeBackend {
    record: Arc<FakeRecord>,
}

impl ToastBackend for FakeBackend {
    fn show(&mut self, toast: PreparedToast) -> Answer {
        if let Some((entered, gate)) = lock(&self.record.block_show).clone() {
            let _ = entered.send(());
            let (released, cvar) = &*gate;
            let guard = lock(released);
            let _ = cvar.wait_timeout_while(guard, Duration::from_secs(5), |done| !*done);
        }
        lock(&self.record.shown).push(toast);
        let answer = lock(&self.record.answer_next).take();
        let (count, cvar) = &self.record.show_notify;
        *lock(count) += 1;
        cvar.notify_all();
        answer.unwrap_or(Answer::Shown)
    }

    fn close(&mut self, tag: &str) -> bool {
        lock(&self.record.closed).push(tag.to_owned());
        let (count, cvar) = &self.record.close_notify;
        *lock(count) += 1;
        cvar.notify_all();
        lock(&self.record.waiting).iter().any(|waiting| waiting == tag)
    }

    fn clear(&mut self) {
        self.record.cleared.fetch_add(1, Ordering::SeqCst);
        let (count, cvar) = &self.record.clear_notify;
        *lock(count) += 1;
        cvar.notify_all();
    }
}

fn fake_factory(record: Arc<FakeRecord>) -> BackendFactory {
    Arc::new(move |_identity, sink| {
        record.factory_calls.fetch_add(1, Ordering::SeqCst);
        *lock(&record.thread_name) = thread::current().name().map(str::to_owned);
        *lock(&record.sink) = Some(sink);
        Box::new(FakeBackend { record: Arc::clone(&record) })
    })
}

#[test]
fn open_close_clear_and_finish_are_lazy_without_show() {
    let record = Arc::new(FakeRecord::default());
    let toasts = Toasts::open_with(sample_identity(), Arc::new(|_| {}), fake_factory(Arc::clone(&record)));
    assert!(!toasts.worker_started());
    toasts.close("never-sent");
    toasts.clear();
    assert!(!toasts.worker_started());
    assert_eq!(record.factory_calls.load(Ordering::SeqCst), 0);
    toasts.finish(Duration::from_millis(100));
    assert_eq!(record.factory_calls.load(Ordering::SeqCst), 0);
}

#[test]
fn what_an_earlier_run_left_is_swept_away_once_and_nothing_is_sent_for_it() {
    let record = Arc::new(FakeRecord::default());
    let (tx, rx) = mpsc::channel();
    let toasts = Toasts::open_with(sample_identity(), Arc::new(move |event| { let _ = tx.send(event); }), fake_factory(Arc::clone(&record)));
    toasts.sweep();
    record.wait_cleared(1);
    toasts.sweep();
    toasts.show(sample_toast("first", "一", ""));
    record.wait_shown(1);
    assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), ToastTold::Shown { id: "first".to_owned() });
    toasts.sweep();
    assert_eq!((record.factory_calls.load(Ordering::SeqCst), record.cleared.load(Ordering::SeqCst)), (1, 1));
    assert_eq!(lock(&record.shown).len(), 1);
    toasts.finish(Duration::from_secs(1));

    let over = Arc::new(FakeRecord::default());
    let toasts = Toasts::open_with(sample_identity(), Arc::new(|_| {}), fake_factory(Arc::clone(&over)));
    toasts.finish(Duration::from_millis(100));
    toasts.sweep();
    assert!(!toasts.worker_started());
}

#[test]
fn show_runs_on_toasts_thread_replaces_same_id_and_maps_clicks() {
    let record = Arc::new(FakeRecord::default());
    let (tx, rx) = mpsc::channel();
    let toasts = Toasts::open_with(sample_identity(), Arc::new(move |event| { let _ = tx.send(event); }), fake_factory(Arc::clone(&record)));

    let long_id = format!("notify:{}:尾", "中文🚀".repeat(80));
    let action = "do&x=1\n\"quoted\"'ok'";
    toasts.show(Toast {
        id: long_id.clone(),
        title: "第一次".to_owned(),
        body: "内容 1".to_owned(),
        buttons: vec![ToastButton { action: action.to_owned(), label: "点我".to_owned() }],
        silent: false,
        passive: false,
    });
    toasts.show(Toast {
        id: long_id.clone(),
        title: "第二次顶替".to_owned(),
        body: "内容 2".to_owned(),
        buttons: vec![ToastButton { action: action.to_owned(), label: "点我".to_owned() }],
        silent: true,
        passive: false,
    });
    record.wait_shown(2);

    assert_eq!(lock(&record.thread_name).as_deref(), Some("toasts"));
    assert_eq!(toasts.table_len(), 1);
    let shown = lock(&record.shown);
    assert_eq!(shown[0].tag, shown[1].tag);
    assert_eq!(shown[1].title, "第二次顶替");
    drop(shown);
    for _ in 0..2 {
        assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), ToastTold::Shown { id: long_id.clone() });
    }

    record.press(1, None);
    record.press(1, decode_action_arg(&encode_action_arg(action)));
    assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), ToastTold::Pressed { id: long_id.clone(), action: None });
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(1)).unwrap(),
        ToastTold::Pressed { id: long_id, action: Some(action.to_owned()) }
    );

    toasts.close("never-sent");
    record.wait_closed(1);
    assert_eq!(toasts.table_len(), 1);

    toasts.finish(Duration::from_secs(1));
    assert_eq!(record.cleared.load(Ordering::SeqCst), 2);
}

#[test]
fn refused_sync_and_async_do_not_leave_entries_in_table() {
    let record = Arc::new(FakeRecord::default());
    let (tx, rx) = mpsc::channel();
    let toasts = Toasts::open_with(sample_identity(), Arc::new(move |event| { let _ = tx.send(event); }), fake_factory(Arc::clone(&record)));

    *lock(&record.answer_next) = Some(Answer::Refused);
    toasts.show(sample_toast("sync-refused", "标题", "正文"));
    assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), ToastTold::Refused { id: "sync-refused".to_owned() });
    assert_eq!(toasts.table_len(), 0);
    assert_eq!(toasts.lookup_tag(&tag_of("sync-refused")), None);

    toasts.show(sample_toast("async-refused", "标题", "正文"));
    record.wait_shown(2);
    assert_eq!(toasts.lookup_tag(&tag_of("async-refused")).as_deref(), Some("async-refused"));
    assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), ToastTold::Shown { id: "async-refused".to_owned() });
    record.emit(BackendEvent::Refused { tag: tag_of("async-refused"), turn: 2 });
    assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), ToastTold::Refused { id: "async-refused".to_owned() });
    assert_eq!(toasts.table_len(), 0);
    assert_eq!(toasts.lookup_tag(&tag_of("async-refused")), None);

    record.press(1, None);
    assert!(rx.recv_timeout(Duration::from_millis(50)).is_err());

    toasts.finish(Duration::from_secs(1));
}

#[test]
fn what_waits_is_told_when_it_is_up_and_never_after_it_was_taken_back() {
    let record = Arc::new(FakeRecord::default());
    let (tx, rx) = mpsc::channel();
    let toasts = Toasts::open_with(sample_identity(), Arc::new(move |event| { let _ = tx.send(event); }), fake_factory(Arc::clone(&record)));
    let up = |id: &str, turn| BackendEvent::Shown { tag: tag_of(id), turn };

    for (count, id) in [(1, "late"), (2, "taken back")] {
        *lock(&record.answer_next) = Some(Answer::Waiting);
        toasts.show(sample_toast(id, "标题", ""));
        record.wait_shown(count);
    }
    assert!(rx.recv_timeout(Duration::from_millis(50)).is_err());
    assert_eq!(toasts.table_len(), 2);
    record.emit(up("late", 1));
    assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), ToastTold::Shown { id: "late".to_owned() });
    toasts.close("taken back");
    record.wait_closed(1);
    record.emit(up("taken back", 2));
    assert!(rx.recv_timeout(Duration::from_millis(50)).is_err());
    toasts.finish(Duration::from_secs(1));
}

#[test]
fn what_is_closed_before_it_was_ever_up_is_told() {
    let record = Arc::new(FakeRecord::default());
    let (tx, rx) = mpsc::channel();
    let toasts = Toasts::open_with(sample_identity(), Arc::new(move |event| { let _ = tx.send(event); }), fake_factory(Arc::clone(&record)));
    lock(&record.waiting).push(tag_of("waits"));
    *lock(&record.answer_next) = Some(Answer::Waiting);
    for (count, id) in [(1, "waits"), (2, "is up")] {
        toasts.show(sample_toast(id, "标题", ""));
        toasts.close(id);
        record.wait_closed(count);
    }
    assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), ToastTold::NeverShown { id: "waits".to_owned() });
    assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), ToastTold::Shown { id: "is up".to_owned() });
    assert!(rx.recv_timeout(Duration::from_millis(50)).is_err());
    toasts.finish(Duration::from_secs(1));
}

#[test]
fn an_answer_about_older_words_says_nothing_about_the_new_ones() {
    let record = Arc::new(FakeRecord::default());
    let (tx, rx) = mpsc::channel();
    let toasts = Toasts::open_with(sample_identity(), Arc::new(move |event| { let _ = tx.send(event); }), fake_factory(Arc::clone(&record)));
    for (count, title) in [(1, "old"), (2, "new")] {
        *lock(&record.answer_next) = Some(Answer::Waiting);
        toasts.show(sample_toast("one", title, ""));
        record.wait_shown(count);
    }
    let turns: Vec<u64> = lock(&record.shown).iter().map(|toast| toast.turn).collect();
    record.emit(BackendEvent::Shown { tag: tag_of("one"), turn: turns[0] });
    record.emit(BackendEvent::Refused { tag: tag_of("one"), turn: turns[0] });
    assert!(rx.recv_timeout(Duration::from_millis(50)).is_err());
    assert_eq!(toasts.lookup_tag(&tag_of("one")).as_deref(), Some("one"));
    record.emit(BackendEvent::Shown { tag: tag_of("one"), turn: turns[1] });
    assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), ToastTold::Shown { id: "one".to_owned() });
    record.emit(BackendEvent::Refused { tag: tag_of("one"), turn: turns[1] });
    assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), ToastTold::Refused { id: "one".to_owned() });
    toasts.finish(Duration::from_secs(1));
}

#[test]
fn close_and_clear_drop_known_ids_so_late_clicks_are_ignored() {
    let record = Arc::new(FakeRecord::default());
    let (tx, rx) = mpsc::channel();
    let toasts = Toasts::open_with(sample_identity(), Arc::new(move |event| { let _ = tx.send(event); }), fake_factory(Arc::clone(&record)));

    toasts.show(sample_toast("first", "一", ""));
    toasts.show(sample_toast("second", "二", ""));
    record.wait_shown(2);
    for id in ["first", "second"] {
        assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), ToastTold::Shown { id: id.to_owned() });
    }
    toasts.close("first");
    record.wait_closed(1);
    assert_eq!(toasts.lookup_tag(&tag_of("first")), None);
    assert_eq!(toasts.lookup_tag(&tag_of("second")).as_deref(), Some("second"));

    toasts.clear();
    record.wait_cleared(2);
    assert_eq!(toasts.table_len(), 0);

    record.press(0, None);
    record.press(1, None);
    assert!(rx.recv_timeout(Duration::from_millis(50)).is_err());
    toasts.finish(Duration::from_secs(1));
}

#[test]
fn finish_returns_when_patience_expires_even_if_backend_blocks() {
    let record = Arc::new(FakeRecord::default());
    let (entered_tx, entered_rx) = mpsc::channel();
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    *lock(&record.block_show) = Some((entered_tx, Arc::clone(&gate)));

    let toasts = Toasts::open_with(sample_identity(), Arc::new(|_| {}), fake_factory(Arc::clone(&record)));
    toasts.show(sample_toast("slow", "慢", ""));
    entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();

    let started = Instant::now();
    toasts.finish(Duration::from_millis(80));
    let elapsed = started.elapsed();
    assert!(elapsed < Duration::from_millis(500), "finish waited too long: {elapsed:?}");

    let (released, cvar) = &*gate;
    *lock(released) = true;
    cvar.notify_all();
}

#[test]
#[ignore]
fn real_system_toast_when_opted_in() {
    if std::env::var("FUYU_TEST_REAL_TOAST").as_deref() != Ok("1") {
        return;
    }
    let toasts = Toasts::open(
        ToastIdentity { id: "com.tixxin.fuyu.manual-test".to_owned(), name: "Fuyu".to_owned(), icon: None },
        Arc::new(|_| {}),
    );
    toasts.show(Toast {
        id: "manual-smoke".to_owned(),
        title: "Fuyu Test / 浮屿测试".to_owned(),
        body: "Manual notification smoke test / 手动系统通知测试".to_owned(),
        buttons: vec![ToastButton { action: "ok".to_owned(), label: "OK / 知道了".to_owned() }],
        silent: true,
        passive: false,
    });
    thread::sleep(Duration::from_secs(2));
    toasts.finish(Duration::from_secs(2));
}

#[cfg(windows)]
#[test]
fn words_stay_off_the_lock_screen_when_any_of_the_three_settings_says_so() {
    use super::win::nobody_minds;
    assert!(nobody_minds([None; 3]) && nobody_minds([Some(1); 3]));
    for off in 0..3 {
        let mut settings = [None, Some(1), None];
        settings[off] = Some(0);
        assert!(!nobody_minds(settings), "{off}");
    }
}

#[cfg(windows)]
#[test]
fn windows_needs_no_permission_for_toasts() {
    assert_eq!(super::toast_permission(), super::ToastPermission::NotNeeded);
}

#[cfg(windows)]
#[test]
fn windows_toast_backend_uses_the_same_aumid_validation_as_uninstall() {
    for bad in ["", "   ", ".", "..", "bad/aumid", "a\nb"] {
        let mut backend = super::win::WinBackend::new(
            ToastIdentity { id: bad.to_owned(), name: "Fuyu".to_owned(), icon: None },
            Arc::new(|_| {}),
        );
        let (_, prepared) = prepare(sample_toast("id", "title", "body"));
        assert_eq!(backend.show(prepared), Answer::Refused, "{bad:?}");
    }
}
