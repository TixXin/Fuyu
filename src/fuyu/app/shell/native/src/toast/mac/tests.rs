use std::cell::RefCell;

use super::*;

pub(super) fn toast(tag: &str) -> PreparedToast {
    PreparedToast { tag: tag.to_owned(), title: tag.to_owned(), body: String::new(), buttons: Vec::new(), silent: true, passive: false, turn: 0 }
}

pub(super) fn waiting(tags: &[&str]) -> (Arc<Shared>, mpsc::Receiver<BackendEvent>) {
    let (tx, told) = mpsc::channel();
    let tx = Mutex::new(tx);
    let shared = Shared {
        pending: Mutex::new(PendingAuth::Asking(Waiting { queue: tags.iter().map(|tag| toast(tag)).collect(), going: None })),
        categories: Mutex::new(HashSet::new()),
        presses: PressSource::new(),
        emit: Arc::new(move |event| lock(&tx).send(event).unwrap()),
    };
    (Arc::new(shared), told)
}

fn shown(tag: &str) -> BackendEvent {
    BackendEvent::Shown { tag: tag.to_owned(), turn: 0 }
}

fn refused(tag: &str) -> BackendEvent {
    BackendEvent::Refused { tag: tag.to_owned(), turn: 0 }
}

fn asking(shared: &Shared, work: impl FnOnce(&mut Waiting)) {
    match &mut *lock(&shared.pending) {
        PendingAuth::Asking(waiting) => work(waiting),
        PendingAuth::Idle => panic!("nothing waits any more"),
    }
}

#[test]
fn what_is_closed_while_it_goes_out_is_taken_back_and_not_told() {
    for close in [|waiting: &mut Waiting| assert!(waiting.close("one")), Waiting::clear] {
        for answer in [Answer::Shown, Answer::Refused] {
            let (shared, told) = waiting(&["one"]);
            let back = RefCell::new(Vec::new());
            let send = |_: &PreparedToast| {
                asking(&shared, close);
                answer
            };
            send_waiting(&shared, send, |tag| back.borrow_mut().push(tag.to_owned()));
            assert_eq!(back.into_inner(), ["one"]);
            assert!(told.try_iter().next().is_none());
            assert!(matches!(&*lock(&shared.pending), PendingAuth::Idle));
        }
    }
}

#[test]
fn a_slow_system_has_neither_shown_nor_refused_it_and_what_it_says_late_is_still_told() {
    let brief = Duration::from_millis(20);
    for said in [Answer::Shown, Answer::Refused] {
        let (tx, rx) = mpsc::channel();
        assert_eq!(answer_within(&rx, brief), Answer::Waiting);
        drop(rx);
        let late = RefCell::new(Vec::new());
        tell(&tx, said, |said| late.borrow_mut().push(said));
        assert_eq!(late.into_inner(), [said]);
        let (tx, rx) = mpsc::channel();
        tell(&tx, said, |_| panic!("told twice"));
        assert_eq!(answer_within(&rx, brief), said);
    }
}

#[test]
fn what_waited_for_the_answer_goes_out_in_order_with_what_came_meanwhile() {
    let (shared, told) = waiting(&["one", "two", "three"]);
    let sent = RefCell::new(Vec::new());
    let send = |toast: &PreparedToast| {
        sent.borrow_mut().push(toast.tag.clone());
        if toast.tag == "one" {
            asking(&shared, |waiting| {
                assert!(waiting.close("two") && !waiting.close("two"));
                waiting.queue.push_back(self::toast("late"));
            });
        }
        if toast.tag == "three" { Answer::Refused } else { Answer::Shown }
    };
    send_waiting(&shared, send, |tag| panic!("{tag} was taken back"));
    assert_eq!(sent.into_inner(), ["one", "three", "late"]);
    assert_eq!(told.try_iter().collect::<Vec<_>>(), [shown("one"), refused("three"), shown("late")]);
    assert!(matches!(&*lock(&shared.pending), PendingAuth::Idle));
}

