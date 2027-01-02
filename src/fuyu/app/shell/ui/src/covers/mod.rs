mod long;
mod window;

use std::collections::BTreeMap;

use app_kit::{
    image_annotate::Mark,
    screen_pick::{Patch, PickEvent, PickScreen, PickSession, PickSpec, PickWindow},
};
use app_shell_core::place::Rect;
use app_shell_native::{Moment, Panel, Reason, screens};
use futures::channel::oneshot;
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, SharedString, Subscription, Task, Window,
};

use window::{Made, Sheet, make};

pub use long::Longs;
#[cfg(test)]
pub(crate) use long::bar_place;

#[cfg(test)]
pub(crate) use window::same_place;

pub struct CoverScreen {
    pub area: Rect,
    pub shot: PickScreen,
}

#[derive(Clone, Debug)]
pub enum CoversEvent {
    Picked(PickEvent),
    NeedsEscape(bool),
    Closed,
}

pub struct Covers {
    session: Entity<PickSession>,
    covers: BTreeMap<u64, Made>,
    making: BTreeMap<u64, Task<()>>,
    pending_windows: BTreeMap<u64, Vec<PickWindow>>,
    areas: Vec<Rect>,
    first: Option<u64>,
    typing: Option<u64>,
    needs_escape: bool,
    over: bool,
    _heard: Subscription,
}

impl EventEmitter<CoversEvent> for Covers {}

impl Covers {
    pub fn open(spec: PickSpec, screens: Vec<CoverScreen>, cx: &mut App) -> Entity<Self> {
        let session = cx.new(|_| PickSession::new());
        cx.new(|cx| {
            let heard = cx.subscribe(&session, |covers: &mut Self, _, event: &PickEvent, cx| {
                cx.emit(CoversEvent::Picked(event.clone()));
                if matches!(event, PickEvent::Cancelled) {
                    covers.close(cx).detach();
                }
            });
            cx.on_release(Self::drop_windows).detach();
            let pointed = screens.iter().find(|screen| screen.shot.under_pointer);
            let mut covers = Self {
                session,
                covers: BTreeMap::new(),
                making: BTreeMap::new(),
                pending_windows: BTreeMap::new(),
                areas: screens.iter().map(|screen| screen.area).collect(),
                first: pointed.or(screens.first()).map(|screen| screen.shot.id),
                typing: None,
                needs_escape: false,
                over: false,
                _heard: heard,
            };
            for screen in screens {
                let id = screen.shot.id;
                if let Some(making) = make(screen, spec.clone(), covers.session.clone(), cx) {
                    covers.making.insert(id, making);
                }
            }
            let soon = cx.weak_entity();
            cx.defer(move |cx| drop(soon.update(cx, |covers, cx| covers.settle(cx))));
            covers
        })
    }

    pub fn is_open(&self) -> bool {
        !self.over
    }

    pub fn needs_escape(&self) -> bool {
        self.needs_escape
    }

