use std::io;

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSScreen};
use objc2_foundation::NSRect;
use tray_icon::{TrayIcon, TrayIconBuilder, TrayIconId};

use super::{Icon, Tray, other};
use crate::{Pixels, rules::mac::from_cocoa_rect};

const ITEMS: &str = "/status/";

pub(super) fn item_id(main: &TrayIconId, instance: &TrayIconId, name: &str) -> String {
    format!("{}{ITEMS}{}/{name}", main.0, instance.0)
}

pub(super) fn belongs_to(main: &TrayIconId, id: &TrayIconId) -> bool {
    id.0.strip_prefix(&main.0).is_some_and(|tail| tail.starts_with(ITEMS))
}

pub(super) fn control_click() -> bool {
    MainThreadMarker::new()
        .and_then(|marker| NSApplication::sharedApplication(marker).currentEvent())
        .is_some_and(|event| event.modifierFlags().contains(NSEventModifierFlags::Control))
}

pub(super) fn item_area(rect: tray_icon::Rect) -> Option<Pixels> {
    let marker = MainThreadMarker::new()?;
    let event = NSApplication::sharedApplication(marker).currentEvent()?;
    let window = event.window(marker)?;
    let ground = NSScreen::screens(marker).firstObject()?.frame().size.height;
    in_points(rect, window.backingScaleFactor(), window.frame(), ground)
}

fn in_points(rect: tray_icon::Rect, scale: f64, frame: NSRect, ground: f64) -> Option<Pixels> {
    if !scale.is_finite() || scale <= 0.0 || !ground.is_finite() || ground <= 0.0
        || !rect.position.x.is_finite() || !rect.position.y.is_finite()
        || rect.size.width == 0 || rect.size.height == 0
    {
        return None;
    }
    let (x, y) = (frame.origin.x, frame.origin.y);
    let (width, height) = (frame.size.width, frame.size.height);
    if ![x, y, width, height].into_iter().all(f64::is_finite)
        || (x * scale - rect.position.x).abs() > 0.5
        || (width * scale - f64::from(rect.size.width)).abs() > 0.5
        || (height * scale - f64::from(rect.size.height)).abs() > 0.5
    {
        return None;
    }
    let area = from_cocoa_rect(x, y, width, height, ground);
    (!area.is_empty()).then_some(area)
}

pub struct StatusItem(TrayIcon);

impl Tray {
    pub fn status_item(&self, plugin: &str, command: &str, title: &str, tooltip: &str, icon: Option<Icon>) -> io::Result<StatusItem> {
        let name = format!("fuyu.plugin.{plugin}:{command}");
        let builder = TrayIconBuilder::new();
        let id = item_id(self.icon.id(), builder.id(), &name);
        let item = builder.with_id(id)
            .with_autosave_name(&name)
            .with_title(title)
            .with_tooltip(tooltip)
            .with_menu_on_left_click(false)
            .with_menu_on_right_click(false)
            .build().map_err(other)?;
        if let Some(icon) = icon {
            let template = tray_icon::Icon::from_rgba_with_scale(icon.rgba, icon.width, icon.height, 2.0).map_err(other);
            if let Err(error) = template.and_then(|image| item.set_icon_templated(Some(image)).map_err(other)) {
                log::warn!("menu bar item {name} has only its title: {error}");
            }
        }
        Ok(StatusItem(item))
    }
}

impl StatusItem {
    pub fn id(&self) -> &str {
        &self.0.id().0
    }

    pub fn rename(&self, title: &str, tooltip: &str) -> io::Result<()> {
        self.0.set_tooltip(Some(tooltip)).map_err(other)?;
        self.0.set_title(Some(title));
        Ok(())
    }

    pub fn unhighlight(&self) {
        if let Some(marker) = MainThreadMarker::new()
            && let Some(item) = self.0.ns_status_item()
            && let Some(button) = item.button(marker)
        {
            button.highlight(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use objc2_foundation::{NSPoint, NSSize};
    use tray_icon::dpi::{PhysicalPosition, PhysicalSize};

    use super::*;

    #[test]
    fn the_event_windows_frame_uses_points_even_when_the_tray_rect_uses_backing_pixels() {
        let frame = NSRect::new(NSPoint::new(-640.0, 1076.0), NSSize::new(48.0, 24.0));
        let mut rect = tray_icon::Rect {
            position: PhysicalPosition::new(-1280.0, -400.0),
            size: PhysicalSize::new(96, 48),
        };
        let area = Some(Pixels::new(-640, -200, 48, 24));
        assert_eq!(in_points(rect, 2.0, frame, 900.0), area);
        rect.position.y = 1400.0;
        assert_eq!(in_points(rect, 2.0, frame, 900.0), area);
        assert_eq!(in_points(rect, 1.0, frame, 900.0), None);
        assert_eq!(in_points(tray_icon::Rect::default(), 2.0, frame, 900.0), None);
    }
}
