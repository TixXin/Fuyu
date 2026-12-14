use std::{
    path::Path,
    ptr::NonNull,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Mutex, MutexGuard, OnceLock, PoisonError,
    },
    time::{Duration, Instant},
};

use block2::{Block, RcBlock};
use objc2::{
    define_class, msg_send,
    rc::{autoreleasepool, Retained},
    runtime::{AnyClass, AnyObject, Bool},
    AllocAnyThread,
};
use objc2_foundation::{NSArray, NSObject, NSObjectProtocol, NSString};

use crate::waiting_notices::WaitingNotices;

#[link(name = "UserNotifications", kind = "framework")]
extern "C" {}

const AUTH_SOUND: usize = 1 << 1;
const AUTH_ALERT: usize = 1 << 2;
const PRESENT_SOUND: usize = 1 << 1;
const PRESENT_BANNER: usize = 1 << 4;
const STATUS_NOT_DETERMINED: isize = 0;
const STATUS_AUTHORIZED: isize = 2;
const STATUS_PROVISIONAL: isize = 3;
const SETTING_DISABLED: isize = 1;
const PREVIEWS_ALWAYS: isize = 0;
const AUTH_WAIT: Duration = Duration::from_secs(15);
const SEND_WAIT: Duration = Duration::from_secs(5);
const DEFAULT_ACTION: &str = "com.apple.UNNotificationDefaultActionIdentifier";
const DISMISS_ACTION: &str = "com.apple.UNNotificationDismissActionIdentifier";
const CATEGORY_PREFIX: &str = "fuyu-plugin-actions-";
const KEPT_CATEGORIES: usize = 32;

type OpenCallback = Box<dyn Fn(String) + Send + Sync>;
type ActionCallback = Box<dyn Fn(String, Option<String>) + Send + Sync>;
type Buttons = Vec<(String, String)>;

struct Notice {
    tag: String,
    title: String,
    body: String,
    actions: Buttons,
    silent: bool,
}

static WAITING: Mutex<WaitingNotices<Notice>> = Mutex::new(WaitingNotices::new());
static ON_OPEN: Mutex<Option<OpenCallback>> = Mutex::new(None);
static ON_PLUGIN_ACTION: Mutex<Option<(String, ActionCallback)>> = Mutex::new(None);
static CATEGORIES: Mutex<Vec<(String, Buttons)>> = Mutex::new(Vec::new());
static DELEGATE: OnceLock<DelegateSlot> = OnceLock::new();
static DELEGATE_ATTACHED: AtomicBool = AtomicBool::new(false);

struct DelegateSlot(Retained<NotificationDelegate>);

