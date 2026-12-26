use std::{
    ptr::NonNull,
    sync::{Arc, Mutex, PoisonError, mpsc},
    time::Duration,
};

use app_system_base::{
    Error, Result,
    main_thread::{MainThread, on_main},
};
use block2::RcBlock;
use fuyu_system_integration::notify::{Access, Post, Quiet};
use objc2::{
    AnyThread, DefinedClass, define_class, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject, Bool, NSObject, NSObjectProtocol},
};
use objc2_foundation::{NSArray, NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNNotificationSettings, UNUserNotificationCenter,
};

use super::{Click, Native};

const WAIT: Duration = Duration::from_secs(5);

struct Ivars {
    click: Click,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[ivars = Ivars]
    #[name = "FuyuPluginNotificationDelegate"]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    impl Delegate {
        #[unsafe(method(userNotificationCenter:shouldPresentNotification:))]
        fn present(&self, _: &AnyObject, _: &AnyObject) -> bool {
            true
        }

        #[unsafe(method(userNotificationCenter:didActivateNotification:))]
        fn activated(&self, center: &AnyObject, item: &AnyObject) {
            let id: Option<Retained<NSString>> = unsafe { msg_send![item, identifier] };
            let Some(id) = id else { return };
            let kind: isize = unsafe { msg_send![item, activationType] };
            let index = match kind {
                1 => None,
                2 => Some(0),
                4 => {
                    let action: Option<Retained<AnyObject>> = unsafe { msg_send![item, additionalActivationAction] };
                    let Some(action) = action else { return };
                    let index: Retained<NSString> = unsafe { msg_send![&*action, identifier] };
                    let Ok(index) = index.to_string().parse() else { return };
                    Some(index)
                }
                _ => return,
            };
            (self.ivars().click)(&id.to_string(), index);
            unsafe { let _: () = msg_send![center, removeDeliveredNotification: item]; }
        }
    }
);

unsafe impl Send for Delegate {}
unsafe impl Sync for Delegate {}

pub(super) struct System {
    main: MainThread,
    click: Click,
    delegate: Arc<Mutex<Option<Retained<Delegate>>>>,
}

impl System {
    pub(super) fn new(main: MainThread, click: Click) -> Self {
        Self {
            main,
            click,
            delegate: Arc::default(),
        }
    }
}

fn permission_center() -> Result<Retained<UNUserNotificationCenter>> {
    if NSBundle::mainBundle().bundleIdentifier().is_none() {
        return Err(Error::unsupported(
            "notifications require an application bundle",
        ));
    }
    Ok(UNUserNotificationCenter::currentNotificationCenter())
}

fn center() -> Result<Retained<AnyObject>> {
    let class = AnyClass::get(c"NSUserNotificationCenter")
        .ok_or_else(|| Error::unsupported("notification center unavailable"))?;
    let center: Option<Retained<AnyObject>> =
        unsafe { msg_send![class, defaultUserNotificationCenter] };
    center.ok_or_else(|| Error::unsupported("notification center unavailable"))
}