#[test]
fn only_what_was_handed_over_can_be_shown_and_what_needs_the_question_waits() {
    let (shared, told) = waiting(&[]);
    let never = |_: &PreparedToast| panic!("sent without permission");
    let ask = || asking(&shared, |waiting| assert_eq!(waiting.queue, [toast("one")]));
    for status in [None, Some(UNAuthorizationStatus::Denied)] {
        *lock(&shared.pending) = PendingAuth::Idle;
        assert_eq!(deliver(&shared, toast("no"), || status, || panic!("asked"), never), Answer::Refused);
    }
    assert_eq!(deliver(&shared, toast("one"), || Some(UNAuthorizationStatus::NotDetermined), ask, never), Answer::Waiting);
    for at in 1..=MAX_WAITING {
        assert_eq!(deliver(&shared, toast(&at.to_string()), || panic!("looked"), || panic!("asked twice"), never), Answer::Waiting);
    }
    assert_eq!(told.try_iter().collect::<Vec<_>>(), [refused("one")]);
    *lock(&shared.pending) = PendingAuth::Idle;
    for answer in [Answer::Shown, Answer::Waiting, Answer::Refused] {
        assert_eq!(deliver(&shared, toast("two"), || Some(UNAuthorizationStatus::Authorized), || panic!("asked"), |_| answer), answer);
    }
}

#[test]
fn a_no_is_told_apart_from_never_asked_and_from_no_answer() {
    for (status, wanted) in [
        (Some(UNAuthorizationStatus::Authorized), ToastPermission::Granted),
        (Some(UNAuthorizationStatus::Provisional), ToastPermission::Granted),
        (Some(UNAuthorizationStatus::Denied), ToastPermission::Refused),
        (Some(UNAuthorizationStatus::NotDetermined), ToastPermission::NotAsked),
        (Some(UNAuthorizationStatus(99)), ToastPermission::Unknown),
        (None, ToastPermission::Unknown),
    ] {
        assert_eq!(read_permission(status), wanted);
    }
}

#[test]
fn a_program_without_a_bundle_cannot_tell_and_does_not_fall_over() {
    assert_eq!(permission(), ToastPermission::Unknown);
    assert!(!shows_words_when_locked());
}

#[test]
fn lock_screen_words_follow_the_system_preview_and_lock_settings() {
    assert!(allows_words_when_locked(Some((2, 0))));
    assert!(allows_words_when_locked(Some((0, 0))));
    assert!(!allows_words_when_locked(Some((1, 0))));
    assert!(!allows_words_when_locked(Some((2, 1))));
    assert!(!allows_words_when_locked(Some((2, 2))));
    assert!(!allows_words_when_locked(None));
}

#[test]
fn a_quiet_successor_of_one_that_was_never_up_still_makes_itself_heard() {
    let mut waiting = Waiting::default();
    let one = |silent, passive| PreparedToast { silent, passive, ..toast("one") };
    assert_eq!(waiting.put(one(false, false)), None);
    assert_eq!(waiting.put(one(true, true)), None);
    assert_eq!(waiting.queue, [one(false, false)]);
    for at in 1..MAX_WAITING {
        assert_eq!(waiting.put(toast(&at.to_string())), None);
    }
    assert_eq!(waiting.put(toast("over")), Some(one(false, false)));
}

#[test]
fn the_answer_is_never_worked_on_in_the_callback_and_a_no_hands_everything_back() {
    let (shared, told) = waiting(&["one", "two"]);
    let held = lock(&shared.pending);
    answered(&shared, false);
    assert!(told.recv_timeout(Duration::from_millis(100)).is_err());
    drop(held);
    let back: Vec<_> = (0..2).map(|_| told.recv_timeout(Duration::from_secs(5)).unwrap()).collect();
    assert_eq!(back, [refused("one"), refused("two")]);
}
