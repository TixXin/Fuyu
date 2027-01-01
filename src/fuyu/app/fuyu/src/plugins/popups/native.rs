mod process;
#[cfg(windows)]
mod win;

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::{Rc, Weak},
    time::Duration,
};

use app_kit::{Look, Theme};
use app_shell_core::place::Rect;
use fuyu_api::{Failure, Json, PointEntry};
use fuyu_contracts_island::{PageMessage, UpdateWindow};
use futures::{StreamExt, channel::mpsc};
use gpui::{App, AppContext, Rgba, Task};
use serde_json::json;

use super::{Bridge, Inside, unsupported, web::{color, look}};
use process::{Process, Said};

const HEARD: usize = 256;
const SHOWS_WITHIN: Duration = Duration::from_secs(15);

impl Bridge {
    pub fn runs_native_pages_with(&self, program: Option<PathBuf>) {
        self.places.page_program.replace(program);
    }

    pub(super) fn is_native(&self, point: &PointEntry) -> bool {
        point.extra.contains_key("native_page") && self.places.page_program.borrow().is_some()
    }
}

fn dress(theme: &Theme) -> Json {
    let colors = theme.colors;
    let Rgba { r, g, b, .. } = colors.base.into();
    let base = [r, g, b].map(|part| (part * 255.0).round() as u8);
    let tokens = json!({
        "background": color(colors.base), "foreground": color(colors.text),
        "card": color(colors.card), "card-foreground": color(colors.text),
        "popover": color(colors.popup), "popover-foreground": color(colors.text),
        "primary": color(colors.accent), "primary-foreground": color(colors.on_accent),
        "secondary": color(colors.hover), "secondary-foreground": color(colors.text),
        "muted": color(colors.surface), "muted-foreground": color(colors.dim),
        "accent": color(colors.hover), "accent-foreground": color(colors.text),
        "destructive": color(colors.danger), "border": color(colors.line), "input": color(colors.line), "ring": color(colors.accent),
    });
    json!({
        "dark": theme.look == Look::Dark,
        "base": base,
        "theme": { "cssVars": { "light": tokens, "dark": tokens } },
        "seen": look(theme),
    })
}

#[derive(Default)]
pub(super) struct NativePage {
    process: RefCell<Option<Process>>,
    hears: RefCell<Vec<Task<()>>>,
    round: Cell<u64>,
    size: Cell<Option<(u32, u32)>>,
}

impl NativePage {
    pub(super) fn open(self: &Rc<Self>, host: &Rc<Inside>, cx: &mut App) -> Result<(), Failure> {
        if let Some(process) = &*self.process.borrow() {
            process.come_up();
            return Ok(());
        }
        let page = host.page.borrow().clone().ok_or_else(unsupported)?;
        let program = host.bridge().and_then(|bridge| bridge.places.page_program.borrow().clone()).ok_or_else(unsupported)?;
        let info = host.info.borrow();
        let (width, height) = self.size.get().unwrap_or((info.bounds.width, info.bounds.height));
        self.size.set(Some((width, height)));
        let start = json!({ "start": {
            "folder": page.folder, "file": page.name, "title": info.title,
            "width": width, "height": height, "look": dress(&Theme::of(cx)),
        } });
        drop(info);
        let (told, mut heard) = mpsc::channel(HEARD);
        let process = Process::start(program, start.to_string(), told).map_err(|error| Failure::new(Failure::UNSUPPORTED, error.to_string()))?;
        self.process.replace(Some(process));
        let round = self.round.get() + 1;
        self.round.set(round);
        let (own, weak) = (Rc::downgrade(self), Rc::downgrade(host));
        let hears = cx.spawn(async move |cx| {
            while let Some(said) = heard.next().await {
                let Some(host) = weak.upgrade() else { return };
                cx.update(|cx| host.hear_page(said, cx));
            }
            cx.update(|cx| Self::gone(&own, &weak, round, cx));
        });
        let weak = Rc::downgrade(host);
        let waits = cx.spawn(async move |cx| {
            cx.background_executor().timer(SHOWS_WITHIN).await;
            let Some(host) = weak.upgrade().filter(|host| !host.info.borrow().visible) else { return };
            cx.update(|cx| host.fail(Failure::new(Failure::NOT_READY, "the page did not open"), cx));
        });
        self.hears.replace(vec![hears, waits]);
        Ok(())
    }

    fn gone(own: &Weak<Self>, host: &Weak<Inside>, round: u64, cx: &mut App) {
        let (Some(own), Some(host)) = (own.upgrade(), host.upgrade()) else { return };
        if own.round.get() != round {
            return;
        }
        if host.info.borrow().visible {
            if let Some(bridge) = host.callback(cx) {
                bridge.remove_window(&host.at, cx);
            }
        } else {
            host.fail(Failure::new(Failure::NOT_READY, "the page closed before it was shown"), cx);
        }
    }

    pub(super) fn tell(&self, data: &Json) -> Result<(), Failure> {
        let process = self.process.borrow();
        let process = process.as_ref().ok_or_else(|| Failure::new(Failure::NOT_READY, "the page is not shown"))?;
        if process.say(&json!({ "data": data })) { Ok(()) } else { Err(Failure::new("busy", "too much is waiting for the page")) }
    }

    pub(super) fn change(self: &Rc<Self>, host: &Rc<Inside>, request: &UpdateWindow, cx: &mut App) -> Result<(), Failure> {
        if request.title.is_some() || request.bounds.is_some() || request.topmost.is_some() || request.click_through.is_some() {
            return Err(unsupported());
        }
        match request.visible {
            Some(true) => self.open(host, cx),
            Some(false) => {
                self.stop(cx);
                Ok(())
            }
            None => Ok(()),
        }
    }

    pub(super) fn stop(&self, cx: &mut App) {
        self.round.set(self.round.get() + 1);
        let hears = self.hears.take();
        cx.defer(move |_| drop(hears));
        if let Some(process) = self.process.take() {
            let last = process.leave();
            cx.background_spawn(last).detach();
        }
    }
}

impl Inside {
    fn hear_page(&self, said: Said, cx: &mut App) {
        let Some(bridge) = self.callback(cx) else { return };
        match said {
            Said::Ready(()) => {
                if !self.hidden.get() && self.confirm_popup(&bridge, cx) {
                    self.shown(&bridge, true, cx);
                }
            }
            Said::Send(data) => self.said(&bridge, data),
            Said::Frame([left, top, width, height]) => self.frame(&bridge, Rect::new(left, top, width, height), false, cx),
        }
    }

    fn said(&self, bridge: &Bridge, data: Json) {
        bridge.places.said.send(&self.at.plugin, &PageMessage::new(self.at.surface.id.clone(), data));
    }
}

#[cfg(test)]
mod tests;
