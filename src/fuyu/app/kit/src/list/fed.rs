use std::time::Duration;

use gpui::{Context, Entity, FocusHandle, Focusable, Keystroke, Subscription, WeakEntity, Window};

use crate::{control::clock, input::{Input, InputSent, Told}, theme::Theme};

use super::{List, ListDone, row_acts::Peek, rows::Item};

const WORDS: [&str; 10] = ["a", "c", "v", "x", "y", "z", "left", "right", "backspace", "delete"];
const STUCK: Duration = Duration::from_millis(1200);

pub(super) struct Fed {
    input: WeakEntity<Input>,
    handle: FocusHandle,
    wiping: Option<Duration>,
    pub waiting: bool,
    _heard: [Subscription; 4],
}

impl List {
    pub fn fed_by(&mut self, input: Option<&Entity<Input>>, cx: &mut Context<Self>) {
        let old = self.fed.as_ref().map(|fed| fed.input.entity_id());
        if old == input.map(Entity::entity_id) {
            return;
        }
        self.reveal = None;
        self.space_gone(cx);
        let this = cx.weak_entity();
        self.fed = input.map(|input| Fed {
            input: input.downgrade(),
            handle: input.focus_handle(cx),
            wiping: None,
            waiting: false,
            _heard: [
                cx.observe(input, |_, _, cx| cx.notify()),
                cx.subscribe(input, |this, _, _: &InputSent, cx| {
                    if let Some(fed) = &mut this.fed {
                        fed.waiting = true;
                    }
                    this.picks.cancel();
                    this.rest.discard();
                    this.held.stale(this.spec.total);
                    this.restart(cx);
                }),
                cx.subscribe(input, |this, _, told: &Told, cx| match told {
                    Told::SpaceUp => this.fed_up(cx),
                    Told::Reset => this.restart(cx),
                }),
                cx.intercept_keystrokes(move |event, window, cx| {
                    let taken = this.update(cx, |this, cx| {
                        let taken = this.feed(&event.keystroke, window, cx);
                        if taken {
                            this.rest.acted = Some(clock(cx));
                        }
                        taken
                    });
                    if taken.unwrap_or(false) {
                        cx.stop_propagation();
                    }
                }),
            ],
        });
        cx.notify();
    }

    pub(super) fn is_fed(&self, window: &Window) -> bool {
        self.fed.as_ref().is_some_and(|fed| fed.handle.is_focused(window))
    }

    pub(super) fn home(&self) -> &FocusHandle {
        self.fed.as_ref().map_or(&self.handle, |fed| &fed.handle)
    }

    pub(super) fn keep_box(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.acts.renaming.is_none() {
            window.focus(&self.home().clone(), cx);
            window.prevent_default();
        }
    }

    fn restart(&mut self, cx: &mut Context<Self>) {
        self.space_gone(cx);
        self.start_over(cx);
        self.stand(0);
        self.state.scroll_to_reveal_item(0);
        cx.notify();
    }

    pub(super) fn off_heads(&mut self) {
        if matches!(self.items.get(self.at), Some(Item::Head(_)))
            && let Some(row) = self.next_row(self.at, true, 1).or_else(|| self.next_row(self.at, false, 1))
        {
            self.at = row;
        }
    }

    fn next_row(&self, from: usize, down: bool, steps: usize) -> Option<usize> {
        let is_row = |at: &usize| matches!(self.items.get(*at), Some(Item::Row(_)));
        if down { (from + 1..self.items.len()).filter(is_row).take(steps).last() } else { (0..from).rev().filter(is_row).take(steps).last() }
    }

    fn is_wiping(&mut self, empty: bool, now: Duration) -> bool {
        let Some(fed) = &mut self.fed else {
            return false;
        };
        let runs_on = empty && fed.wiping.is_some_and(|at| now.saturating_sub(at) < STUCK);
        fed.wiping = (runs_on || !empty).then_some(now);
        runs_on
    }

