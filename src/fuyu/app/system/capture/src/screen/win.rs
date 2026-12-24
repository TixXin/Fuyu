use std::sync::Arc;

use app_system_base::{Error, Result, subscription::Subscription, window::Messages};
use fuyu_system_capture::screen::{Brightness, Display};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_SETWORKAREA, WM_DISPLAYCHANGE, WM_SETTINGCHANGE,
};

use super::{Changed, Monitors, Reader, brightness::Panel, monitors};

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
            Ok(Brightness {
                level: percent as f32 / 100.0,
                settable: can_set,
            })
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
