#[cfg(not(windows))]
#[path = "native/mac.rs"]
mod system;
#[cfg(windows)]
#[path = "native/win.rs"]
mod system;

mod fetch;
mod process;
mod swap;

use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    sync::Arc,
    time::Duration,
};

use app_kernel::{Kernel, Plugin};
use app_kit::{Look, Theme, on_theme};
use app_shell_core::place::Rect;
use app_shell_ui::{Popup, Stays};
use app_system_base::flow::PerPlugin;
use fuyu_api::{Failure, Json, Manifest, PointEntry};
use fuyu_contracts_island::{PageMessage, UpdateWindow};
use futures::{FutureExt, select_biased};
use gpui::{App, AppContext, Entity, Rgba, Subscription, Task};
use serde_json::json;

use super::{At, Bridge, Inside, reconcile, unsupported, web::{color, look}};
use process::{LEAVES_WITHIN, Process, Said};
use crate::page_program::Slot;

pub(super) use {fetch::Getting, swap::Trouble};

const HEARD: usize = 256;
const SHOWS_WITHIN: Duration = Duration::from_secs(15);

impl Bridge {
    pub fn runs_native_pages_with(&self, program: Slot) {
        self.places.page_program.replace(program);
    }

    pub(super) fn is_native(&self, plugin: &Plugin, point: &PointEntry) -> bool {
        point.extra.contains_key("native_page") && self.places.page_program.borrow().get().is_some_and(|program| program.lets(plugin))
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

type TailSlot = (process::Tail, At, Option<std::sync::Weak<Manifest>>);

fn deliver_tail(
    kernel: Option<&std::sync::Weak<Kernel>>,
    said_bus: &PerPlugin<PageMessage>,
    at: &At,
    owner: Option<&std::sync::Weak<Manifest>>,
    said: Said,
) {
    let Said::Send(data) = said else { return };
    let allowed = match owner {
        None => true,
        Some(expected) => kernel
            .and_then(std::sync::Weak::upgrade)
            .is_some_and(|kernel| reconcile::page_owner_is_current_in(&kernel, &at.plugin, expected)),
    };
    if allowed {
        said_bus.send(&at.plugin, &PageMessage::new(at.surface.id.clone(), data));
    }
}

#[derive(Default)]
pub(super) struct NativePage {
    process: RefCell<Option<Process>>,
    hears: RefCell<Option<Task<()>>>,
    waits: RefCell<Option<Task<()>>>,
    tail: RefCell<Option<TailSlot>>,
    dresses: RefCell<Option<Subscription>>,
    look: RefCell<Json>,
    round: Cell<u64>,
    greeted: Cell<bool>,
    cover: RefCell<Option<Entity<Popup>>>,
}

impl NativePage {
    pub(super) fn open(self: &Rc<Self>, host: &Rc<Inside>, where_it_was: bool, cx: &mut App) -> Result<(), Failure> {
        if let Some(process) = &*self.process.borrow() {
            if let Some(cover) = self.cover.borrow().clone() {
                cover.update(cx, Popup::open);
            }
            process.come_up();
            return Ok(());
        }
        let bridge = host.page_callback(cx).ok_or_else(unsupported)?;
        let misfit = host.page.borrow().as_ref().and_then(|page| page.misfit);
        if let Some(why) = misfit {
            bridge.draws_itself(host, Some(Trouble::Misfit(why)), cx);
            host.answered(Err(unsupported()));
            return Ok(());
        }
        let program = bridge.places.page_program.borrow().get().cloned().ok_or_else(unsupported)?;
        let Some(path) = program.ready() else {
            bridge.waits_for_program(host, cx);
            return Ok(());
        };
        let page = host.page.borrow().clone().ok_or_else(unsupported)?;
        let look = dress(&Theme::of(cx));
        let info = host.info.borrow();
        let place = if host.ready.get() {
            Some((info.bounds.x, info.bounds.y))
        } else {
            bridge.places.put.borrow().get(&host.at.name()).copied().filter(|_| where_it_was && host.stays != Stays::UntilClosed)
        };
        let start = json!({ "start": {
            "folder": page.folder, "file": page.name, "title": info.title,
            "width": info.bounds.width, "height": info.bounds.height, "place": place, "look": look,
        } });
        drop(info);
        let (told, heard, tail) = process::channel(HEARD);
        let process = Process::start(program, path, page.folder, host.at.plugin.clone(), start.to_string(), told).map_err(|error| Failure::new(Failure::UNSUPPORTED, error.to_string()))?;
        self.process.replace(Some(process));
        self.look.replace(look);
        self.greeted.set(false);
        let round = self.round.get() + 1;
        self.round.set(round);
        let (own, weak) = (Rc::downgrade(self), Rc::downgrade(host));
        self.tail.replace(Some((tail, host.at.clone(), host.page_owner.borrow().clone())));
        let hears = cx.spawn(async move |cx| {
            while let Some(said) = heard.next().await {
                let (Some(host), Some(page)) = (weak.upgrade(), own.upgrade()) else { return };
                if page.round.get() != round {
                    return;
                }
                cx.update(|cx| host.hear_page(&page, said, cx));
            }
            if !heard.was_stopped() {
                cx.update(|cx| Self::fell(&own, &weak, round, cx));
            }
        });
        let (own, weak) = (Rc::downgrade(self), Rc::downgrade(host));
        let waits = cx.spawn(async move |cx| {
            cx.background_executor().timer(SHOWS_WITHIN).await;
            if weak.upgrade().is_some_and(|host| !host.info.borrow().visible) {
                cx.update(|cx| Self::fell(&own, &weak, round, cx));
            }
        });
        self.hears.replace(Some(hears));
        self.waits.replace(Some(waits));
        let own = Rc::downgrade(self);
        self.dresses.replace(Some(on_theme(cx, move |cx| {
            if let Some(own) = own.upgrade() {
                own.dress(dress(&Theme::of(cx)));
            }
        })));
        Ok(())
    }

    fn dress(&self, look: Json) {
        if *self.look.borrow() == look {
            return;
        }
        if self.process.borrow().as_ref().is_some_and(|process| process.say(&json!({ "look": look }))) {
            self.look.replace(look);
        }
    }

    fn fell(own: &Weak<Self>, host: &Weak<Inside>, round: u64, cx: &mut App) {
        let (Some(own), Some(host)) = (own.upgrade(), host.upgrade()) else { return };
        if own.round.get() == round && let Some(bridge) = host.page_callback(cx) {
            if own.cover_closed(cx) {
                return host.close_covered(&bridge, &own, cx);
            }
            bridge.page_fell(&host, own.greeted.get(), cx);
        }
    }

    pub(in super::super) fn has_cover(&self) -> bool {
        self.cover.borrow().is_some()
    }

    pub(in super::super) fn cover_closed(&self, cx: &App) -> bool {
        self.cover.borrow().as_ref().is_some_and(|cover| !cover.read(cx).is_open())
    }

    pub(super) fn tell(&self, data: &Json) -> Result<(), Failure> {
        let process = self.process.borrow();
        let process = process.as_ref().ok_or_else(|| Failure::new(Failure::NOT_READY, "the page is not shown"))?;
        if process.say(&json!({ "data": data })) { Ok(()) } else { Err(Failure::new("busy", "too much is waiting for the page")) }
    }

    pub(super) fn change(&self, bridge: &Bridge, request: &UpdateWindow, cx: &mut App) -> Result<(), Failure> {
        if request.topmost.is_some() || request.click_through.is_some() {
            return Err(unsupported());
        }
        if let Some(process) = &*self.process.borrow() {
            let title = request.title.as_ref().map(|title| json!({ "title": title }));
            let frame = request.bounds.map(|to| json!({ "frame": [i64::from(to.x), i64::from(to.y), i64::from(to.width), i64::from(to.height)] }));
            if !title.iter().chain(&frame).all(|order| process.say(order)) {
                return Err(Failure::new("busy", "too much is waiting for the page"));
            }
        }
        if request.visible == Some(false) {
            self.stop(bridge, cx);
        }
        Ok(())
    }

    fn uncover(&self, cx: &mut App) {
        if let Some(cover) = self.cover.take() {
            cover.update(cx, Popup::close);
        }
    }

    pub(super) fn stop(&self, bridge: &Bridge, cx: &mut App) {
        self.uncover(cx);
        self.round.set(self.round.get() + 1);
        self.dresses.take();
        if let Some(waits) = self.waits.take() {
            cx.defer(move |_| drop(waits));
        }
        let tail = self.tail.take();
        if let Some((tail, _, _)) = &tail {
            tail.begin_stop();
        }
        if let Some(hears) = self.hears.take() {
            cx.defer(move |_| drop(hears));
        }
        let left = self.process.take().map(|process| cx.background_spawn(process.leave()));
        if tail.is_some() || left.is_some() {
            let kernel = bridge.kernel().map(|kernel| Arc::downgrade(&kernel));
            let said_bus = bridge.places.said.clone();
            let clock = cx.background_executor().clone();
            let task = cx.background_executor().spawn(async move {
                let drain = async {
                    let Some((tail, at, owner)) = tail else { return };
                    let mut limit = clock.timer(LEAVES_WITHIN).fuse();
                    loop {
                        let said = select_biased! {
                            said = tail.next().fuse() => said,
                            _ = limit => break,
                        };
                        let Some(said) = said else { break };
                        deliver_tail(kernel.as_ref(), &said_bus, &at, owner.as_ref(), said);
                    }
                };
                let leave = async {
                    if let Some(left) = left {
                        left.await;
                    }
                };
                futures::future::join(drain, leave).await;
            });
            bridge.note_leaving_page(task, cx);
        }
    }
}

impl Inside {
    fn hear_page(self: &Rc<Self>, page: &NativePage, said: Said, cx: &mut App) {
        let Some(bridge) = self.page_callback(cx) else { return };
        match said {
            Said::Hello { version, protocol } => {
                log::info!("plugins: the page of {} runs in {version}, protocol {protocol}", self.at.plugin);
                page.greeted.set(true);
            }
            Said::Unfit => page.greeted.set(true),
            Said::Damaged if page.cover_closed(cx) => self.close_covered(&bridge, page, cx),
            Said::Damaged => bridge.waits_for_program(self, cx),
            Said::Ready(()) if page.cover_closed(cx) => self.close_covered(&bridge, page, cx),
            Said::Ready(()) => {
                self.trouble.take();
                page.uncover(cx);
                if !self.hidden.get() && self.confirm_popup(&bridge, cx) {
                    self.shown(&bridge, true, cx);
                }
            }
            Said::Send(data) => self.said(&bridge, data),
            Said::Log(text) => log::info!("plugins: the page of {} says: {text}", self.at.plugin),
            Said::Closed(()) => bridge.remove_window(&self.at, cx),
            Said::Frame([left, top, width, height]) => self.frame(&bridge, Rect::new(left, top, width, height), false, cx),
        }
    }

    pub(in super::super) fn close_covered(&self, bridge: &Bridge, page: &NativePage, cx: &mut App) {
        if self.hidden.get() {
            page.stop(bridge, cx);
            self.seen(bridge, None, cx);
        } else {
            bridge.remove_window(&self.at, cx);
        }
    }

    fn said(&self, bridge: &Bridge, data: Json) {
        bridge.places.said.send(&self.at.plugin, &PageMessage::new(self.at.surface.id.clone(), data));
    }
}

#[cfg(test)]
mod tests;
