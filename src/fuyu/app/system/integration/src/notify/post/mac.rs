mod delegate;
mod image;

use std::{
    collections::HashSet,
    hash::{DefaultHasher, Hash, Hasher},
    ptr::NonNull,
    sync::{Arc, Mutex, PoisonError, mpsc},
    time::Duration,
};

use app_system_base::{Error, Result, main_thread::MainThread};
use block2::RcBlock;
use fuyu_system_integration::notify::{Access, Button, Post, Quiet};
use objc2::{
    available, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{Bool, ProtocolObject},
};
use objc2_foundation::{NSArray, NSBundle, NSError, NSSet, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNMutableNotificationContent, UNNotification,
    UNNotificationAction, UNNotificationActionOptions, UNNotificationCategory,
    UNNotificationCategoryOptions, UNNotificationInterruptionLevel, UNNotificationRequest,
    UNNotificationSettings, UNNotificationSound, UNUserNotificationCenter,
};

use self::delegate::Delegate;
use super::{Click, Native};

const WAIT: Duration = Duration::from_secs(5);
const OURS: &str = "plugin-";
const HOSTS: &str = "fuyu-";
const ACTIONS: &str = "plugin-actions-";
const MOST_CATEGORIES: usize = 128;

pub(super) struct System {
    click: Click,
    delegate: Arc<Mutex<Option<Retained<Delegate>>>>,
}

impl System {
    pub(super) fn new(_: MainThread, click: Click) -> Self {
        Self {
            click,
            delegate: Arc::default(),
        }
    }

    fn listen(&self, center: &UNUserNotificationCenter) {
        let mut held = self.delegate.lock().unwrap_or_else(PoisonError::into_inner);
        let mine = held.get_or_insert_with(|| Delegate::new(Arc::clone(&self.click)));
        let wanted = ProtocolObject::from_ref(&**mine);
        let current = center.delegate();
        if current.as_ref().is_some_and(|now| std::ptr::eq(&**now, wanted)) {
            return;
        }
        mine.follow(current);
        center.setDelegate(Some(wanted));
    }
}

fn named(tag: &str) -> String {
    format!("{OURS}{tag}")
}

fn permission_center() -> Result<Retained<UNUserNotificationCenter>> {
    if NSBundle::mainBundle().bundleIdentifier().is_none() {
        return Err(Error::unsupported(
            "notifications require an application bundle",
        ));
    }
    Ok(UNUserNotificationCenter::currentNotificationCenter())
}

fn action(index: usize, label: &str) -> Retained<UNNotificationAction> {
    UNNotificationAction::actionWithIdentifier_title_options(
        &NSString::from_str(&index.to_string()),
        &NSString::from_str(label),
        UNNotificationActionOptions::empty(),
    )
}

fn make_category(name: &str, labels: &[String]) -> Retained<UNNotificationCategory> {
    let actions: Vec<_> = labels
        .iter()
        .enumerate()
        .map(|(index, label)| action(index, label))
        .collect();
    UNNotificationCategory::categoryWithIdentifier_actions_intentIdentifiers_options(
        &NSString::from_str(name),
        &NSArray::from_retained_slice(&actions),
        &NSArray::<NSString>::new(),
        UNNotificationCategoryOptions::empty(),
    )
}

fn category(center: &UNUserNotificationCenter, buttons: &[Button]) -> Result<Option<String>> {
    if buttons.is_empty() {
        return Ok(None);
    }
    let labels: Vec<String> = buttons.iter().map(|button| button.label.clone()).collect();
    let mut hash = DefaultHasher::new();
    labels.hash(&mut hash);
    let name = format!("{ACTIONS}{:016x}", hash.finish());
    let (tx, rx) = mpsc::channel();
    let key = name.clone();
    let handler = RcBlock::new(move |existing: NonNull<NSSet<UNNotificationCategory>>| {
        let mut kept = unsafe { existing.as_ref() }.to_vec();
        kept.retain(|category| category.identifier().to_string() != key);
        let ours = |category: &Retained<UNNotificationCategory>| {
            category.identifier().to_string().starts_with(ACTIONS)
        };
        if kept.iter().filter(|category| ours(category)).count() >= MOST_CATEGORIES {
            kept.retain(|category| !ours(category));
        }
        kept.push(make_category(&key, &labels));
        if let Ok(center) = permission_center() {
            center.setNotificationCategories(&NSSet::from_retained_slice(&kept));
        }
        let _ = tx.send(());
    });
    center.getNotificationCategoriesWithCompletionHandler(&handler);
    rx.recv_timeout(WAIT)
        .map_err(|_| Error::timeout("notification buttons"))?;
    Ok(Some(name))
}

