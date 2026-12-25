use std::{
    collections::{HashSet, VecDeque},
    ptr::NonNull,
    sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc},
    thread,
    time::Duration,
};

use block2::{DynBlock, RcBlock};
use objc2::{
    AnyThread, DefinedClass, define_class, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{Bool, ProtocolObject},
};
use objc2_foundation::{NSArray, NSBundle, NSError, NSObject, NSObjectProtocol, NSSet, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNMutableNotificationContent, UNNotification, UNNotificationAction, UNNotificationActionOptions,
    UNNotificationCategory, UNNotificationCategoryOptions, UNNotificationDefaultActionIdentifier, UNNotificationDismissActionIdentifier,
    UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse, UNNotificationSettings, UNNotificationSound,
    UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};

use super::{
    BackendEvent, EventSink, ToastBackend, ToastButton, ToastIdentity,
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
            _notification: &UNNotification,
            completion_handler: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            completion_handler.call((
                UNNotificationPresentationOptions::Banner
                    | UNNotificationPresentationOptions::List
                    | UNNotificationPresentationOptions::Sound,
            ));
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

enum PendingAuth {
    Idle,
    Asking(VecDeque<PreparedToast>),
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

fn post(center: &UNUserNotificationCenter, known_categories: &Mutex<HashSet<String>>, toast: &PreparedToast) -> bool {
    let category = register_category(center, known_categories, &toast.buttons);
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(&toast.title));
    content.setBody(&NSString::from_str(&toast.body));
    if let Some(category) = category {
        content.setCategoryIdentifier(&NSString::from_str(&category));
    }
    if !toast.silent {
        content.setSound(Some(&UNNotificationSound::defaultSound()));
    }
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(&NSString::from_str(&toast.tag), &content, None);
    let (tx, rx) = mpsc::channel();
    let handler = RcBlock::new(move |error: *mut NSError| {
        let _ = tx.send(error.is_null());
    });
    center.addNotificationRequest_withCompletionHandler(&request, Some(&handler));
    rx.recv_timeout(SEND_WAIT).unwrap_or(false)
}

fn next_waiting(pending: &Mutex<PendingAuth>) -> Option<PreparedToast> {
    let mut pending = lock(pending);
    let next = match &mut *pending {
        PendingAuth::Asking(queue) => queue.pop_front(),
        PendingAuth::Idle => None,
    };
    if next.is_none() {
        *pending = PendingAuth::Idle;
    }
    next
}

fn send_waiting(shared: &Shared, send: impl Fn(&PreparedToast) -> bool) {
    while let Some(toast) = next_waiting(&shared.pending) {
        if !send(&toast) {
            (shared.emit)(BackendEvent::Refused { tag: toast.tag });
        }
    }
}

fn answered(shared: &Arc<Shared>, granted: bool) {
    let theirs = Arc::clone(shared);
    let work = move || {
        autoreleasepool(|_| {
            let center = if granted { current_center() } else { None };
            send_waiting(&theirs, |toast| center.as_ref().is_some_and(|center| post(center, &theirs.categories, toast)));
        });
    };
    if thread::Builder::new().name("toasts-waiting".to_owned()).spawn(work).is_err() {
        send_waiting(shared, |_| false);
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

    fn ask_authorization(&self, center: &UNUserNotificationCenter, first: PreparedToast) {
        *lock(&self.shared.pending) = PendingAuth::Asking(VecDeque::from([first]));
        let shared = Arc::clone(&self.shared);
        let handler = RcBlock::new(move |granted: Bool, _error: *mut NSError| answered(&shared, granted.as_bool()));
        center.requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound, &handler);
    }
}

impl ToastBackend for MacBackend {
    fn show(&mut self, toast: PreparedToast) -> bool {
        autoreleasepool(|_| {
            let Some(center) = current_center() else {
                return false;
            };
            self.ensure_delegate(&center);
            {
                let mut pending = lock(&self.shared.pending);
                if let PendingAuth::Asking(queue) = &mut *pending {
                    queue.retain(|item| item.tag != toast.tag);
                    let evicted = if queue.len() >= MAX_WAITING { queue.pop_front() } else { None };
                    queue.push_back(toast);
                    drop(pending);
                    if let Some(dropped) = evicted {
                        (self.shared.emit)(BackendEvent::Refused { tag: dropped.tag });
                    }
                    return true;
                }
            }
            match authorization_status(&center) {
                Some(UNAuthorizationStatus::Authorized | UNAuthorizationStatus::Provisional | UNAuthorizationStatus::Ephemeral) => {
                    post(&center, &self.shared.categories, &toast)
                }
                Some(UNAuthorizationStatus::NotDetermined) => {
                    self.ask_authorization(&center, toast);
                    true
                }
                _ => false,
            }
        })
    }

    fn close(&mut self, tag: &str) {
        if let PendingAuth::Asking(queue) = &mut *lock(&self.shared.pending) {
            queue.retain(|item| item.tag != tag);
        }
        autoreleasepool(|_| {
            let Some(center) = current_center() else {
                return;
            };
            let ids = NSArray::from_retained_slice(&[NSString::from_str(tag)]);
            center.removeDeliveredNotificationsWithIdentifiers(&ids);
            center.removePendingNotificationRequestsWithIdentifiers(&ids);
        });
    }

    fn clear(&mut self) {
        if let PendingAuth::Asking(queue) = &mut *lock(&self.shared.pending) {
            queue.clear();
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
        PreparedToast { tag: tag.to_owned(), title: tag.to_owned(), body: String::new(), buttons: Vec::new(), silent: true }
    }

    fn waiting(tags: &[&str]) -> (Arc<Shared>, mpsc::Receiver<String>) {
        let (tx, refused) = mpsc::channel();
        let tx = Mutex::new(tx);
        let shared = Shared {
            pending: Mutex::new(PendingAuth::Asking(tags.iter().map(|tag| toast(tag)).collect())),
            categories: Mutex::new(HashSet::new()),
            emit: Arc::new(move |event| {
                if let BackendEvent::Refused { tag } = event {
                    lock(&tx).send(tag).unwrap();
                }
            }),
        };
        (Arc::new(shared), refused)
    }

    #[test]
    fn what_waited_for_the_answer_goes_out_in_order_with_what_came_meanwhile() {
        let (shared, refused) = waiting(&["one", "two", "three"]);
        let sent = RefCell::new(Vec::new());
        send_waiting(&shared, |toast| {
            sent.borrow_mut().push(toast.tag.clone());
            if toast.tag == "one"
                && let PendingAuth::Asking(queue) = &mut *lock(&shared.pending)
            {
                queue.retain(|item| item.tag != "two");
                queue.push_back(self::toast("late"));
            }
            toast.tag != "three"
        });
        assert_eq!(sent.into_inner(), ["one", "three", "late"]);
        assert_eq!(refused.try_iter().collect::<Vec<_>>(), ["three"]);
        assert!(matches!(&*lock(&shared.pending), PendingAuth::Idle));
    }

    #[test]
    fn the_answer_is_never_worked_on_in_the_callback_and_a_no_hands_everything_back() {
        let (shared, refused) = waiting(&["one", "two"]);
        let held = lock(&shared.pending);
        answered(&shared, false);
        assert!(refused.recv_timeout(Duration::from_millis(100)).is_err());
        drop(held);
        let back: Vec<String> = (0..2).map(|_| refused.recv_timeout(Duration::from_secs(5)).unwrap()).collect();
        assert_eq!(back, ["one", "two"]);
    }
}
