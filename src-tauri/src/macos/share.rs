use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, OnceLock, PoisonError,
};

use objc2::{
    define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
    AllocAnyThread,
};
use objc2_app_kit::{
    NSSharingService, NSSharingServicePicker, NSSharingServicePickerDelegate, NSWindow,
};
use objc2_foundation::{
    NSArray, NSObject, NSObjectProtocol, NSPoint, NSRect, NSRectEdge, NSSize, NSString, NSURL,
};
use tauri::{AppHandle, Manager, WebviewWindow};

use super::island_panel;

static ACTIVE: AtomicBool = AtomicBool::new(false);
static DELEGATE: OnceLock<DelegateSlot> = OnceLock::new();
static CURRENT_PICKER: Mutex<Option<ActivePicker>> = Mutex::new(None);

struct DelegateSlot(Retained<SharingPickerDelegate>);

unsafe impl Send for DelegateSlot {}
unsafe impl Sync for DelegateSlot {}

struct ActivePicker {
    _picker: Retained<NSSharingServicePicker>,
    return_target: (AppHandle, String),
}

unsafe impl Send for ActivePicker {}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "FuyuSharingPickerDelegate"]
    struct SharingPickerDelegate;

    unsafe impl NSObjectProtocol for SharingPickerDelegate {}

    unsafe impl NSSharingServicePickerDelegate for SharingPickerDelegate {
        #[unsafe(method(sharingServicePicker:didChooseSharingService:))]
        fn did_choose_service(
            &self,
            _picker: &NSSharingServicePicker,
            service: Option<&NSSharingService>,
        ) {
            ACTIVE.store(false, Ordering::SeqCst);
            let target = CURRENT_PICKER
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take()
                .map(|entry| entry.return_target);
            if service.is_none() {
                if let Some((app, label)) = target {
                    let handle = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        if !island_panel::make_panel_key(&handle, &label) {
                            if let Some(window) = handle.get_webview_window(&label) {
                                let _ = window.set_focus();
                            }
                        }
                    });
                }
            }
        }
    }
);

impl SharingPickerDelegate {
    fn new() -> Retained<Self> {
        unsafe { msg_send![Self::alloc(), init] }
    }
}

fn delegate() -> &'static SharingPickerDelegate {
    &DELEGATE.get_or_init(|| DelegateSlot(SharingPickerDelegate::new())).0
}

fn anchor_rect(bounds: NSRect, flipped: bool, anchor: Option<(f64, f64)>, fallback: NSPoint) -> NSRect {
    let max_x = (bounds.size.width - 1.0).max(0.0);
    let max_y = (bounds.size.height - 1.0).max(0.0);
    let (x, y) = match anchor {
        Some((ax, ay)) if ax.is_finite() && ay.is_finite() => {
            let ns_y = if flipped { ay } else { bounds.size.height - ay };
            (ax.clamp(0.0, max_x), ns_y.clamp(0.0, max_y))
        }
        _ => (fallback.x.clamp(0.0, max_x), fallback.y.clamp(0.0, max_y)),
    };
    NSRect::new(NSPoint::new(x, y), NSSize::new(1.0, 1.0))
}

pub(crate) fn is_active() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

pub(crate) fn show_on_main_thread(
    window: &WebviewWindow,
    paths: &[String],
    anchor: Option<(f64, f64)>,
) -> Result<(), String> {
    if paths.is_empty() {
        return Err("No files were provided to share.".to_string());
    }
    let raw = window.ns_window().map_err(|error| error.to_string())?;
    if raw.is_null() {
        return Err("The island window is not ready.".to_string());
    }
    let ns_window = unsafe { &*(raw as *const NSWindow) };
    let Some(content_view) = ns_window.contentView() else {
        return Err("The island window has no content view.".to_string());
    };
    let urls: Vec<Retained<AnyObject>> = paths
        .iter()
        .map(|path| {
            let url = NSURL::fileURLWithPath(&NSString::from_str(path));
            let object: Retained<NSObject> = Retained::into_super(url);
            Retained::into_super(object)
        })
        .collect();
    let items = NSArray::from_retained_slice(&urls);
    let picker = unsafe { NSSharingServicePicker::initWithItems(NSSharingServicePicker::alloc(), &items) };
    let picker_delegate = ProtocolObject::from_ref(delegate());
    picker.setDelegate(Some(picker_delegate));

    let mouse_in_window = ns_window.mouseLocationOutsideOfEventStream();
    let fallback = content_view.convertPoint_fromView(mouse_in_window, None);
    let rect = anchor_rect(content_view.bounds(), content_view.isFlipped(), anchor, fallback);

    ACTIVE.store(true, Ordering::SeqCst);
    {
        let mut slot = CURRENT_PICKER.lock().unwrap_or_else(PoisonError::into_inner);
        *slot = Some(ActivePicker {
            _picker: picker.clone(),
            return_target: (window.app_handle().clone(), window.label().to_string()),
        });
    }
    picker.showRelativeToRect_ofView_preferredEdge(rect, &content_view, NSRectEdge::MinY);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::anchor_rect;
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    #[test]
    fn anchor_rect_converts_top_left_coordinates_for_unflipped_views() {
        let bounds = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(400.0, 300.0));
        let rect = anchor_rect(bounds, false, Some((120.0, 80.0)), NSPoint::new(10.0, 10.0));
        assert_eq!(rect.origin.x, 120.0);
        assert_eq!(rect.origin.y, 220.0);
        assert_eq!(rect.size.width, 1.0);
        assert_eq!(rect.size.height, 1.0);
    }

    #[test]
    fn anchor_rect_clamps_out_of_bounds_and_falls_back_on_nan() {
        let bounds = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(200.0, 100.0));
        let clamped = anchor_rect(bounds, true, Some((500.0, -20.0)), NSPoint::new(10.0, 10.0));
        assert_eq!((clamped.origin.x, clamped.origin.y), (199.0, 0.0));
        let fallback = anchor_rect(bounds, false, Some((f64::NAN, 10.0)), NSPoint::new(40.0, 50.0));
        assert_eq!((fallback.origin.x, fallback.origin.y), (40.0, 50.0));
    }
}
