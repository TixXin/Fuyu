use objc2::{MainThreadMarker, rc::Weak};
use objc2_app_kit::{NSAnimatablePropertyContainer, NSAnimationContext, NSView};
use objc2_foundation::NSRect;
use objc2_quartz_core::CAMediaTimingFunction;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::Glide;

pub fn glide(window: &impl HasWindowHandle, by: Glide) -> Option<Box<dyn FnOnce()>> {
    let _ = MainThreadMarker::new()?;
    let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else { return None };
    let window = unsafe { handle.ns_view.cast::<NSView>().as_ref() }.window()?;
    let to = moved(window.frame(), by);
    let window = Weak::from_retained(&window);
    Some(Box::new(move || {
        let Some(window) = window.load() else { return };
        let [first_x, first_y, second_x, second_y] = by.curve;
        NSAnimationContext::beginGrouping();
        let context = NSAnimationContext::currentContext();
        context.setDuration(by.length.as_secs_f64());
        context.setTimingFunction(Some(&CAMediaTimingFunction::functionWithControlPoints(first_x, first_y, second_x, second_y)));
        window.animator().setFrame_display(to, true);
        NSAnimationContext::endGrouping();
    }))
}

fn moved(mut frame: NSRect, by: Glide) -> NSRect {
    frame.origin.x += by.left;
    frame.origin.y -= by.bottom;
    frame.size.width += by.right - by.left;
    frame.size.height += by.bottom - by.top;
    frame
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use objc2_foundation::{NSPoint, NSSize};

    use super::*;

    #[test]
    fn every_edge_goes_its_own_way_from_a_ground_at_the_bottom() {
        let from = NSRect::new(NSPoint::new(700.0, 300.0), NSSize::new(1120.0, 760.0));
        let by = Glide { left: -240.0, top: 0.0, right: 0.0, bottom: 140.0, length: Duration::ZERO, curve: [0.0, 0.0, 1.0, 1.0] };
        assert_eq!(moved(from, by), NSRect::new(NSPoint::new(460.0, 160.0), NSSize::new(1360.0, 900.0)));
    }
}