unsafe impl Send for DelegateSlot {}
unsafe impl Sync for DelegateSlot {}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "FuyuAgentNotificationDelegate"]
    struct NotificationDelegate;

    unsafe impl NSObjectProtocol for NotificationDelegate {}

    impl NotificationDelegate {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &AnyObject,
            _notification: &AnyObject,
            completion_handler: &Block<dyn Fn(usize)>,
        ) {
            completion_handler.call((PRESENT_BANNER | PRESENT_SOUND,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive_response(
            &self,
            _center: &AnyObject,
            response: &AnyObject,
            completion_handler: &Block<dyn Fn()>,
        ) {
            if let Some(tag) = response_identifier(response) {
                let plugin = ON_PLUGIN_ACTION.lock().unwrap_or_else(PoisonError::into_inner);
                match plugin.as_ref() {
                    Some((prefix, callback)) if tag.starts_with(prefix.as_str()) => {
                        let action = response_action(response);
                        if action.as_deref() != Some(DISMISS_ACTION) {
                            callback(tag, action.filter(|action| action != DEFAULT_ACTION));
                        }
                    }
                    _ => {
                        drop(plugin);
                        let guard = ON_OPEN.lock().unwrap_or_else(PoisonError::into_inner);
                        if let Some(callback) = guard.as_ref() {
                            callback(tag);
                        }
                    }
                }
            }
            completion_handler.call(());
        }
    }
);

impl NotificationDelegate {
    fn new() -> Retained<Self> {
        unsafe { msg_send![Self::alloc(), init] }
    }
}

fn response_identifier(response: &AnyObject) -> Option<String> {
    let notification: Option<Retained<AnyObject>> = unsafe { msg_send![response, notification] };
    let request: Option<Retained<AnyObject>> = unsafe { msg_send![&*notification?, request] };
    let identifier: Option<Retained<NSString>> = unsafe { msg_send![&*request?, identifier] };
    identifier.map(|value| value.to_string()).filter(|value| !value.is_empty())
}

fn response_action(response: &AnyObject) -> Option<String> {
    let identifier: Option<Retained<NSString>> = unsafe { msg_send![response, actionIdentifier] };
    identifier.map(|value| value.to_string()).filter(|value| !value.is_empty())
}

pub fn is_app_bundle_path(path: &Path) -> bool {
    let mut saw_macos = false;
    let mut saw_contents = false;
    for component in path.components().rev() {
        let name = component.as_os_str().to_string_lossy();
        if !saw_macos {
            if name == "MacOS" {
                saw_macos = true;
            }
            continue;
        }
        if !saw_contents {
            if name == "Contents" {
                saw_contents = true;
                continue;
            }
            return false;
        }
        return name.ends_with(".app");
    }
    false
}

fn in_app_bundle() -> bool {
    let exe_in_bundle = std::env::current_exe().ok().is_some_and(|path| is_app_bundle_path(&path));
    if !exe_in_bundle {
        return false;
    }
    let Some(bundle_cls) = AnyClass::get(c"NSBundle") else {
        return false;
    };
    let bundle: Option<Retained<AnyObject>> = unsafe { msg_send![bundle_cls, mainBundle] };
    let Some(bundle) = bundle else {
        return false;
    };
    let identifier: Option<Retained<NSString>> = unsafe { msg_send![&*bundle, bundleIdentifier] };
    identifier.is_some_and(|id| !id.to_string().is_empty())
}

fn current_center() -> Option<Retained<AnyObject>> {
    if !in_app_bundle() {
        return None;
    }
    let cls = AnyClass::get(c"UNUserNotificationCenter")?;
    unsafe { msg_send![cls, currentNotificationCenter] }
}

fn attach_delegate(center: &AnyObject) {
    if DELEGATE_ATTACHED.swap(true, Ordering::SeqCst) {
        return;
    }
    let slot = DELEGATE.get_or_init(|| DelegateSlot(NotificationDelegate::new()));
    let delegate: &NotificationDelegate = &slot.0;
    unsafe {
        let _: () = msg_send![center, setDelegate: delegate];
    }
}

pub fn install_delegate(on_open: impl Fn(String) + Send + Sync + 'static) {
    autoreleasepool(|_| {
        *ON_OPEN.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(on_open));
        if let Some(center) = current_center() {
            attach_delegate(&center);
        }
    });
}

fn authorization_status(center: &AnyObject) -> Option<isize> {
    let (sender, receiver) = mpsc::channel();
    let handler = RcBlock::new(move |settings: *mut AnyObject| {
        let status = NonNull::new(settings).map(|ptr| unsafe {
            let status: isize = msg_send![ptr.as_ptr(), authorizationStatus];
            status
        });
        let _ = sender.send(status);
    });
    unsafe {
        let _: () = msg_send![center, getNotificationSettingsWithCompletionHandler: &*handler];
    }
    receiver.recv_timeout(SEND_WAIT).ok().flatten()
}

fn waiting() -> MutexGuard<'static, WaitingNotices<Notice>> {
    WAITING.lock().unwrap_or_else(PoisonError::into_inner)
}

fn post_waiting() {
    let spawned = std::thread::Builder::new().name("fuyu-late-notices".into()).spawn(|| {
        autoreleasepool(|_| {
            let Some(center) = current_center() else {
                return;
            };
            let notices = waiting().take_fresh(Instant::now());
            for notice in &notices {
                post(&center, notice);
            }
        });
    });
    if let Err(error) = spawned {
        eprintln!("could not show the notifications that waited for permission: {error}");
    }
}

fn request_authorization(center: &AnyObject) -> bool {
    let (sender, receiver) = mpsc::channel();
    let handler = RcBlock::new(move |granted: Bool, _error: *mut AnyObject| {
        let granted = granted.as_bool();
        let _ = sender.send(granted);
        if granted {
            post_waiting();
        } else {
            waiting().take_fresh(Instant::now());
        }
    });
    unsafe {
        let _: () = msg_send![
            center,
            requestAuthorizationWithOptions: AUTH_ALERT | AUTH_SOUND,
            completionHandler: &*handler
        ];
    }
    receiver.recv_timeout(AUTH_WAIT).unwrap_or(false)
}

fn ensure_authorized(center: &AnyObject) -> bool {
    match authorization_status(center) {
        Some(STATUS_AUTHORIZED | STATUS_PROVISIONAL) => true,
        Some(STATUS_NOT_DETERMINED) => request_authorization(center),
        _ => false,
    }
}

pub fn notify(tag: &str, title: &str, body: &str, on_open: impl Fn(String) + Send + Sync + 'static) -> bool {
    *ON_OPEN.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(on_open));
    deliver(tag, title, body, &[], false)
}

pub fn install_plugin_handler(prefix: &str, on_action: impl Fn(String, Option<String>) + Send + Sync + 'static) {
    *ON_PLUGIN_ACTION.lock().unwrap_or_else(PoisonError::into_inner) = Some((prefix.to_owned(), Box::new(on_action)));
}