    pub fn escape(&mut self, held: bool, cx: &mut Context<Self>) {
        let on = self.typing.or(self.first);
        self.session
            .update(cx, |session, cx| session.escape(held, on, cx));
    }

    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        self.session.update(cx, |session, cx| session.cancel(cx));
    }

    pub fn close(&mut self, cx: &mut Context<Self>) -> Task<bool> {
        if self.over {
            return Task::ready(true);
        }
        self.over = true;
        log::info!("closing the selection windows");
        self.let_them_open();
        let made = std::mem::take(&mut self.covers);
        let front = self.typing.take();
        let (sender, answer) = oneshot::channel();
        let panels: Vec<Panel> = made
            .values()
            .filter_map(|made| made.panel.clone())
            .collect();
        let borrower = front
            .and_then(|id| made.get(&id))
            .and_then(|made| made.panel.clone());
        match borrower.or_else(|| panels.first().cloned()) {
            Some(panel) => panel.soon(move |panel| {
                let holder = panels
                    .iter()
                    .find(|one| one.in_front())
                    .or_else(|| panels.iter().find(|one| one.lender().is_some()))
                    .unwrap_or(panel);
                holder.give_back_keyboard(Reason::Asked);
                panels.iter().for_each(|one| one.show(false));
                log::info!("the selection windows are hidden");
                _ = sender.send(!holder.in_front());
            }),
            None => _ = sender.send(true),
        }
        self.wants_escape(false, cx);
        cx.spawn(async move |covers, cx| {
            let given_back = answer.await.unwrap_or(false);
            cx.update(|cx| made.into_values().for_each(|made| remove(&made, cx)));
            drop(covers.update(cx, |_, cx| cx.emit(CoversEvent::Closed)));
            given_back
        })
    }

    pub fn go_on(&mut self, notice: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.session.update(cx, |session, cx| session.retry(cx));
        let notice = notice.into();
        let holder = self.session.read(cx).holder();
        if let Some(id) = holder.filter(|_| !notice.is_empty()) {
            self.in_cover(id, cx, |sheet, _, cx| {
                sheet.pick.update(cx, |pick, cx| pick.notice(notice, cx));
            });
        }
    }

    pub fn add(&mut self, marks: Vec<Mark>, cx: &mut Context<Self>) {
        if let Some(id) = self.session.read(cx).holder() {
            self.in_cover(id, cx, |sheet, _, cx| {
                sheet.pick.update(cx, |pick, cx| pick.add(marks, cx));
            });
        }
    }

    pub fn patch(&mut self, patches: Vec<Patch>, cx: &mut Context<Self>) {
        if let Some(id) = self.session.read(cx).holder() {
            self.in_cover(id, cx, |sheet, _, cx| {
                sheet.pick.update(cx, |pick, cx| pick.patch(patches, cx));
            });
        }
    }

    pub fn set_windows(&mut self, screen: u64, found: Vec<PickWindow>, cx: &mut Context<Self>) {
        if self.over {
            return;
        }
        if self.making.contains_key(&screen) {
            self.pending_windows.insert(screen, found);
            return;
        }
        self.in_cover(screen, cx, |sheet, _, cx| {
            sheet
                .pick
                .update(cx, |pick, cx| pick.set_windows(found, cx));
        });
    }

    fn in_cover(
        &self,
        screen: u64,
        cx: &mut Context<Self>,
        work: impl FnOnce(&mut Sheet, &mut Window, &mut Context<Sheet>) + 'static,
    ) {
        if let Some(made) = self.covers.get(&screen) {
            let window = made.window;
            cx.defer(move |cx| drop(window.update(cx, work)));
        }
    }

    fn settle(&mut self, cx: &mut Context<Self>) {
        if self.covers.is_empty() && self.making.is_empty() {
            self.cancel(cx);
        } else if self.typing.is_none() {
            self.wants_escape(true, cx);
        }
    }

    fn wants_escape(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.needs_escape != on {
            self.needs_escape = on;
            cx.emit(CoversEvent::NeedsEscape(on));
        }
    }

    fn ready(&mut self, screen: u64, made: Made, cx: &mut Context<Self>) {
        if self.over {
            return cx.defer(move |cx| remove(&made, cx));
        }
        self.making.remove(&screen);
        self.covers.insert(screen, made);
        if let Some(found) = self.pending_windows.remove(&screen) {
            self.set_windows(screen, found, cx);
        }
        if self.first == Some(screen) {
            self.take_keyboard(screen, cx);
        }
    }

    fn failed(&mut self, screen: u64, cx: &mut Context<Self>) {
        self.making.remove(&screen);
        self.pending_windows.remove(&screen);
        self.settle(cx);
    }

    pub(crate) fn touched(&mut self, screen: u64, cx: &mut Context<Self>) {
        if self.typing != Some(screen) && !self.over {
            self.take_keyboard(screen, cx);
        }
    }

    fn panel(&self, screen: u64) -> Option<&Panel> {
        self.covers.get(&screen)?.panel.as_ref()
    }

    fn take_keyboard(&mut self, screen: u64, cx: &mut Context<Self>) {
        let preferred = self.typing.and_then(|id| self.panel(id)).cloned();
        let others: Vec<Panel> = self
            .covers
            .iter()
            .filter(|(id, _)| **id != screen)
            .filter_map(|(_, made)| made.panel.clone())
            .collect();
        let (sender, answer) = oneshot::channel();
        match self.panel(screen) {
            Some(panel) => panel.soon(move |panel| {
                let before = others
                    .iter()
                    .find(|one| one.in_front())
                    .or_else(|| others.iter().find(|one| one.lender().is_some()))
                    .or(preferred.as_ref());
                let took = match before {
                    Some(before) => panel.take_keyboard_from(before, Reason::Asked),
                    None => panel.take_keyboard(Reason::Asked),
                };
                _ = sender.send(took);
            }),
            None => _ = sender.send(true),
        }
        cx.spawn(async move |covers, cx| {
            let took = answer.await.unwrap_or(false);
            drop(covers.update(cx, |covers, cx| covers.took_keyboard(screen, took, cx)));
        })
        .detach();
    }

    fn took_keyboard(&mut self, screen: u64, took: bool, cx: &mut Context<Self>) {
        if self.over {
            return;
        }
        if took {
            self.typing = Some(screen);
            self.in_cover(screen, cx, |sheet, window, cx| sheet.focus(window, cx));
        } else {
            log::warn!("the cover over screen {screen} did not get the keyboard");
        }
        self.wants_escape(self.typing.is_none(), cx);
    }

    pub(crate) fn hear(&mut self, screen: u64, moment: Moment, cx: &mut Context<Self>) {
        if self.over {
            return;
        }
        match moment {
            Moment::Activated => {
                self.typing = Some(screen);
                self.wants_escape(false, cx);
            }
            Moment::Deactivated if self.typing == Some(screen) => {
                self.typing = None;
                self.wants_escape(true, cx);
            }
            Moment::ScreensChanged => {
                let now = screens();
                let there = |area: &Rect| {
                    now.iter().any(|screen| {
                        let at = screen.area;
                        *area == Rect::new(at.left, at.top, at.width(), at.height())
                    })
                };
                if !self.areas.iter().all(there) {
                    self.cancel(cx);
                }
            }
            _ => {}
        }
    }

    fn let_them_open(&mut self) {
        self.pending_windows.clear();
        let making = std::mem::take(&mut self.making);
        making.into_values().for_each(Task::detach);
    }

    fn drop_windows(&mut self, cx: &mut App) {
        self.let_them_open();
        for cover in std::mem::take(&mut self.covers).into_values() {
            cx.defer(move |cx| remove(&cover, cx));
        }
    }
}

fn remove(made: &Made, cx: &mut App) {
    drop(
        made.window
            .update(cx, |_, window, _| window.remove_window()),
    );
}