fn item(tag: &str, post: &Post, image: Option<Vec<u8>>) -> Result<Retained<AnyObject>> {
    let class = AnyClass::get(c"NSUserNotification")
        .ok_or_else(|| Error::unsupported("notifications unavailable"))?;
    let item: Retained<AnyObject> = unsafe { msg_send![class, new] };
    unsafe {
        let _: () = msg_send![&*item, setIdentifier: &*NSString::from_str(tag)];
        let _: () = msg_send![&*item, setTitle: &*NSString::from_str(&post.title)];
        let _: () = msg_send![&*item, setInformativeText: &*NSString::from_str(&post.body)];
        if !post.silent {
            let _: () = msg_send![&*item, setSoundName: &*NSString::from_str("NSUserNotificationDefaultSoundName")];
        }
        if let Some(bytes) = image {
            let data =
                AnyClass::get(c"NSData").ok_or_else(|| Error::unsupported("images unavailable"))?;
            let data: Retained<AnyObject> = msg_send![data,
                dataWithBytes: bytes.as_ptr().cast::<std::ffi::c_void>(), length: bytes.len()
            ];
            let class = AnyClass::get(c"NSImage")
                .ok_or_else(|| Error::unsupported("images unavailable"))?;
            let alloc: objc2::rc::Allocated<AnyObject> = msg_send![class, alloc];
            let image: Option<Retained<AnyObject>> = msg_send![alloc, initWithData: &*data];
            let image = image.ok_or_else(|| Error::not_found("notification image unavailable"))?;
            let _: () = msg_send![&*item, setContentImage: &*image];
        }
        let _: () = msg_send![&*item, setHasActionButton: !post.buttons.is_empty()];
        if let Some(first) = post.buttons.first() {
            let _: () = msg_send![&*item, setActionButtonTitle: &*NSString::from_str(&first.label)];
        }
        if post.buttons.len() > 1 {
            let class = AnyClass::get(c"NSUserNotificationAction")
                .ok_or_else(|| Error::unsupported("additional actions unavailable"))?;
            let mut actions: Vec<Retained<AnyObject>> = Vec::new();
            for (index, button) in post.buttons.iter().enumerate().skip(1) {
                let id = NSString::from_str(&index.to_string());
                let label = NSString::from_str(&button.label);
                actions.push(msg_send![class, actionWithIdentifier: &*id, title: &*label]);
            }
            let buttons = NSArray::from_retained_slice(&actions);
            let _: () = msg_send![&*item, setAdditionalActions: &*buttons];
        }
    }
    Ok(item)
}

fn read_image(path: &str) -> Result<Vec<u8>> {
    use std::{fs::File, io::Read};
    let path = app_system_base::path::from_slash(path);
    let path = path.as_path();
    let failed = |error| app_system_base::place::failed(path, &error);
    let file = File::open(path).map_err(failed)?;
    if !file.metadata().map_err(failed)?.is_file() {
        return Err(Error::invalid("expected an image file"));
    }
    let mut bytes = Vec::new();
    const MAX: u64 = 8 << 20;
    file.take(MAX + 1).read_to_end(&mut bytes).map_err(failed)?;
    if bytes.len() as u64 > MAX {
        return Err(Error::invalid("notification image exceeds 8 MiB"));
    }
    Ok(bytes)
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

    fn show(&self, tag: &str, post: &Post) -> Result<()> {
        let image = post.image.as_deref().map(read_image).transpose()?;
        let (tag, post) = (tag.to_owned(), post.clone());
        let (delegate, click) = (Arc::clone(&self.delegate), Arc::clone(&self.click));
        on_main(&self.main, WAIT, move || {
            let center = center()?;
            let mut current = delegate.lock().unwrap_or_else(PoisonError::into_inner);
            let receiver = current.get_or_insert_with(|| {
                let alloc = Delegate::alloc().set_ivars(Ivars { click });
                unsafe { msg_send![super(alloc), init] }
            });
            let item = item(&tag, &post, image)?;
            unsafe {
                let _: () = msg_send![&*center, setDelegate: &**receiver];
                let _: () = msg_send![&*center, deliverNotification: &*item];
            }
            Ok(())
        })?
    }

    fn close(&self, tag: &str) -> Result<()> {
        let tag = tag.to_owned();
        on_main(&self.main, WAIT, move || {
            let center = center()?;
            let sent: Retained<NSArray<AnyObject>> =
                unsafe { msg_send![&*center, deliveredNotifications] };
            for item in sent.to_vec() {
                let id: Option<Retained<NSString>> = unsafe { msg_send![&*item, identifier] };
                if id.is_some_and(|id| id.to_string() == tag) {
                    unsafe {
                        let _: () = msg_send![&*center, removeDeliveredNotification: &*item];
                    }
                }
            }
            Ok(())
        })?
    }
}
