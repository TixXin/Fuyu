use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, OnceLock, PoisonError,
};

use objc2::{
    define_class, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Bool},
    sel, AllocAnyThread,
};
use objc2_app_kit::{
    NSApplicationActivationOptions, NSApplicationDidResignActiveNotification, NSEvent, NSEventType,
    NSRunningApplication, NSWindow, NSWindowCollectionBehavior, NSWindowWillCloseNotification,
};
use objc2_foundation::{NSNotificationCenter, NSObject, NSObjectProtocol, NSString, NSURL};
use tauri::{AppHandle, Manager, WebviewWindow};

use super::island_panel;

#[link(name = "QuickLookUI", kind = "framework")]
extern "C" {}

const KEY_CODE_SPACE: u16 = 49;
const KEY_CODE_ESCAPE: u16 = 53;
const LEVEL_ABOVE_WINDOW: isize = 1;
const FALLBACK_LEVEL: isize = 28;

static ACTIVE: AtomicBool = AtomicBool::new(false);
static OBSERVING_PANEL: AtomicBool = AtomicBool::new(false);
static CONTROLLER: OnceLock<ControllerSlot> = OnceLock::new();
static SESSION: Mutex<QuickLookSession> = Mutex::new(QuickLookSession::empty());

struct ControllerSlot(Retained<QuickLookController>);

unsafe impl Send for ControllerSlot {}
unsafe impl Sync for ControllerSlot {}

struct SendUrl(Retained<NSURL>);

unsafe impl Send for SendUrl {}
unsafe impl Sync for SendUrl {}

struct QuickLookSession {
    path: Option<String>,
    url: Option<SendUrl>,
    return_target: Option<(AppHandle, String)>,
}

impl QuickLookSession {
    const fn empty() -> Self {
        Self { path: None, url: None, return_target: None }
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "FuyuQuickLookController"]
    struct QuickLookController;

    unsafe impl NSObjectProtocol for QuickLookController {}

    impl QuickLookController {
        #[unsafe(method(numberOfPreviewItemsInPreviewPanel:))]
        fn number_of_items(&self, _panel: &AnyObject) -> isize {
            let guard = SESSION.lock().unwrap_or_else(PoisonError::into_inner);
            if guard.url.is_some() { 1 } else { 0 }
        }

        #[unsafe(method(previewPanel:previewItemAtIndex:))]
        fn preview_item_at_index(&self, _panel: &AnyObject, index: isize) -> *mut AnyObject {
            if index != 0 {
                return std::ptr::null_mut();
            }
            let guard = SESSION.lock().unwrap_or_else(PoisonError::into_inner);
            guard
                .url
                .as_ref()
                .map_or(std::ptr::null_mut(), |entry| Retained::autorelease_return(entry.0.clone()).cast())
        }

        #[unsafe(method(previewPanel:handleEvent:))]
        fn handle_event(&self, panel: &AnyObject, event: &NSEvent) -> Bool {
            if event.r#type() == NSEventType::KeyDown && is_dismiss_key(event.keyCode()) {
                close_panel(panel, true);
                return Bool::YES;
            }
            Bool::NO
        }

        #[unsafe(method(panelWillClose:))]
        fn panel_will_close(&self, _notification: &AnyObject) {
            finish_session(true);
        }

        #[unsafe(method(appDidResignActive:))]
        fn app_did_resign_active(&self, _notification: &AnyObject) {
            if !ACTIVE.load(Ordering::SeqCst) {
                return;
            }
            if let Some(panel) = shared_panel() {
                close_panel(&panel, false);
            } else {
                finish_session(false);
            }
        }
    }
);

impl QuickLookController {
    fn new() -> Retained<Self> {
        unsafe { msg_send![Self::alloc(), init] }
    }
}

fn is_dismiss_key(key_code: u16) -> bool {
    matches!(key_code, KEY_CODE_SPACE | KEY_CODE_ESCAPE)
}

fn controller() -> &'static QuickLookController {
    &CONTROLLER.get_or_init(|| ControllerSlot(QuickLookController::new())).0
}

fn shared_panel() -> Option<Retained<AnyObject>> {
    let cls = AnyClass::get(c"QLPreviewPanel")?;
    unsafe { msg_send![cls, sharedPreviewPanel] }
}

