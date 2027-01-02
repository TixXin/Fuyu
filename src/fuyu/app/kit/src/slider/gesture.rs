use gpui::{App, Context, EntityId, Pixels, Subscription, Window};

use super::{Choose, Moving, now_ms};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SlideId {
    pub control: EntityId,
    pub sequence: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlidePhase {
    Start,
    Move,
    Commit,
    Unchanged,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlideEvent {
    pub id: SlideId,
    pub origin: Option<f64>,
    pub start: f64,
    pub value: f64,
    pub phase: SlidePhase,
}

pub(super) struct Gesture {
    event: SlideEvent,
    listener: Option<Choose<SlideEvent>>,
    pub(super) dragging: bool,
    pub(super) held_at: Option<Pixels>,
    _activation: Subscription,
    _watch: Option<Subscription>,
    _release: Subscription,
}

impl Gesture {
    pub(super) fn new(state: &Moving, listener: Option<Choose<SlideEvent>>, window: &mut Window, cx: &mut Context<Moving>) -> Self {
        let id = SlideId { control: cx.entity_id(), sequence: state.sequence };
        let source = state.bound.as_ref().map_or(&state.source, |live| live.read(cx));
        let origin = source.at(now_ms(cx)).filter(|value| !source.unknown && value.is_finite());
        let start = state.value();
        let owner = window.window_handle();
        Self {
            event: SlideEvent { id, origin, start, value: start, phase: SlidePhase::Start },
            listener,
            dragging: false,
            held_at: None,
            _activation: cx.observe_window_activation(window, |state, window, cx| {
                if !window.is_window_active() {
                    state.invalidate(window, cx);
                    cx.notify();
                }
            }),
            _watch: state.bound.as_ref().map(|live| cx.observe_in(live, window, |state, live, window, cx| {
                if live.read(cx).read_only {
                    state.invalidate(window, cx);
                    cx.notify();
                }
            })),
            _release: cx.on_release(move |state, cx| {
                if let Some(notice) = state.discard() {
                    cx.defer(move |cx| {
                        let _ = owner.update(cx, |_, window, cx| notice.send(window, cx));
                    });
                }
            }),
        }
    }

    pub(super) fn moved(&self) -> bool {
        self.event.phase == SlidePhase::Move
    }

    pub(super) fn movement(&mut self, value: f64) -> Option<Notice> {
        self.event.value = value;
        self.event.phase = SlidePhase::Move;
        self.notice(SlidePhase::Move)
    }

    pub(super) fn notice(&self, phase: SlidePhase) -> Option<Notice> {
        Some(Notice(self.listener.clone()?, SlideEvent { phase, ..self.event }))
    }
}

pub(super) struct Notice(Choose<SlideEvent>, SlideEvent);

impl Notice {
    pub(super) fn send(self, window: &mut Window, cx: &mut App) {
        (self.0)(self.1, window, cx);
    }
}
