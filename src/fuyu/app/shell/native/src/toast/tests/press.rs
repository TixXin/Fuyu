use super::*;

const SOURCES: [&str; 2] = ["rust/reminder", "node/reminder"];
const BUTTONS: [(&str, &str); 3] = [("open", "打开"), ("later", "稍后"), ("close", "关闭")];

fn open() -> (Toasts, Arc<FakeRecord>, mpsc::Receiver<ToastTold>) {
    let record = Arc::new(FakeRecord::default());
    let (tx, rx) = mpsc::channel();
    let toasts = Toasts::open_with(sample_identity(), Arc::new(move |event| tx.send(event).unwrap()), fake_factory(Arc::clone(&record)));
    (toasts, record, rx)
}

fn reminder(id: &str) -> Toast {
    let buttons = BUTTONS.into_iter().map(|(action, label)| ToastButton { action: action.to_owned(), label: label.to_owned() }).collect();
    Toast { buttons, ..sample_toast(id, "提醒", "同一条正文") }
}

impl FakeRecord {
    pub(super) fn press(&self, index: usize, action: Option<String>) {
        let event = {
            let sent = lock(&self.shown);
            let toast = &sent[index];
            BackendEvent::Pressed { tag: toast.tag.clone(), turn: toast.turn, action }
        };
        self.emit(event);
    }

    fn show_pair(&self, toasts: &Toasts, rx: &mpsc::Receiver<ToastTold>) -> [usize; 2] {
        SOURCES.map(|id| {
            let index = lock(&self.shown).len();
            toasts.show(reminder(id));
            assert_eq!(rx.recv_timeout(Duration::from_secs(2)), Ok(ToastTold::Shown { id: id.to_owned() }));
            let sent = lock(&self.shown);
            assert_eq!(sent.len(), index + 1);
            assert_eq!(sent[index].tag, tag_of(id));
            index
        })
    }
}

#[test]
fn identical_replacements_ignore_old_presses_and_failures_but_keep_each_current_action() {
    let (toasts, record, rx) = open();
    let first = record.show_pair(&toasts, &rx);
    let second = record.show_pair(&toasts, &rx);
    let sent = lock(&record.shown).clone();
    for (i, id) in SOURCES.into_iter().enumerate() {
        let old = &sent[first[i]];
        let current = &sent[second[i]];
        assert_eq!(old.tag, current.tag);
        assert_ne!(old.turn, current.turn);
        record.emit(BackendEvent::Refused { tag: old.tag.clone(), turn: old.turn });
        record.emit(BackendEvent::Shown { tag: old.tag.clone(), turn: old.turn });
        record.emit(BackendEvent::Pressed { tag: current.tag.clone(), turn: sent[second[1 - i]].turn, action: None });
        for action in [None, Some("open"), Some("later"), Some("close")] {
            let action = action.map(str::to_owned);
            record.press(first[i], action.clone());
            assert_eq!(rx.try_recv(), Err(mpsc::TryRecvError::Empty));
            record.press(second[i], action.clone());
            assert_eq!(rx.try_recv(), Ok(ToastTold::Pressed { id: id.to_owned(), action }));
            assert_eq!(rx.try_recv(), Err(mpsc::TryRecvError::Empty));
        }
    }
    assert_eq!(toasts.table_len(), 2);
}

#[test]
fn reopening_after_close_or_clear_does_not_revive_a_previous_press() {
    let (toasts, record, rx) = open();
    let first = record.show_pair(&toasts, &rx);
    for id in SOURCES {
        toasts.close(id);
    }
    record.wait_closed(2);
    let reopened = record.show_pair(&toasts, &rx);
    for (i, id) in SOURCES.into_iter().enumerate() {
        record.press(first[i], Some("close".to_owned()));
        record.press(reopened[i], None);
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [ToastTold::Pressed { id: id.to_owned(), action: None }]);
    }
    toasts.clear();
    record.wait_cleared(2);
    let current = record.show_pair(&toasts, &rx);
    for (i, id) in SOURCES.into_iter().enumerate() {
        let action = Some("later".to_owned());
        record.press(first[i], None);
        record.press(reopened[i], action.clone());
        record.press(current[i], action.clone());
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [ToastTold::Pressed { id: id.to_owned(), action }]);
    }
    toasts.finish(Duration::from_secs(2));
    for index in current {
        record.press(index, None);
    }
    assert_eq!(rx.try_recv(), Err(mpsc::TryRecvError::Empty));
}

#[test]
fn a_press_already_in_the_mailbox_stays_there_but_old_callbacks_during_the_next_show_are_ignored() {
    let (toasts, record, rx) = open();
    let first = record.show_pair(&toasts, &rx);
    for (i, id) in SOURCES.into_iter().enumerate() {
        record.press(first[i], None);
        *lock(&record.answer_next) = Some(Answer::Waiting);
        let index = lock(&record.shown).len();
        toasts.show(reminder(id));
        record.wait_shown(index + 1);
        record.press(first[i], None);
        let current = lock(&record.shown)[index].clone();
        record.press(index, Some("open".to_owned()));
        record.emit(BackendEvent::Shown { tag: current.tag, turn: current.turn });
        assert_eq!(
            rx.try_iter().collect::<Vec<_>>(),
            [
                ToastTold::Pressed { id: id.to_owned(), action: None },
                ToastTold::Pressed { id: id.to_owned(), action: Some("open".to_owned()) },
                ToastTold::Shown { id: id.to_owned() },
            ]
        );
    }
}

#[test]
fn an_evicted_submission_stays_retired_if_its_id_returns() {
    let (toasts, record, rx) = open();
    let old = record.show_pair(&toasts, &rx);
    for i in 0..MAX_TAGS {
        toasts.show(sample_toast(&i.to_string(), "", ""));
    }
    for i in 0..MAX_TAGS {
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)), Ok(ToastTold::Shown { id: i.to_string() }));
    }
    for index in old {
        record.press(index, None);
    }
    assert_eq!(rx.try_recv(), Err(mpsc::TryRecvError::Empty));
    let current = record.show_pair(&toasts, &rx);
    for (i, id) in SOURCES.into_iter().enumerate() {
        record.press(old[i], None);
        record.press(current[i], None);
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [ToastTold::Pressed { id: id.to_owned(), action: None }]);
    }
}

#[test]
fn finish_stops_presses_even_if_the_worker_has_not_reached_its_final_clear() {
    let (toasts, record, rx) = open();
    let sent = record.show_pair(&toasts, &rx);
    let (tx, entered) = mpsc::channel();
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    *lock(&record.block_show) = Some((tx, Arc::clone(&gate)));
    toasts.show(sample_toast("slow", "", ""));
    entered.recv_timeout(Duration::from_secs(2)).unwrap();
    toasts.finish(Duration::ZERO);
    for index in sent {
        record.press(index, None);
    }
    let (released, cvar) = &*gate;
    *lock(released) = true;
    cvar.notify_all();
    record.wait_cleared(2);
    assert!(rx.try_iter().all(|event| !matches!(event, ToastTold::Pressed { .. })));
}
