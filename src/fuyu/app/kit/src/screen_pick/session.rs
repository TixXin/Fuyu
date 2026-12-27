use std::{collections::BTreeSet, time::Duration};

use gpui::{Context, EventEmitter, SharedString, Task};

use crate::{
    control::clock,
    image_annotate::{Cut, Mark, Picture, Style},
    theme::Motion,
};

const PATIENCE: Duration = Motion::STANDARD.discard;
const SAME_PRESS: Duration = Motion::STANDARD.echo;

#[derive(Clone, Debug)]
pub struct Picked {
    pub screen: u64,
    pub area: Cut,
    pub window: Option<u64>,
    pub marks: Vec<Mark>,
    pub picture: Picture,
}

#[derive(Clone, Debug)]
pub enum PickEvent {
    Done(Box<Picked>),
    Button(SharedString, Box<Picked>),
    Cancelled,
    Color(SharedString),
    Hints(bool),
    Styled(Style),
}

#[derive(Default)]
pub struct PickSession {
    holder: Option<u64>,
    screens: BTreeSet<u64>,
    unsaved: BTreeSet<u64>,
    asked: Option<(Duration, u64)>,
    forgetting: Option<Task<()>>,
    delivery: Option<Task<()>>,
    over: bool,
    cancelled: bool,
}

impl EventEmitter<PickEvent> for PickSession {}

impl PickSession {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn holder(&self) -> Option<u64> {
        self.holder
    }

    pub fn over(&self) -> bool {
        self.over
    }

    pub(super) fn delivering(&self) -> bool {
        self.delivery.is_some()
    }

    pub fn unsaved(&self) -> bool {
        !self.unsaved.is_empty()
    }

    pub fn asking_on(&self) -> Option<u64> {
        self.asked.map(|asked| asked.1)
    }

    pub(super) fn join(&mut self, screen: u64) {
        self.screens.insert(screen);
    }

    pub(super) fn claim(&mut self, screen: u64, cx: &mut Context<Self>) {
        if self.holder != Some(screen) {
            self.delivery = None;
            self.holder = Some(screen);
            cx.notify();
        }
    }

    pub(super) fn set_unsaved(&mut self, screen: u64, unsaved: bool, cx: &mut Context<Self>) {
        let changed = if unsaved { self.unsaved.insert(screen) } else { self.unsaved.remove(&screen) };
        if changed {
            self.asked = None;
            cx.notify();
        }
    }

    pub fn escape(&mut self, held: bool, on: Option<u64>, cx: &mut Context<Self>) {
        if self.over || !self.unsaved() {
            return self.cancel(cx);
        }
        if held {
            return;
        }
        let now = clock(cx);
        match self.asked.map(|asked| now.saturating_sub(asked.0)) {
            Some(since) if since < SAME_PRESS => {}
            Some(since) if since <= PATIENCE => self.cancel(cx),
            _ => {
                let Some(screen) = on.or(self.holder).or_else(|| self.screens.first().copied()) else { return };
                self.asked = Some((now, screen));
                self.forgetting = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(PATIENCE).await;
                    let _ = this.update(cx, |this, cx| {
                        this.asked = None;
                        cx.notify();
                    });
                }));
                cx.notify();
            }
        }
    }

    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        self.finish(PickEvent::Cancelled, cx);
    }

    pub(super) fn deliver(
        &mut self,
        made: Task<Option<(Picture, Vec<Mark>)>>,
        event: impl FnOnce(Picture, Vec<Mark>, &mut Context<Self>) -> PickEvent + 'static,
        cx: &mut Context<Self>,
    ) {
        self.delivery = Some(cx.spawn(async move |session, cx| {
            let result = made.await;
            drop(session.update(cx, |session, cx| {
                session.delivery = None;
                let Some((picture, marks)) = result else { return };
                let event = event(picture, marks, cx);
                if matches!(event, PickEvent::Button(..)) {
                    session.tell(event, cx);
                } else {
                    session.finish(event, cx);
                }
            }));
        }));
    }

    pub(super) fn finish(&mut self, event: PickEvent, cx: &mut Context<Self>) {
        let cancels = matches!(event, PickEvent::Cancelled);
        if self.cancelled || (self.over && !cancels) {
            return;
        }
        self.delivery = None;
        self.over = true;
        self.cancelled = cancels;
        self.asked = None;
        cx.emit(event);
        cx.notify();
    }

    pub(super) fn tell(&mut self, event: PickEvent, cx: &mut Context<Self>) {
        cx.emit(event);
    }

    pub fn retry(&mut self, cx: &mut Context<Self>) {
        self.delivery = None;
        self.over = false;
        self.cancelled = false;
        cx.notify();
    }
}
