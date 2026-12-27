use std::{cell::{Cell, RefCell}, sync::Arc};

use raw_window_handle::HasWindowHandle;
use tray_icon::{
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent, TrayIconId,
    menu::{CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu},
};

use crate::screen::Pixels;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::StatusItem;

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
    More { label: String, rows: Vec<Row> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayTold {
    Clicked(Pixels),
    Picked(String),
    #[cfg(target_os = "macos")]
    StatusItem { id: String, primary: bool, rect: Option<Pixels> },
}

pub struct Tray {
    icon: TrayIcon,
    menu: RefCell<Option<Menu>>,
    native_menu: Cell<bool>,
}

fn other(error: impl std::fmt::Display) -> std::io::Error {
    std::io::Error::other(error.to_string())
}

fn image(icon: Icon) -> std::io::Result<tray_icon::Icon> {
    tray_icon::Icon::from_rgba(icon.rgba, icon.width, icon.height).map_err(other)
}

fn fill(rows: &[Row], put: &dyn Fn(&dyn IsMenuItem) -> tray_icon::menu::Result<()>) -> std::io::Result<()> {
    for row in rows {
        match row {
            Row::Line => put(&PredefinedMenuItem::separator()),
            Row::Command { id, label, on: Some(on), enabled } => put(&CheckMenuItem::with_id(id, label, *enabled, *on, None)),
            Row::Command { id, label, on: None, enabled } => put(&MenuItem::with_id(id, label, *enabled, None)),
            Row::More { label, rows } => {
                let inside = Submenu::new(label, !rows.is_empty());
                fill(rows, &|item| inside.append(item))?;
                put(&inside)
            }
        }
        .map_err(other)?;
    }
    Ok(())
}

fn menu(rows: &[Row]) -> std::io::Result<Menu> {
    let menu = Menu::new();
    fill(rows, &|item| menu.append(item))?;
    Ok(menu)
}

pub fn context_menu(rows: &[Row], window: &impl HasWindowHandle) -> std::io::Result<Option<Box<dyn FnOnce() -> bool>>> {
    Ok(crate::system::pop_up_menu(menu(rows)?, window))
}

fn area(rect: tray_icon::Rect) -> Pixels {
    let whole = |value: f64| value.round() as i32;
    let across = i32::try_from(rect.size.width).unwrap_or(0);
    let down = i32::try_from(rect.size.height).unwrap_or(0);
    Pixels::new(whole(rect.position.x), whole(rect.position.y), across, down)
}

fn clicks(main: TrayIconId) -> impl Fn(TrayIconEvent) -> Option<TrayTold> {
    #[cfg(target_os = "macos")]
    let pressed = std::sync::Mutex::new(None);
    move |event| {
        let TrayIconEvent::Click { id, button, button_state, rect, .. } = event else { return None };
        if !matches!(button, MouseButton::Left | MouseButton::Right) {
            return None;
        }
        if id == main {
            return (button_state == MouseButtonState::Up).then(|| TrayTold::Clicked(area(rect)));
        }
        #[cfg(target_os = "macos")]
        if mac::belongs_to(&main, &id) {
            let primary = button == MouseButton::Left && !mac::control_click();
            if button_state == MouseButtonState::Down {
                *pressed.lock().ok()? = primary.then_some(id);
                return None;
            }
            let same = pressed.lock().ok()?.take().as_ref() == Some(&id);
            let primary = primary && same;
            let rect = if primary { mac::item_area(rect) } else { None };
            return Some(TrayTold::StatusItem { id: id.0, primary, rect });
        }
        None
    }
}

impl Tray {
    pub fn show(icon: Icon, hint: &str, told: Arc<dyn Fn(TrayTold) + Send + Sync>) -> std::io::Result<Self> {
        let builder = TrayIconBuilder::new().with_tooltip(hint).with_menu_on_left_click(false);
        let click = clicks(builder.id().clone());
        let picked = Arc::clone(&told);
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| picked(TrayTold::Picked(event.id.0)))));
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let Some(message) = click(event) {
                told(message);
            }
        }));
        #[cfg(target_os = "macos")]
        let builder = builder.with_icon_templated(image(icon)?);
        #[cfg(not(target_os = "macos"))]
        let builder = builder.with_icon(image(icon)?);
        let icon = builder.build().map_err(other)?;
        Ok(Self { icon, menu: RefCell::new(None), native_menu: Cell::new(false) })
    }

    pub fn rows(&self, rows: &[Row]) -> std::io::Result<()> {
        let built = if rows.is_empty() { None } else { Some(menu(rows)?) };
        if self.native_menu.get() {
            self.icon.set_menu(built.clone().map(|menu| Box::new(menu) as Box<dyn tray_icon::menu::ContextMenu>));
        }
        *self.menu.borrow_mut() = built;
        Ok(())
    }

    pub fn pop_up(&self, window: &impl HasWindowHandle) -> Option<Box<dyn FnOnce() -> bool>> {
        crate::system::pop_up_menu(self.menu.borrow().clone()?, window)
    }

    pub fn menu_on_left_click(&self) {
        self.native_menu.set(true);
        self.icon.set_show_menu_on_left_click(true);
    }

    pub fn repaint(&self, icon: Icon) -> std::io::Result<()> {
        let icon = Some(image(icon)?);
        #[cfg(target_os = "macos")]
        let done = self.icon.set_icon_templated(icon);
        #[cfg(not(target_os = "macos"))]
        let done = self.icon.set_icon(icon);
        done.map_err(other)
    }

    pub fn hint(&self, hint: &str) -> std::io::Result<()> {
        self.icon.set_tooltip(Some(hint)).map_err(other)
    }

    pub fn visible(&self, on: bool) -> std::io::Result<()> {
        self.icon.set_visible(on).map_err(other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mouse(id: &str, button: MouseButton, button_state: MouseButtonState) -> TrayIconEvent {
        let position = tray_icon::dpi::PhysicalPosition::new(20.0, 10.0);
        TrayIconEvent::Click {
            id: id.into(), button, button_state, position,
            rect: tray_icon::Rect { position, size: tray_icon::dpi::PhysicalSize::new(24, 18) },
        }
    }

    #[test]
    fn the_card_only_opens_on_the_main_icons_left_and_right_releases() {
        let click = clicks(TrayIconId::new("main"));
        let card = TrayTold::Clicked(Pixels::new(20, 10, 24, 18));
        for button in [MouseButton::Left, MouseButton::Right] {
            assert_eq!(click(mouse("main", button, MouseButtonState::Up)), Some(card.clone()));
            assert_eq!(click(mouse("main", button, MouseButtonState::Down)), None);
            assert_eq!(click(mouse("waiting", button, MouseButtonState::Up)), None);
        }
        assert_eq!(click(mouse("main", MouseButton::Middle, MouseButtonState::Up)), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn plugin_buttons_have_their_own_events_and_never_pick_menu_rows() {
        let main = TrayIconId::new("main");
        let id = mac::item_id(&main, &TrayIconId::new("first"), "quit");
        let next = mac::item_id(&main, &TrayIconId::new("second"), "quit");
        let click = clicks(main);
        for button in [MouseButton::Left, MouseButton::Right] {
            let item = TrayTold::StatusItem { id: id.clone(), primary: button == MouseButton::Left, rect: None };
            assert_eq!(click(mouse(&id, button, MouseButtonState::Down)), None);
            assert_eq!(click(mouse(&id, button, MouseButtonState::Up)), Some(item));
            assert_eq!(clicks(TrayIconId::new("waiting"))(mouse(&id, button, MouseButtonState::Up)), None);
        }
        assert_eq!(click(mouse(&id, MouseButton::Left, MouseButtonState::Down)), None);
        for release in [&next, &id] {
            assert!(matches!(click(mouse(release, MouseButton::Left, MouseButtonState::Up)),
                Some(TrayTold::StatusItem { primary: false, rect: None, .. })));
        }
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn rows_build_into_a_menu() {
        let rows = [
            Row::Command { id: "one".into(), label: "One".into(), on: None, enabled: true },
            Row::Line,
            Row::Command { id: "two".into(), label: "Two".into(), on: Some(true), enabled: false },
        ];
        assert_eq!(menu(&rows).unwrap().items().len(), 3);
    }

    #[test]
    fn areas_round_to_pixels() {
        let rect = tray_icon::Rect {
            position: tray_icon::dpi::PhysicalPosition::new(10.6, 20.4),
            size: tray_icon::dpi::PhysicalSize::new(24, 24),
        };
        assert_eq!(area(rect), Pixels::new(11, 20, 24, 24));
    }
}