pub fn show_plugin(tag: &str, title: &str, body: &str, actions: &[(String, String)], silent: bool) -> bool {
    deliver(tag, title, body, actions, silent)
}

pub fn authorized() -> bool {
    autoreleasepool(|_| {
        current_center()
            .and_then(|center| authorization_status(&center))
            .is_some_and(|status| matches!(status, STATUS_AUTHORIZED | STATUS_PROVISIONAL))
    })
}

pub fn ask_for_access() -> bool {
    autoreleasepool(|_| current_center().is_some_and(|center| ensure_authorized(&center)))
}

fn lock_screen_preview_allowed(lock_screen_setting: isize, show_previews_setting: isize) -> bool {
    lock_screen_setting != SETTING_DISABLED && show_previews_setting == PREVIEWS_ALWAYS
}

pub fn lock_screen_shows_content() -> bool {
    autoreleasepool(|_| {
        let Some(center) = current_center() else {
            return false;
        };
        let (sender, receiver) = mpsc::channel();
        let handler = RcBlock::new(move |settings: *mut AnyObject| {
            let allowed = NonNull::new(settings).map(|ptr| unsafe {
                let lock_screen: isize = msg_send![ptr.as_ptr(), lockScreenSetting];
                let previews: isize = msg_send![ptr.as_ptr(), showPreviewsSetting];
                lock_screen_preview_allowed(lock_screen, previews)
            });
            let _ = sender.send(allowed);
        });
        unsafe {
            let _: () = msg_send![&*center, getNotificationSettingsWithCompletionHandler: &*handler];
        }
        receiver.recv_timeout(SEND_WAIT).ok().flatten().unwrap_or(false)
    })
}

pub fn remove(tag: &str) -> bool {
    waiting().take(tag);
    autoreleasepool(|_| {
        let Some(center) = current_center() else {
            return false;
        };
        let ids = NSArray::from_retained_slice(&[NSString::from_str(tag)]);
        unsafe {
            let _: () = msg_send![&*center, removeDeliveredNotificationsWithIdentifiers: &*ids];
            let _: () = msg_send![&*center, removePendingNotificationRequestsWithIdentifiers: &*ids];
        }
        true
    })
}