fn is_panel_visible(panel: &AnyObject) -> bool {
    unsafe { msg_send![panel, isVisible] }
}

fn restore_island_focus(app: AppHandle, label: String) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if !island_panel::make_panel_key(&handle, &label) {
            if let Some(window) = handle.get_webview_window(&label) {
                let _ = window.set_focus();
            }
        }
    });
}

fn finish_session(refocus: bool) {
    ACTIVE.store(false, Ordering::SeqCst);
    let target = {
        let mut guard = SESSION.lock().unwrap_or_else(PoisonError::into_inner);
        guard.path = None;
        guard.url = None;
        guard.return_target.take()
    };
    if refocus {
        if let Some((app, label)) = target {
            restore_island_focus(app, label);
        }
    }
}

fn close_panel(panel: &AnyObject, refocus: bool) {
    if is_panel_visible(panel) {
        unsafe {
            let _: () = msg_send![panel, orderOut: std::ptr::null::<AnyObject>()];
        }
    }
    finish_session(refocus);
}

fn install_observers(panel: &AnyObject, observer: &QuickLookController) {
    if OBSERVING_PANEL.swap(true, Ordering::SeqCst) {
        return;
    }
    let center = NSNotificationCenter::defaultCenter();
    unsafe {
        center.addObserver_selector_name_object(
            observer,
            sel!(panelWillClose:),
            Some(NSWindowWillCloseNotification),
            Some(panel),
        );
        center.addObserver_selector_name_object(
            observer,
            sel!(appDidResignActive:),
            Some(NSApplicationDidResignActiveNotification),
            None,
        );
    }
}

fn target_level(window: &WebviewWindow) -> isize {
    let Ok(raw) = window.ns_window() else {
        return FALLBACK_LEVEL;
    };
    if raw.is_null() {
        return FALLBACK_LEVEL;
    }
    let ns_window = unsafe { &*(raw as *const NSWindow) };
    ns_window.level().saturating_add(LEVEL_ABOVE_WINDOW)
}

pub(crate) fn is_visible() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

pub(crate) fn toggle_on_main_thread(window: &WebviewWindow, path: &str) -> Result<(), String> {
    let Some(panel) = shared_panel() else {
        return Err("Quick Look is not available on this system.".to_string());
    };
    let same_visible = is_panel_visible(&panel)
        && SESSION
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .path
            .as_deref()
            == Some(path);
    if same_visible {
        close_panel(&panel, true);
        return Ok(());
    }

    let url = NSURL::fileURLWithPath(&NSString::from_str(path));
    {
        let mut guard = SESSION.lock().unwrap_or_else(PoisonError::into_inner);
        guard.path = Some(path.to_string());
        guard.url = Some(SendUrl(url));
        guard.return_target = Some((window.app_handle().clone(), window.label().to_string()));
    }
    ACTIVE.store(true, Ordering::SeqCst);

    let delegate = controller();
    install_observers(&panel, delegate);
    let level = target_level(window);
    let behavior = NSWindowCollectionBehavior::MoveToActiveSpace
        | NSWindowCollectionBehavior::FullScreenAuxiliary;

    unsafe {
        let _: () = msg_send![&*panel, setDataSource: delegate];
        let _: () = msg_send![&*panel, setDelegate: delegate];
        let _: () = msg_send![&*panel, setLevel: level];
        let _: () = msg_send![&*panel, setCollectionBehavior: behavior];
        let _: () = msg_send![&*panel, reloadData];
    }

    let current = NSRunningApplication::currentApplication();
    current.activateWithOptions(NSApplicationActivationOptions::empty());

    unsafe {
        let _: () = msg_send![&*panel, makeKeyAndOrderFront: std::ptr::null::<AnyObject>()];
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{is_dismiss_key, KEY_CODE_ESCAPE, KEY_CODE_SPACE};

    #[test]
    fn space_and_escape_dismiss_quick_look() {
        assert!(is_dismiss_key(KEY_CODE_SPACE));
        assert!(is_dismiss_key(KEY_CODE_ESCAPE));
        assert!(!is_dismiss_key(36));
        assert!(!is_dismiss_key(125));
    }
}
