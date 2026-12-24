use std::sync::Arc;

use tray_icon::{
    MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};

use crate::screen::Pixels;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Icon {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Command { id: String, label: String, on: Option<bool>, enabled: bool },
    Line,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayTold {
    Clicked(Pixels),
    Picked(String),
}

pub struct Tray(TrayIcon);

fn other(error: impl std::fmt::Display) -> std::io::Error {
    std::io::Error::other(error.to_string())
}

fn image(icon: Icon) -> std::io::Result<tray_icon::Icon> {
    tray_icon::Icon::from_rgba(icon.rgba, icon.width, icon.height).map_err(other)
}

fn menu(rows: &[Row]) -> std::io::Result<Menu> {
    let menu = Menu::new();
    for row in rows {
        match row {
            Row::Line => menu.append(&PredefinedMenuItem::separator()),
            Row::Command { id, label, on: Some(on), enabled } => menu.append(&CheckMenuItem::with_id(id, label, *enabled, *on, None)),
            Row::Command { id, label, on: None, enabled } => menu.append(&MenuItem::with_id(id, label, *enabled, None)),
        }
        .map_err(other)?;
    }
    Ok(menu)
}
fn area(rect: tray_icon::Rect) -> Pixels {
    let whole = |value: f64| value.round() as i32;
    let across = i32::try_from(rect.size.width).unwrap_or(0);
    let down = i32::try_from(rect.size.height).unwrap_or(0);
    Pixels::new(whole(rect.position.x), whole(rect.position.y), across, down)
}

impl Tray {
    pub fn show(icon: Icon, hint: &str, told: Arc<dyn Fn(TrayTold) + Send + Sync>) -> std::io::Result<Self> {
        let picked = Arc::clone(&told);
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| picked(TrayTold::Picked(event.id.0)))));
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let TrayIconEvent::Click { rect, button_state: MouseButtonState::Up, .. } = event {
                told(TrayTold::Clicked(area(rect)));
            }
        }));
        let builder = TrayIconBuilder::new().with_tooltip(hint).with_menu_on_left_click(true);
        #[cfg(target_os = "macos")]
        let builder = builder.with_icon_templated(image(icon)?);
        #[cfg(not(target_os = "macos"))]
        let builder = builder.with_icon(image(icon)?);
        builder.build().map(Self).map_err(other)
    }

    pub fn rows(&self, rows: &[Row]) -> std::io::Result<()> {
        let menu = if rows.is_empty() { None } else { Some(menu(rows)?) };
        self.0.set_menu(menu.map(|menu| Box::new(menu) as Box<dyn tray_icon::menu::ContextMenu>));
        Ok(())
    }

    pub fn repaint(&self, icon: Icon) -> std::io::Result<()> {
        let icon = Some(image(icon)?);
        #[cfg(target_os = "macos")]
        let done = self.0.set_icon_templated(icon);
        #[cfg(not(target_os = "macos"))]
        let done = self.0.set_icon(icon);
        done.map_err(other)
    }

    pub fn hint(&self, hint: &str) -> std::io::Result<()> {
        self.0.set_tooltip(Some(hint)).map_err(other)
    }

    pub fn visible(&self, on: bool) -> std::io::Result<()> {
        self.0.set_visible(on).map_err(other)
    }
}
