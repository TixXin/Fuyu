use std::sync::{Mutex, PoisonError};

use block2::DynBlock;
use objc2::{
    AnyThread, DefinedClass, available, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, NSObjectProtocol, ProtocolObject, Sel},
    sel,
};
use objc2_user_notifications::{
    UNNotification, UNNotificationDefaultActionIdentifier, UNNotificationDismissActionIdentifier,
    UNNotificationInterruptionLevel, UNNotificationPresentationOptions, UNNotificationResponse,
    UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};

use super::{Click, HOSTS, OURS};

type Other = Retained<ProtocolObject<dyn UNUserNotificationCenterDelegate>>;

pub(super) struct Ivars {
    click: Click,
    previous: Mutex<Option<Other>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[ivars = Ivars]
    #[name = "FuyuPluginNotificationDelegate"]
    pub(super) struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn present(
            &self,
            center: &UNUserNotificationCenter,
            notification: &UNNotification,
            completion: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            let request = notification.request();
            let asked = sel!(userNotificationCenter:willPresentNotification:withCompletionHandler:);
            if let Some(other) = self.host(&request.identifier().to_string(), asked) {
                other.userNotificationCenter_willPresentNotification_withCompletionHandler(
                    center,
                    notification,
                    completion,
                );
                return;
            }
            let passive = available!(macos = 12.0)
                && request.content().interruptionLevel() == UNNotificationInterruptionLevel::Passive;
            let mut options = UNNotificationPresentationOptions::List;
            if !passive {
                options |= UNNotificationPresentationOptions::Banner
                    | UNNotificationPresentationOptions::Sound;
            }
            completion.call((options,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn activated(
            &self,
            center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            completion: &DynBlock<dyn Fn()>,
        ) {
            let id = response.notification().request().identifier().to_string();
            let asked =
                sel!(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:);
            if let Some(other) = self.host(&id, asked) {
                other.userNotificationCenter_didReceiveNotificationResponse_withCompletionHandler(
                    center, response, completion,
                );
                return;
            }
            if let Some(tag) = id.strip_prefix(OURS) {
                let pressed = response.actionIdentifier().to_string();
                if pressed == unsafe { UNNotificationDefaultActionIdentifier }.to_string() {
                    (self.ivars().click)(tag, None);
                } else if pressed != unsafe { UNNotificationDismissActionIdentifier }.to_string()
                    && let Ok(index) = pressed.parse()
                {
                    (self.ivars().click)(tag, Some(index));
                }
            }
            completion.call(());
        }
    }
);

unsafe impl Send for Delegate {}
unsafe impl Sync for Delegate {}

impl Delegate {
    pub(super) fn new(click: Click) -> Retained<Self> {
        let ivars = Ivars {
            click,
            previous: Mutex::default(),
        };
        let this = Self::alloc().set_ivars(ivars);
        unsafe { msg_send![super(this), init] }
    }

    pub(super) fn follow(&self, previous: Option<Other>) {
        *self
            .ivars()
            .previous
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = previous;
    }

    fn host(&self, id: &str, asked: Sel) -> Option<Other> {
        if !id.starts_with(HOSTS) {
            return None;
        }
        let previous = self
            .ivars()
            .previous
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        previous.filter(|other| other.respondsToSelector(asked))
    }
}
