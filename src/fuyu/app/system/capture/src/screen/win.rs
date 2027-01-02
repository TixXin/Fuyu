use std::sync::Arc;

use app_system_base::{Error, Result, subscription::Subscription, window::Messages};
use fuyu_system_capture::screen::{Brightness, Display, Rect};
use windows::Win32::{
    Foundation::{HWND, POINT},
    Graphics::Gdi::{
        HMONITOR, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MonitorFromPoint,
        MonitorFromWindow,
    },
    UI::{
        Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState},
        WindowsAndMessaging::{SPI_SETWORKAREA, WM_DISPLAYCHANGE, WM_SETTINGCHANGE},
    },
};

use super::{
    Camera, Changed, Monitors, Picture, Reader,
    brightness::Panel,
    color, controls, gdi, hdr, monitors, shown,
    wgc::{self, Item},
};

pub struct System {
    pub messages: Arc<Messages>,
}

impl Monitors for System {
    fn displays(&self) -> Result<Vec<Display>> {
        Ok(monitors::list())
    }

    fn open_reader(&self) -> Reader {
        let panel = Panel::open();
        let mut settable = None;
        Box::new(move || {
            let reading = match settable {
                Some(settable) => panel.percent().map(|percent| (percent, settable)),
                None => panel.read(),
            };
            let (percent, can_set) = reading
                .ok_or_else(|| Error::unsupported("no display offers its brightness to be read"))?;
            settable = Some(can_set);
            Ok(Brightness::new(percent as f32 / 100.0, can_set))
        })
    }

    fn set_brightness(&self, level: f32) -> Result<()> {
        let percent = (level * 100.0).round() as u32;
        Panel::open()
            .set_percent(percent)
            .map_err(Error::unsupported)
    }

    fn watch_displays(&self, changed: Changed) -> Result<Subscription> {
        let window = self.messages.open()?;
        let changed = Arc::new(changed);
        let on_display = Arc::clone(&changed);
        let displays = window.listen(WM_DISPLAYCHANGE, move |_| {
            on_display();
            None
        });
        let work_area = window.listen(WM_SETTINGCHANGE, move |message| {
            if message.wparam.0 == SPI_SETWORKAREA.0 as usize {
                changed();
            }
            None
        });
        Ok(Subscription::new(move || drop((displays, work_area))))
    }
}

fn monitor_at(area: Rect) -> Option<HMONITOR> {
    let middle = POINT {
        x: area.x.saturating_add(area.width / 2),
        y: area.y.saturating_add(area.height / 2),
    };
    let found = unsafe { MonitorFromPoint(middle, MONITOR_DEFAULTTONULL) };
    (!found.is_invalid()).then_some(found)
}

fn exclusive_fullscreen() -> bool {
    unsafe { SHQueryUserNotificationState() }
        .is_ok_and(|state| state == QUNS_RUNNING_D3D_FULL_SCREEN)
}

fn composed(area: Rect, white: Option<f32>) -> Option<Picture> {
    let monitor = monitor_at(area)?;
    let display = color::bounds(monitor)?;
    let (left, top) = (area.x - display.x, area.y - display.y);
    let part = area.with_x(left).with_y(top);
    wgc::grab(Item::Display(monitor), white, |_| part)
}

fn visible_part(window: HWND, whole: Rect) -> Rect {
    let found = shown::outer(window)
        .zip(shown::frame(window))
        .and_then(|(outer, frame)| {
            let part = Rect::new((frame.left - outer.left).max(0), (frame.top - outer.top).max(0), frame.right - frame.left, frame.bottom - frame.top);
            (part.width > 0
                && part.height > 0
                && part.x + part.width <= whole.width
                && part.y + part.height <= whole.height)
                .then_some(part)
        });
    found.unwrap_or(whole)
}

impl Camera for System {
    fn region(&self, area: Rect) -> Result<Picture> {
        let _physical = gdi::Physical::enter();
        let displays = color::displays();
        let exclusive = exclusive_fullscreen();
        let allow_black = area.width > 1 || area.height > 1;
        hdr::pick_region(
            exclusive,
            allow_black,
            || hdr::compose(area, &displays, gdi::grab, |part, white| composed(part, Some(white))),
            || hdr::compose_from(area, &displays, composed),
        )
    }

    fn display(&self, display: &Display) -> Result<Picture> {
        let _physical = gdi::Physical::enter();
        let area = display.bounds;
        let white = monitor_at(area).and_then(color::of);
        if let Some(picture) = white.and_then(|white| composed(area, Some(white))) {
            return Ok(picture);
        }
        hdr::pick(
            exclusive_fullscreen(),
            || gdi::grab(area),
            || composed(area, None),
        )
    }

    fn window(&self, window: &str) -> Result<(Rect, Picture)> {
        let window = shown::parse(window)?;
        let _physical = gdi::Physical::enter();
        if shown::barred(window) {
            return Err(Error::failed("this window cannot be captured"));
        }
        if shown::minimized(window) {
            return Err(Error::failed("the window is minimized"));
        }
        let area = shown::frame(window)
            .and_then(shown::rect)
            .ok_or_else(|| Error::gone("the window is closed"))?;
        if !wgc::valid_size(area.width, area.height) {
            return Err(Error::invalid("the window is too large"));
        }
        let white = color::of(unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) });
        let part = |whole| visible_part(window, whole);
        let picture = white
            .and_then(|white| wgc::grab(Item::Window(window), Some(white), part))
            .or_else(|| wgc::grab(Item::Window(window), None, part))
            .ok_or_else(|| Error::failed("this window cannot be captured"))?;
        let area = area.with_width(picture.width as i32).with_height(picture.height as i32);
        Ok((area, picture))
    }

    fn windows(&self) -> Result<Vec<(String, Rect)>> {
        shown::list()
    }

    fn parts(&self, window: &str, limit: usize) -> Vec<Rect> {
        controls::parts(window, limit)
    }
}
