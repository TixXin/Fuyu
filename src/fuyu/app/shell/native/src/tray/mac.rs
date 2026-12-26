use std::io;

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSEventModifierFlags};
use tray_icon::{TrayIcon, TrayIconBuilder, TrayIconId};

use super::{Icon, Tray, other};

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