pub fn category_key(actions: &[(String, String)]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for (id, title) in actions {
        for byte in id.bytes().chain([0]).chain(title.bytes()).chain([1]) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{CATEGORY_PREFIX}{hash:016x}")
}

fn make_category(key: &str, actions: &[(String, String)]) -> Option<Retained<AnyObject>> {
    let action_cls = AnyClass::get(c"UNNotificationAction")?;
    let category_cls = AnyClass::get(c"UNNotificationCategory")?;
    let mut buttons: Vec<Retained<AnyObject>> = Vec::new();
    for (id, title) in actions {
        let ns_id = NSString::from_str(id);
        let ns_title = NSString::from_str(title);
        let button: Option<Retained<AnyObject>> = unsafe { msg_send![action_cls, actionWithIdentifier: &*ns_id, title: &*ns_title, options: 0usize] };
        buttons.push(button?);
    }
    let buttons = NSArray::from_retained_slice(&buttons);
    let intents: Retained<NSArray<AnyObject>> = NSArray::new();
    let ns_key = NSString::from_str(key);
    unsafe { msg_send![category_cls, categoryWithIdentifier: &*ns_key, actions: &*buttons, intentIdentifiers: &*intents, options: 0usize] }
}

fn register_category(center: &AnyObject, actions: &[(String, String)]) -> Option<String> {
    if actions.is_empty() {
        return None;
    }
    let key = category_key(actions);
    let mut kept = CATEGORIES.lock().unwrap_or_else(PoisonError::into_inner);
    if kept.iter().any(|(known, _)| known == &key) {
        return Some(key);
    }
    if kept.len() >= KEPT_CATEGORIES {
        kept.remove(0);
    }
    kept.push((key.clone(), actions.to_vec()));
    let categories: Vec<Retained<AnyObject>> = kept.iter().filter_map(|(known, buttons)| make_category(known, buttons)).collect();
    let set_cls = AnyClass::get(c"NSSet")?;
    let categories = NSArray::from_retained_slice(&categories);
    let set: Option<Retained<AnyObject>> = unsafe { msg_send![set_cls, setWithArray: &*categories] };
    let set = set?;
    unsafe {
        let _: () = msg_send![center, setNotificationCategories: &*set];
    }
    Some(key)
}

fn deliver(tag: &str, title: &str, body: &str, actions: &[(String, String)], silent: bool) -> bool {
    autoreleasepool(|_| {
        let Some(center) = current_center() else {
            return false;
        };
        attach_delegate(&center);
        let notice = Notice { tag: tag.to_owned(), title: title.to_owned(), body: body.to_owned(), actions: actions.to_vec(), silent };
        match authorization_status(&center) {
            Some(STATUS_AUTHORIZED | STATUS_PROVISIONAL) => post(&center, &notice),
            Some(STATUS_NOT_DETERMINED) => {
                waiting().keep(tag, notice, Instant::now());
                if !request_authorization(&center) {
                    return false;
                }
                let mine = waiting().take(tag);
                mine.is_none_or(|notice| post(&center, &notice))
            }
            _ => false,
        }
    })
}

fn post(center: &AnyObject, notice: &Notice) -> bool {
    let category = register_category(center, &notice.actions);
    let Some(content_cls) = AnyClass::get(c"UNMutableNotificationContent") else {
        return false;
    };
    let Some(request_cls) = AnyClass::get(c"UNNotificationRequest") else {
        return false;
    };
    let content: Option<Retained<AnyObject>> = unsafe { msg_send![content_cls, new] };
    let Some(content) = content else {
        return false;
    };
    let ns_title = NSString::from_str(&notice.title);
    let ns_body = NSString::from_str(&notice.body);
    let ns_tag = NSString::from_str(&notice.tag);
    unsafe {
        let _: () = msg_send![&*content, setTitle: &*ns_title];
        let _: () = msg_send![&*content, setBody: &*ns_body];
        if let Some(category) = category {
            let ns_category = NSString::from_str(&category);
            let _: () = msg_send![&*content, setCategoryIdentifier: &*ns_category];
        }
        if !notice.silent {
            if let Some(sound_cls) = AnyClass::get(c"UNNotificationSound") {
                let sound: Option<Retained<AnyObject>> = msg_send![sound_cls, defaultSound];
                if let Some(sound) = sound {
                    let _: () = msg_send![&*content, setSound: &*sound];
                }
            }
        }
    }
    let null_trigger: *const AnyObject = std::ptr::null();
    let request: Option<Retained<AnyObject>> = unsafe {
        msg_send![
            request_cls,
            requestWithIdentifier: &*ns_tag,
            content: &*content,
            trigger: null_trigger
        ]
    };
    let Some(request) = request else {
        return false;
    };
    let (sender, receiver) = mpsc::channel();
    let handler = RcBlock::new(move |error: *mut AnyObject| {
        let _ = sender.send(error.is_null());
    });
    unsafe {
        let _: () = msg_send![center, addNotificationRequest: &*request, withCompletionHandler: &*handler];
    }
    receiver.recv_timeout(SEND_WAIT).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::{category_key, is_app_bundle_path, lock_screen_preview_allowed, notify, show_plugin};
    use std::path::Path;

    #[test]
    fn recognizes_executables_inside_an_app_bundle() {
        assert!(is_app_bundle_path(Path::new("/Applications/Fuyu.app/Contents/MacOS/fuyu")));
        assert!(is_app_bundle_path(Path::new("/Users/me/Fuyu.app/Contents/MacOS/fuyu")));
        assert!(!is_app_bundle_path(Path::new("/Users/me/Fuyu/src/desktop/tauri/target/debug/fuyu")));
        assert!(!is_app_bundle_path(Path::new("/tmp/Contents/MacOS/fuyu")));
        assert!(!is_app_bundle_path(Path::new("/Applications/Fuyu.app/fuyu")));
    }

    #[test]
    fn returns_false_without_crashing_outside_an_app_bundle() {
        assert!(!notify("claude:1", "Claude", "Waiting", |_| {}));
        assert!(!show_plugin("fuyu-plugin-1", "Build", "Done", &[("open".into(), "Open".into())], true));
    }

    #[test]
    fn the_same_buttons_share_one_category_and_different_buttons_do_not() {
        let open = [("open".to_owned(), "Open".to_owned())];
        let two = [("open".to_owned(), "Open".to_owned()), ("later".to_owned(), "Later".to_owned())];
        assert_eq!(category_key(&open), category_key(&open.clone()));
        assert_ne!(category_key(&open), category_key(&two));
        assert_ne!(category_key(&[("ab".into(), "c".into())]), category_key(&[("a".into(), "bc".into())]));
        assert!(category_key(&open).starts_with("fuyu-plugin-actions-"));
    }

    #[test]
    fn lock_screen_content_shows_only_when_previews_are_always_and_lock_screen_is_not_disabled() {
        assert!(lock_screen_preview_allowed(2, 0));
        assert!(lock_screen_preview_allowed(0, 0));
        assert!(!lock_screen_preview_allowed(1, 0));
        assert!(!lock_screen_preview_allowed(2, 1));
        assert!(!lock_screen_preview_allowed(2, 2));
    }
}