fn take_back(center: &UNUserNotificationCenter, tag: &str) {
    let ids = NSArray::from_retained_slice(&[NSString::from_str(&named(tag))]);
    center.removeDeliveredNotificationsWithIdentifiers(&ids);
    center.removePendingNotificationRequestsWithIdentifiers(&ids);
}

pub fn notification_access() -> Option<Access> {
    if objc2::MainThreadMarker::new().is_some() {
        return None;
    }
    settings().ok().map(|settings| settings.access)
}

fn settings() -> Result<Quiet> {
    autoreleasepool(|_| {
        let center = permission_center()?;
        let (tx, rx) = mpsc::channel();
        let handler = RcBlock::new(move |settings: NonNull<UNNotificationSettings>| {
            let settings = unsafe { settings.as_ref() };
            let access = match settings.authorizationStatus() {
                UNAuthorizationStatus::Authorized
                | UNAuthorizationStatus::Provisional
                | UNAuthorizationStatus::Ephemeral => Access::Allowed,
                UNAuthorizationStatus::NotDetermined => Access::Undecided,
                UNAuthorizationStatus::Denied => Access::Denied,
                _ => Access::Unsupported,
            };
            let lock: isize = unsafe { msg_send![settings, lockScreenSetting] };
            let previews: isize = unsafe { msg_send![settings, showPreviewsSetting] };
            let _ = tx.send(Quiet {
                access,
                quiet: None,
                hide_locked: Some(lock == 1 || previews != 0),
            });
        });
        center.getNotificationSettingsWithCompletionHandler(&handler);
        rx.recv_timeout(WAIT)
            .map_err(|_| Error::timeout("notification settings"))
    })
}

impl Native for System {
    fn state(&self) -> Result<Quiet> {
        settings()
    }

    fn locked(&self) -> Option<bool> {
        app_system_machine::power::is_locked().ok()
    }

    fn words_when_locked(&self) -> bool {
        false
    }

    fn authorize(&self) -> Result<bool> {
        autoreleasepool(|_| {
            let center = permission_center()?;
            let (tx, rx) = mpsc::channel();
            let handler = RcBlock::new(move |granted: Bool, _: *mut NSError| {
                let _ = tx.send(granted.as_bool());
            });
            center.requestAuthorizationWithOptions_completionHandler(
                UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
                &handler,
            );
            rx.recv_timeout(Duration::from_secs(270))
                .map_err(|_| Error::timeout("notification access"))
        })
    }

    fn show(&self, tag: &str, post: &Post, passive: bool) -> Result<()> {
        autoreleasepool(|_| {
            let center = permission_center()?;
            self.listen(&center);
            let content = UNMutableNotificationContent::new();
            content.setTitle(&NSString::from_str(&post.title));
            content.setBody(&NSString::from_str(&post.body));
            if let Some(name) = category(&center, &post.buttons)? {
                content.setCategoryIdentifier(&NSString::from_str(&name));
            }
            if let Some(path) = &post.image {
                let attached = image::attachment(tag, path)?;
                content.setAttachments(&NSArray::from_retained_slice(&[attached]));
            }
            if !post.silent && !passive {
                content.setSound(Some(&UNNotificationSound::defaultSound()));
            }
            if passive && available!(macos = 12.0) {
                content.setInterruptionLevel(UNNotificationInterruptionLevel::Passive);
            }
            let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
                &NSString::from_str(&named(tag)),
                &content,
                None,
            );
            let (tx, rx) = mpsc::channel();
            let handler = RcBlock::new(move |error: *mut NSError| {
                let _ = tx.send(error.is_null());
            });
            center.addNotificationRequest_withCompletionHandler(&request, Some(&handler));
            match rx.recv_timeout(WAIT) {
                Ok(true) => Ok(()),
                Ok(false) => Err(Error::failed("the system refused the notification")),
                Err(_) => {
                    take_back(&center, tag);
                    Err(Error::timeout("notification delivery"))
                }
            }
        })
    }

    fn close(&self, tag: &str) -> Result<()> {
        autoreleasepool(|_| {
            let center = permission_center()?;
            take_back(&center, tag);
            Ok(())
        })
    }

    fn present(&self) -> Result<HashSet<String>> {
        autoreleasepool(|_| {
            let center = permission_center()?;
            let (tx, rx) = mpsc::channel::<HashSet<String>>();
            let handler = RcBlock::new(move |shown: NonNull<NSArray<UNNotification>>| {
                let shown = unsafe { shown.as_ref() }.iter();
                let ids = shown.map(|one| one.request().identifier().to_string());
                let tags = ids.filter_map(|id| id.strip_prefix(OURS).map(str::to_owned));
                let _ = tx.send(tags.collect());
            });
            center.getDeliveredNotificationsWithCompletionHandler(&handler);
            rx.recv_timeout(WAIT)
                .map_err(|_| Error::timeout("delivered notifications"))
        })
    }
}