    fn feed(&mut self, stroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(input) = self.fed.as_ref().filter(|fed| fed.handle.is_focused(window)).and_then(|fed| fed.input.upgrade()) else {
            return false;
        };
        let (empty, busy, unsent) = {
            let input = input.read(cx);
            (input.text(cx).is_empty(), input.composing(window, cx), input.unsent(cx).is_some())
        };
        let (key, held) = (stroke.key.as_str(), stroke.modifiers);
        if key == "backspace" && held.modified() && !busy && self.is_wiping(empty, clock(cx)) {
            return true;
        }
        if busy || self.items.is_empty() {
            return false;
        }
        if key == "escape" && !held.modified() && matches!(self.acts.peek, Peek::Kept(_)) {
            self.space_gone(cx);
            return true;
        }
        self.off_heads();
        if held.modified() {
            let typed = held.shift && !(held.control || held.alt || held.platform || held.function);
            let edits = !empty && WORDS.contains(&key) || key == "v";
            return !edits && (!typed || key.chars().count() > 1 && key != "space") && self.fed_steer(stroke, window, cx);
        }
        let digit = key.parse::<usize>().ok().filter(|digit| (1..=9).contains(digit));
        match key {
            "up" => self.walk(false, 1, cx),
            "down" => self.walk(true, 1, cx),
            "pageup" => self.walk(false, 10, cx),
            "pagedown" => self.walk(true, 10, cx),
            "home" if empty => self.walk(false, usize::MAX, cx),
            "end" if empty => self.walk(true, usize::MAX, cx),
            "enter" if !unsent && matches!(self.items.get(self.at), Some(Item::Row(_))) => {
                if self.id_here().is_some() && !self.open_here(cx) {
                    self.act(self.at, super::pick::How::Plain, cx);
                }
            }
            "space" if empty && self.ways.peeks => self.fed_down(cx),
            "delete" if empty => return self.row_key(stroke, window, cx),
            "f2" => return self.row_key(stroke, window, cx),
            _ => return empty && digit.is_some_and(|digit| self.digit(digit, cx)),
        }
        true
    }

    fn fed_steer(&mut self, stroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let sweeps = stroke.modifiers.shift && self.ways.many && matches!(stroke.key.as_str(), "up" | "down");
        let bare = stroke.modifiers.shift && !stroke.modifiers.control && !stroke.modifiers.alt && !stroke.modifiers.platform;
        if bare && !sweeps { self.row_key(stroke, window, cx) } else { self.steer(stroke, window, cx) }
    }

    fn walk(&mut self, down: bool, steps: usize, cx: &mut Context<Self>) {
        let Some(next) = self.next_row(self.at, down, steps) else {
            if matches!(self.items.get(self.at), Some(Item::Row(_))) {
                self.locate(self.at, true);
                cx.notify();
            }
            return;
        };
        self.locate(next, true);
        self.stand(next);
        if matches!(self.acts.peek, Peek::Kept(_) | Peek::Showing(_))
            && let Some(id) = self.id_here()
        {
            let kept = matches!(self.acts.peek, Peek::Kept(_));
            self.space_gone(cx);
            cx.emit(ListDone::Peek { id: id.clone(), on: true });
            self.acts.peek = if kept { Peek::Kept(id) } else { Peek::Showing(id) };
        }
        cx.notify();
    }

    fn fed_down(&mut self, cx: &mut Context<Self>) {
        if matches!(self.acts.peek, Peek::Kept(_)) {
            self.space_gone(cx);
            self.acts.peek = Peek::Spent;
        } else {
            self.space_down(Theme::of(cx).motion.hold, cx);
        }
    }

    fn fed_up(&mut self, cx: &mut Context<Self>) {
        match &self.acts.peek {
            Peek::Down { .. } => {
                self.acts.peek = Peek::Up;
                if let Some(id) = self.id_here() {
                    self.acts.peek = Peek::Kept(id.clone());
                    cx.emit(ListDone::Peek { id, on: true });
                }
            }
            Peek::Showing(_) => self.space_gone(cx),
            Peek::Spent => self.acts.peek = Peek::Up,
            Peek::Up | Peek::Kept(_) => {}
        }
    }
}
