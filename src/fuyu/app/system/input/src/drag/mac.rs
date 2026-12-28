use std::{cell::RefCell, path::PathBuf};

use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
};
use objc2_app_kit::{
    NSApplication, NSDragOperation, NSDraggingContext, NSDraggingItem, NSDraggingSession,
    NSDraggingSource, NSEvent, NSEventModifierFlags, NSEventType, NSView, NSWindow, NSWorkspace,
};
use objc2_foundation::{
    NSArray, NSObject, NSObjectProtocol, NSPoint, NSProcessInfo, NSRect, NSSize, NSString, NSURL,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::Done;

const SIDE: f64 = 32.0;
const PICTURED: usize = 8;

struct Ivars {
    done: RefCell<Option<Done>>,
    keep: RefCell<Option<Retained<Source>>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FuyuFileDragSource"]
    #[ivars = Ivars]
    struct Source;

    unsafe impl NSObjectProtocol for Source {}

    unsafe impl NSDraggingSource for Source {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn allowed(&self, _: &NSDraggingSession, _: NSDraggingContext) -> NSDragOperation {
            NSDragOperation::Copy
        }

        #[unsafe(method(draggingSession:endedAtPoint:operation:))]
        fn ended(&self, _: &NSDraggingSession, at: NSPoint, operation: NSDragOperation) {
            let done = self.ivars().done.borrow_mut().take();
            let keep = self.ivars().keep.borrow_mut().take();
            let mtm = self.mtm();
            let under = NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(at, 0, mtm);
            let own = NSApplication::sharedApplication(mtm).windowWithWindowNumber(under).is_some();
            if let Some(done) = done {
                done(operation.contains(NSDragOperation::Copy) && !own);
            }
            if let Some(keep) = keep {
                let _ = Retained::autorelease_return(keep);
            }
        }
    }
);

impl Source {
    fn new(mtm: MainThreadMarker, done: Done) -> Retained<Self> {
        let made = Self::alloc(mtm).set_ivars(Ivars {
            done: RefCell::new(Some(done)),
            keep: RefCell::default(),
        });
        unsafe { msg_send![super(made), init] }
    }
}

fn view(window: &impl HasWindowHandle) -> Option<&NSView> {
    let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    Some(unsafe { handle.ns_view.cast::<NSView>().as_ref() })
}

fn held() -> bool {
    NSEvent::pressedMouseButtons() & 1 != 0
}

pub fn is_held_over(window: &impl HasWindowHandle) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let Some(window) = view(window).and_then(NSView::window) else {
        return false;
    };
    let at = NSEvent::mouseLocation();
    held()
        && NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(at, 0, mtm)
            == window.windowNumber()
}

pub fn start(window: &impl HasWindowHandle, files: Vec<PathBuf>, done: Done) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let Some(view) = view(window) else {
        return false;
    };
    let Some(window) = view.window() else {
        return false;
    };
    if !held() {
        return false;
    }
    let Some(event) = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        NSEventType::LeftMouseDragged,
        window.mouseLocationOutsideOfEventStream(),
        NSEventModifierFlags::empty(),
        NSProcessInfo::processInfo().systemUptime(),
        window.windowNumber(),
        None,
        0,
        1,
        1.0,
    ) else {
        return false;
    };
    let at = view.convertPoint_fromView(event.locationInWindow(), None);
    let frame = NSRect::new(
        NSPoint::new(at.x - SIDE / 2.0, at.y - SIDE / 2.0),
        NSSize::new(SIDE, SIDE),
    );
    let items: Vec<_> = files
        .iter()
        .filter_map(|file| file.to_str())
        .enumerate()
        .map(|(index, file)| {
            let file = NSString::from_str(file);
            let url = NSURL::fileURLWithPath(&file);
            let item = NSDraggingItem::initWithPasteboardWriter(
                NSDraggingItem::alloc(),
                ProtocolObject::from_ref(&*url),
            );
            let icon = (index < PICTURED).then(|| NSWorkspace::sharedWorkspace().iconForFile(&file));
            let picture = icon.as_deref().map(AsRef::<AnyObject>::as_ref);
            unsafe { item.setDraggingFrame_contents(frame, picture) };
            item
        })
        .collect();
    if items.is_empty() {
        return false;
    }
    let source = Source::new(mtm, done);
    *source.ivars().keep.borrow_mut() = Some(source.clone());
    view.beginDraggingSessionWithItems_event_source(
        &NSArray::from_retained_slice(&items),
        &event,
        ProtocolObject::from_ref(&*source),
    );
    true
}
