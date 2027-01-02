use std::time::{Duration, Instant};

use app_kit::{Theme, input::{EditorFocus, editor_focus}};
use app_shell_native::{Panel, Reason};
use gpui::{App, Context, KeyDownEvent, Task, Window};

use super::{
    Desktop, Seat,
    sheet::Sheet,
};
use crate::{NotBack, back};

const FRESH: Duration = Duration::from_secs(1);

fn is_writing(window: &Window, cx: &App) -> bool {
    matches!(
        editor_focus(window, cx),
        EditorFocus::Empty | EditorFocus::Filled | EditorFocus::Arrows | EditorFocus::Composing
    )
}

impl Sheet {
    pub(super) fn pressed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.popups.is_open() && is_writing(window, cx) {
            window.blur(cx);
        }
        self.pressed = Some(Instant::now());
        self.look_at_keys(window, cx);
    }

    pub(super) fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape"
            && !event.keystroke.modifiers.modified()
            && matches!(
                editor_focus(window, cx),
                EditorFocus::Empty | EditorFocus::Filled | EditorFocus::Arrows
            )
        {
            cx.defer_in(window, |sheet, window, cx| {
                window.blur(cx);
                sheet.look_at_keys(window, cx);
            });
        }
    }

    pub(super) fn is_text(window: &Window, cx: &App) -> bool {
        is_writing(window, cx)
    }

    pub(super) fn look_at_keys(&self, window: &Window, cx: &mut Context<Self>) {
        cx.defer_in(window, |sheet, window, cx| {
            let is_fresh = sheet.pressed.is_some_and(|at| at.elapsed() < FRESH);
            let wants = is_writing(window, cx);
            let id = sheet.shown.piece.id.clone();
            drop(sheet.desktop.update(cx, |desktop, cx| match wants {
                true if is_fresh => desktop.write(&id, cx),
                true => {}
                false => desktop.stop_writing(Some(&id), cx),
            }));
        });
    }
}

impl Desktop {
    fn panel(&self, card: &str) -> Option<&Panel> {
        self.seats.get(card)?.panel.as_ref()
    }

    fn write(&mut self, card: &str, cx: &mut Context<Self>) {
        if !self.accepts_input(card) {
            return;
        }
        if self.writing.as_deref() != Some(card) {
            self.stop_writing(None, cx);
            self.writing = Some(card.to_owned());
        }
        if let Some(panel) = self.panel(card).filter(|panel| !panel.in_front()) {
            panel.soon(|panel| _ = panel.take_keyboard(Reason::Asked));
        }
    }

    fn stop_writing(&mut self, only: Option<&str>, cx: &mut Context<Self>) {
        let is_other = only.is_some_and(|only| self.writing.as_deref() != Some(only));
        let Some(card) = self.writing.take_if(|_| !is_other) else {
            return;
        };
        if let Some(panel) = self.panel(&card) {
            panel.soon(|panel| panel.give_back_keyboard(Reason::Asked));
        }
        self.blur(&card, false, cx);
    }

    pub(super) fn accepts_input(&self, card: &str) -> bool {
        self.seats
            .get(card)
            .is_some_and(|seat| seat.at.is_some() && !seat.through)
    }

    pub(super) fn release_input(&mut self, card: &str, cx: &mut Context<Self>) {
        self.hold.take_if(|hold| hold.now.id == card);
        let writing = self.writing.take_if(|id| id == card).is_some();
        if let Some(panel) = self.panel(card).filter(|panel| writing || panel.in_front()) {
            panel.soon(|panel| panel.give_back_keyboard(Reason::Asked));
        }
        self.blur(card, true, cx);
    }

    fn blur(&self, card: &str, forget_press: bool, cx: &mut Context<Self>) {
        if let Some(window) = self.seats.get(card).and_then(|seat| seat.window) {
            cx.defer(move |cx| {
                drop(window.update(cx, |sheet, window, cx| {
                    if forget_press {
                        sheet.pressed = None;
                    }
                    window.blur(cx);
                }));
            });
        }
    }

    pub(super) fn left(&mut self, card: &str, cx: &mut Context<Self>) {
        if self.panel(card).is_none_or(|panel| !panel.in_front()) {
            self.stop_writing(Some(card), cx);
        }
    }

    pub fn hand_back(&mut self, cx: &mut Context<Self>) -> Task<Result<(), NotBack>> {
        let held = self.seats.keys().find_map(|card| {
            let panel = self.panel(card).filter(|panel| panel.in_front())?;
            Some((card.clone(), panel.clone()))
        });
        let Some((card, panel)) = held else {
            return Task::ready(Ok(()));
        };
        let back = back::hand_back(&panel, cx);
        self.release_input(&card, cx);
        back
    }

    pub(super) fn touched(&mut self, card: &str, cx: &mut Context<Self>) {
        if self.writing.as_deref().is_some_and(|writing| writing != card) {
            self.stop_writing(None, cx);
        }
    }
}

pub(super) fn close(seat: Seat, cx: &mut App) {
    let Seat { window, panel, .. } = seat;
    let has_keyboard = panel.as_ref().is_some_and(Panel::in_front);
    let remove = move |cx: &mut App| {
        if let Some(window) = window {
            drop(window.update(cx, |_, window, _| window.remove_window()));
        }
    };
    let Some(panel) = panel.filter(|_| has_keyboard) else {
        cx.defer(remove);
        return;
    };
    panel.soon(|panel| {
        panel.give_back_keyboard(Reason::Asked);
        panel.show(false);
    });
    let handed_over = Theme::of(cx).motion.echo;
    cx.spawn(async move |cx| {
        cx.background_executor().timer(handed_over).await;
        drop(panel);
        cx.update(remove);
    })
    .detach();
}
