use std::{
    collections::{HashSet, VecDeque},
    ptr::NonNull,
    sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc},
    thread,
    time::Duration,
};

use block2::{DynBlock, RcBlock};
use objc2::{
    AnyThread, DefinedClass, available, define_class, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{Bool, ProtocolObject},
};
use objc2_foundation::{NSArray, NSBundle, NSError, NSObject, NSObjectProtocol, NSSet, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNMutableNotificationContent, UNNotification, UNNotificationAction, UNNotificationActionOptions,
    UNNotificationCategory, UNNotificationCategoryOptions, UNNotificationDefaultActionIdentifier, UNNotificationDismissActionIdentifier, UNNotificationInterruptionLevel,
    UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse, UNNotificationSettings, UNNotificationSound,
    UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};

use super::{
    Answer, BackendEvent, EventSink, ToastBackend, ToastButton, ToastIdentity, ToastPermission,
    text::{PreparedToast, category_key, decode_action_arg, encode_action_arg},
};

const MAX_WAITING: usize = 8;
const SEND_WAIT: Duration = Duration::from_secs(5);

struct DelegateIvars {
    emit: EventSink,
}

struct Complete<'a>(&'a DynBlock<dyn Fn()>);

impl Drop for Complete<'_> {
    fn drop(&mut self) {
        self.0.call(());
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[ivars = DelegateIvars]
    struct ToastDelegate;

    unsafe impl NSObjectProtocol for ToastDelegate {}

    unsafe impl UNUserNotificationCenterDelegate for ToastDelegate {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            notification: &UNNotification,
            completion_handler: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            let is_passive = available!(macos = 12.0) && notification.request().content().interruptionLevel() == UNNotificationInterruptionLevel::Passive;
            let mut options = UNNotificationPresentationOptions::List;
            if !is_passive {
                options |= UNNotificationPresentationOptions::Banner | UNNotificationPresentationOptions::Sound;
            }
            completion_handler.call((options,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive_response(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            completion_handler: &DynBlock<dyn Fn()>,
        ) {
            let _finish = Complete(completion_handler);
            let tag = response.notification().request().identifier().to_string();
            let raw = response.actionIdentifier().to_string();
            let dismiss = unsafe { UNNotificationDismissActionIdentifier }.to_string();
            if tag.is_empty() || raw == dismiss {
                return;
            }
            let default = unsafe { UNNotificationDefaultActionIdentifier }.to_string();
            let action = if raw == default { None } else { decode_action_arg(&raw) };
            (self.ivars().emit)(BackendEvent::Pressed { tag, action });
        }
    }
);

impl ToastDelegate {
    fn new(emit: EventSink) -> Retained<Self> {
        let this = Self::alloc().set_ivars(DelegateIvars { emit });
        unsafe { msg_send![super(this), init] }
    }
}

struct Going {
    tag: String,
    is_closed: bool,
}

#[derive(Default)]
struct Waiting {
    queue: VecDeque<PreparedToast>,
    going: Option<Going>,
}

impl Waiting {
    fn put(&mut self, mut toast: PreparedToast) -> Option<PreparedToast> {
        let same = self.queue.iter().position(|item| item.tag == toast.tag);
        if let Some(old) = same.and_then(|at| self.queue.remove(at)) {
            toast.silent &= old.silent;
            toast.passive &= old.passive;
        }
        let evicted = if self.queue.len() >= MAX_WAITING { self.queue.pop_front() } else { None };
        self.queue.push_back(toast);
        evicted
    }

    fn close(&mut self, tag: &str) -> bool {
        let before = self.queue.len();
        self.queue.retain(|item| item.tag != tag);
        let going = self.going.as_mut().filter(|going| going.tag == tag);
        let was_going = going.map(|going| going.is_closed = true).is_some();
        was_going || self.queue.len() < before
    }

    fn clear(&mut self) {
        self.queue.clear();
        if let Some(going) = &mut self.going {
            going.is_closed = true;
        }
    }
}

enum PendingAuth {
    Idle,
    Asking(Waiting),
}

struct Shared {
    pending: Mutex<PendingAuth>,
    categories: Mutex<HashSet<String>>,
    emit: EventSink,
}

pub(super) struct MacBackend {
    delegate: Option<Retained<ToastDelegate>>,
    shared: Arc<Shared>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn has_bundle_identifier() -> bool {
    NSBundle::mainBundle().bundleIdentifier().is_some_and(|id| !id.to_string().is_empty())
}

fn current_center() -> Option<Retained<UNUserNotificationCenter>> {
    has_bundle_identifier().then(UNUserNotificationCenter::currentNotificationCenter)
}

fn authorization_status(center: &UNUserNotificationCenter) -> Option<UNAuthorizationStatus> {
    let (tx, rx) = mpsc::channel();
    let handler = RcBlock::new(move |settings: NonNull<UNNotificationSettings>| {
        let status = unsafe { settings.as_ref() }.authorizationStatus();
        let _ = tx.send(status);
    });
    center.getNotificationSettingsWithCompletionHandler(&handler);
    rx.recv_timeout(SEND_WAIT).ok()
}

fn read_permission(status: Option<UNAuthorizationStatus>) -> ToastPermission {
    match status {
        Some(UNAuthorizationStatus::Authorized | UNAuthorizationStatus::Provisional | UNAuthorizationStatus::Ephemeral) => ToastPermission::Granted,
        Some(UNAuthorizationStatus::Denied) => ToastPermission::Refused,
        Some(UNAuthorizationStatus::NotDetermined) => ToastPermission::NotAsked,
        _ => ToastPermission::Unknown,
    }
}

pub(super) fn permission() -> ToastPermission {
    autoreleasepool(|_| read_permission(current_center().and_then(|center| authorization_status(&center))))
}

fn make_category(key: &str, buttons: &[ToastButton]) -> Retained<UNNotificationCategory> {
    let actions: Vec<Retained<UNNotificationAction>> = buttons
        .iter()
        .map(|button| {
            let id = NSString::from_str(&encode_action_arg(&button.action));
            let title = NSString::from_str(&button.label);
            UNNotificationAction::actionWithIdentifier_title_options(&id, &title, UNNotificationActionOptions::empty())
        })
        .collect();
    let actions = NSArray::from_retained_slice(&actions);
    let intents = NSArray::<NSString>::new();
    let identifier = NSString::from_str(key);
    UNNotificationCategory::categoryWithIdentifier_actions_intentIdentifiers_options(
        &identifier,
        &actions,
        &intents,
        UNNotificationCategoryOptions::empty(),
    )
}

fn register_category(center: &UNUserNotificationCenter, known: &Mutex<HashSet<String>>, buttons: &[ToastButton]) -> Option<String> {
    if buttons.is_empty() {
        return None;
    }
    let key = category_key(buttons);
    if lock(known).contains(&key) {
        return Some(key);
    }
    let key_for_block = key.clone();
    let buttons_for_block = buttons.to_vec();
    let (tx, rx) = mpsc::channel();
    let handler = RcBlock::new(move |existing: NonNull<NSSet<UNNotificationCategory>>| {
        let current = unsafe { existing.as_ref() }.to_vec();
        let mut merged: Vec<Retained<UNNotificationCategory>> = current
            .into_iter()
            .filter(|category| category.identifier().to_string() != key_for_block)
            .collect();
        merged.push(make_category(&key_for_block, &buttons_for_block));
        let set = NSSet::from_retained_slice(&merged);
        if let Some(center) = current_center() {
            center.setNotificationCategories(&set);
        }
        let _ = tx.send(());
    });
    center.getNotificationCategoriesWithCompletionHandler(&handler);
    if rx.recv_timeout(SEND_WAIT).is_ok() {
        lock(known).insert(key.clone());
    }
    Some(key)
}

fn answer_within(answer: &mpsc::Receiver<Answer>, patience: Duration) -> Answer {
    answer.recv_timeout(patience).unwrap_or(Answer::Waiting)
}

fn tell(answer: &mpsc::Sender<Answer>, said: Answer, late: impl FnOnce(Answer)) {
    if answer.send(said).is_err() {
        late(said);
    }
}

fn post(center: &UNUserNotificationCenter, shared: &Shared, toast: &PreparedToast) -> Answer {
    let category = register_category(center, &shared.categories, &toast.buttons);
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(&toast.title));
    content.setBody(&NSString::from_str(&toast.body));
    if let Some(category) = category {
        content.setCategoryIdentifier(&NSString::from_str(&category));
    }
    if !toast.silent {
        content.setSound(Some(&UNNotificationSound::defaultSound()));
    }
    if toast.passive && available!(macos = 12.0) {
        content.setInterruptionLevel(UNNotificationInterruptionLevel::Passive);
    }
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(&NSString::from_str(&toast.tag), &content, None);
    let (tx, rx) = mpsc::channel();
    let (tag, turn, emit) = (toast.tag.clone(), toast.turn, Arc::clone(&shared.emit));
    let handler = RcBlock::new(move |error: *mut NSError| {
        let said = if error.is_null() { Answer::Shown } else { Answer::Refused };
        tell(&tx, said, |said| said.event(tag.clone(), turn).into_iter().for_each(|event| emit(event)));
    });
    center.addNotificationRequest_withCompletionHandler(&request, Some(&handler));
    answer_within(&rx, SEND_WAIT)
}

fn take_back(center: &UNUserNotificationCenter, tag: &str) {
    let ids = NSArray::from_retained_slice(&[NSString::from_str(tag)]);
    center.removeDeliveredNotificationsWithIdentifiers(&ids);
    center.removePendingNotificationRequestsWithIdentifiers(&ids);
}

fn next_waiting(pending: &Mutex<PendingAuth>) -> Option<PreparedToast> {
    let mut pending = lock(pending);
    let next = match &mut *pending {
        PendingAuth::Asking(waiting) => {
            let next = waiting.queue.pop_front();
            waiting.going = next.as_ref().map(|toast| Going { tag: toast.tag.clone(), is_closed: false });
            next
        }
        PendingAuth::Idle => None,
    };
    if next.is_none() {
        *pending = PendingAuth::Idle;
    }
    next
}

fn was_closed(pending: &Mutex<PendingAuth>) -> bool {
    match &mut *lock(pending) {
        PendingAuth::Asking(waiting) => waiting.going.take().is_some_and(|going| going.is_closed),
        PendingAuth::Idle => false,
    }
}

fn send_waiting(shared: &Shared, send: impl Fn(&PreparedToast) -> Answer, take_back: impl Fn(&str)) {
    while let Some(toast) = next_waiting(&shared.pending) {
        let answer = send(&toast);
        if was_closed(&shared.pending) {
            take_back(&toast.tag);
        } else if let Some(event) = answer.event(toast.tag, toast.turn) {
            (shared.emit)(event);
        }
    }
}

fn answered(shared: &Arc<Shared>, granted: bool) {
    let theirs = Arc::clone(shared);
    let work = move || {
        autoreleasepool(|_| {
            let center = if granted { current_center() } else { None };
            send_waiting(
                &theirs,
                |toast| center.as_ref().map_or(Answer::Refused, |center| post(center, &theirs, toast)),
                |tag| center.iter().for_each(|center| take_back(center, tag)),
            );
        });
    };
    if thread::Builder::new().name("toasts-waiting".to_owned()).spawn(work).is_err() {
        send_waiting(shared, |_| Answer::Refused, |_| {});
    }
}

fn deliver(
    shared: &Shared,
    toast: PreparedToast,
    status: impl FnOnce() -> Option<UNAuthorizationStatus>,
    ask: impl FnOnce(),
    send: impl FnOnce(&PreparedToast) -> Answer,
) -> Answer {
    let mut pending = lock(&shared.pending);
    if let PendingAuth::Asking(waiting) = &mut *pending {
        let evicted = waiting.put(toast);
        drop(pending);
        if let Some(dropped) = evicted {
            (shared.emit)(BackendEvent::Refused { tag: dropped.tag, turn: dropped.turn });
        }
        return Answer::Waiting;
    }
    drop(pending);
    match status() {
        Some(UNAuthorizationStatus::Authorized | UNAuthorizationStatus::Provisional | UNAuthorizationStatus::Ephemeral) => send(&toast),
        Some(UNAuthorizationStatus::NotDetermined) => {
            *lock(&shared.pending) = PendingAuth::Asking(Waiting { queue: VecDeque::from([toast]), going: None });
            ask();
            Answer::Waiting
        }
        _ => Answer::Refused,
    }
}

impl MacBackend {
    pub(super) fn new(_identity: ToastIdentity, emit: EventSink) -> Self {
        Self {
            delegate: None,
            shared: Arc::new(Shared {
                pending: Mutex::new(PendingAuth::Idle),
                categories: Mutex::new(HashSet::new()),
                emit,
            }),
        }
    }

    fn ensure_delegate(&mut self, center: &UNUserNotificationCenter) {
        if self.delegate.is_some() {
            return;
        }
        let delegate = ToastDelegate::new(Arc::clone(&self.shared.emit));
        center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        self.delegate = Some(delegate);
    }

    fn ask_authorization(&self, center: &UNUserNotificationCenter) {
        let shared = Arc::clone(&self.shared);
        let handler = RcBlock::new(move |granted: Bool, _error: *mut NSError| answered(&shared, granted.as_bool()));
        center.requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound, &handler);
    }
}

impl ToastBackend for MacBackend {
    fn show(&mut self, toast: PreparedToast) -> Answer {
        autoreleasepool(|_| {
            let Some(center) = current_center() else {
                return Answer::Refused;
            };
            self.ensure_delegate(&center);
            deliver(&self.shared, toast, || authorization_status(&center), || self.ask_authorization(&center), |toast| post(&center, &self.shared, toast))
        })
    }

    fn close(&mut self, tag: &str) -> bool {
        let has_waited = match &mut *lock(&self.shared.pending) {
            PendingAuth::Asking(waiting) => waiting.close(tag),
            PendingAuth::Idle => false,
        };
        autoreleasepool(|_| current_center().iter().for_each(|center| take_back(center, tag)));
        has_waited
    }

    fn clear(&mut self) {
        if let PendingAuth::Asking(waiting) = &mut *lock(&self.shared.pending) {
            waiting.clear();
        }
        autoreleasepool(|_| {
            let Some(center) = current_center() else {
                return;
            };
            center.removeAllDeliveredNotifications();
            center.removeAllPendingNotificationRequests();
        });
    }
}

impl Drop for MacBackend {
    fn drop(&mut self) {
        if self.delegate.is_some() {
            autoreleasepool(|_| {
                if let Some(center) = current_center() {
                    center.setDelegate(None);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    fn toast(tag: &str) -> PreparedToast {
        PreparedToast { tag: tag.to_owned(), title: tag.to_owned(), body: String::new(), buttons: Vec::new(), silent: true, passive: false, turn: 0 }
    }

    fn waiting(tags: &[&str]) -> (Arc<Shared>, mpsc::Receiver<BackendEvent>) {
        let (tx, told) = mpsc::channel();
        let tx = Mutex::new(tx);
        let shared = Shared {
            pending: Mutex::new(PendingAuth::Asking(Waiting { queue: tags.iter().map(|tag| toast(tag)).collect(), going: None })),
            categories: Mutex::new(HashSet::new()),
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
}
