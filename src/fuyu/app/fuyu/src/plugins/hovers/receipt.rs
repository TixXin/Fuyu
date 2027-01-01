use std::{sync::Arc, time::Duration};

use app_kernel::{AnswerOutcome::{self, NotQueued, Queued, Stale, Unknown}, PluginRecord};
use app_shell_core::arbiter::limits::{BUTTON_MAX, cut};
use app_shell_ui::{HoverButton, HoverEntry};
use futures::{FutureExt, select_biased};
use gpui::{App, AppContext, SharedString, Task};
use tokio::sync::oneshot::{Receiver, error::TryRecvError};

use super::{Binding, Bridge, Button, Hovers, Point, installed, issue};

const MAX_WAITING: usize = 64;
pub(super) const WAIT: Duration = Duration::from_secs(10);

pub(super) struct Admission {
    label: SharedString,
    name: SharedString,
    state: State,
}

enum State {
    Fresh,
    Pending { attempt: Attempt, _task: Task<()> },
    Finished(AnswerOutcome),
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Attempt {
    key: SharedString,
    index: usize,
    button: String,
    serial: u64,
}

impl Admission {
    pub(super) fn new(entry: &HoverEntry, index: usize) -> Self {
        let button = &entry.buttons[index];
        let name = [&button.name, &button.label, &entry.title].into_iter()
            .find(|name| !name.is_empty()).unwrap_or(&entry.plugin);
        Self { label: button.label.clone(), name: name.clone(), state: State::Fresh }
    }

    pub(super) fn available(&self) -> bool {
        matches!(self.state, State::Fresh | State::Finished(NotQueued))
    }

    fn present(&self, button: &mut HoverButton, chinese: bool) {
        let (short, detail) = match (&self.state, chinese) {
            (State::Fresh, _) => return,
            (State::Pending { .. }, true) => ("等回执", "正在等排队结果"),
            (State::Pending { .. }, false) => ("Sending…", "Waiting for queue confirmation"),
            (State::Finished(NotQueued), true) => ("没排上", "没排上，可以重试"),
            (State::Finished(NotQueued), false) => ("Not queued", "Not queued. Try again"),
            (State::Finished(Queued), true) => ("已排队", "已排队"),
            (State::Finished(Queued), false) => ("Queued", "Queued"),
            (State::Finished(Stale), true) => ("已失效", "这次操作已失效"),
            (State::Finished(Stale), false) => ("Expired", "This action expired"),
            (State::Finished(Unknown), true) => ("结果不明", "排队结果不明，不会重发"),
            (State::Finished(Unknown), false) => ("Unknown", "Queue status unknown. Will not resend"),
        };
        button.busy = matches!(self.state, State::Pending { .. });
        button.disabled = !self.available();
        button.label = if self.label.is_empty() {
            short.into()
        } else {
            cut(&format!("{short} · {}", self.label), BUTTON_MAX).into()
        };
        button.name = if chinese {
            format!("{}，{detail}", self.name).into()
        } else {
            format!("{}, {detail}", self.name).into()
        };
    }
}

impl Button {
    pub(super) fn present(&self, button: &mut HoverButton, chinese: bool) {
        button.action.clone_from(&self.id);
        if let Binding::Sealed(admission) = &self.binding {
            admission.present(button, chinese);
        }
    }

    fn waiting(&self) -> bool {
        matches!(&self.binding, Binding::Sealed(Admission { state: State::Pending { .. }, .. }))
    }
}

impl Hovers {
    pub(super) fn outstanding(&self, key: &SharedString, index: usize) -> Option<&Attempt> {
        let button = self.cards.get(key)?.buttons.get(index)?;
        let Binding::Sealed(admission) = &button.binding else { return None };
        let State::Pending { attempt, .. } = &admission.state else { return None };
        (attempt.button == button.id).then_some(attempt)
    }

    pub(super) fn listen(
        &mut self, bridge: &Bridge, key: &SharedString, index: usize,
        mut receipt: Receiver<AnswerOutcome>, cx: &mut App,
    ) {
        let waiting = self.cards.values().flat_map(|card| &card.buttons)
            .filter(|button| button.waiting()).take(MAX_WAITING).count();
        let Some(card) = self.cards.get_mut(key) else { return };
        let button = &mut card.buttons[index];
        let Binding::Sealed(admission) = &mut button.binding else { return };
        self.next_attempt += 1;
        let serial = self.next_attempt;
        let attempt = Attempt { key: key.clone(), index, button: button.id.clone(), serial };
        let pending = attempt.clone();
        let me = bridge.me.clone();
        let kernel = self.kernel.clone();
        let owner = card.owner.clone();
        let plugin = card.placed.plugin.clone();
        let first = receipt.try_recv();
        let ready = match first {
            Ok(NotQueued) => None,
            Ok(outcome) => Some(outcome),
            Err(TryRecvError::Closed) => Some(Unknown),
            Err(TryRecvError::Empty) => (waiting == MAX_WAITING).then_some(Unknown),
        };
        if let Some(outcome) = ready {
            admission.state = State::Pending { attempt: pending, _task: Task::ready(()) };
            cx.defer(move |cx| {
                if let Some(bridge) = me.upgrade() {
                    bridge.show_receipt(&attempt, Some(outcome), cx);
                }
            });
            return;
        }
        let timeout = cx.background_executor().timer(WAIT);
        let task = cx.spawn(async move |cx| {
            let receive = async {
                if first.is_err() {
                    if let Some(bridge) = me.upgrade() {
                        cx.update(|cx| bridge.show_receipt(&attempt, None, cx));
                    }
                    let outcome = receipt.await.unwrap_or(Unknown);
                    if outcome != NotQueued { return outcome; }
                }
                let original = cx.background_spawn(async move {
                    let Some(kernel) = kernel.upgrade() else { return false };
                    let states = kernel.plugin_states();
                    matches!(states.get(plugin.as_ref()), Some(PluginRecord::Installed(now))
                        if installed(&kernel, &plugin, &owner, now))
                }).await;
                if original { NotQueued } else { Stale }
            };
            let outcome = select_biased! {
                _ = timeout.fuse() => Unknown,
                outcome = receive.fuse() => outcome,
            };
            if let Some(bridge) = me.upgrade() {
                cx.update(|cx| bridge.show_receipt(&attempt, Some(outcome), cx));
            }
        });
        admission.state = State::Pending { attempt: pending, _task: task };
    }

    fn record(&mut self, attempt: &Attempt, outcome: Option<AnswerOutcome>) -> bool {
        let Some(card) = self.cards.get_mut(&attempt.key) else { return false };
        let Some(button) = card.buttons.get_mut(attempt.index) else { return false };
        let Binding::Sealed(admission) = &mut button.binding else { return false };
        let Some(entry) = self.entries.iter_mut().find(|entry| entry.key == attempt.key
            && entry.press_id.as_ref() == Some(&card.id) && entry.revision == card.placed.revision)
        else { return false };
        let Some(spec) = entry.buttons.get_mut(attempt.index) else { return false };
        if spec.action != attempt.button || outcome.is_none() && spec.busy {
            return false;
        }
        if let Some(outcome) = outcome {
            admission.state = State::Finished(outcome);
            if outcome == NotQueued {
                button.id = issue(&mut self.next_press, card.placed.revision);
            }
        }
        button.present(spec, self.chinese);
        true
    }
}

impl Bridge {
    pub(super) fn show_receipt(&self, attempt: &Attempt, outcome: Option<AnswerOutcome>, cx: &mut App) {
        let Some(kernel) = self.kernel() else { return };
        let (island, entries) = {
            let mut hovered = self.hovered.borrow_mut();
            if !hovered.kernel.ptr_eq(&Arc::downgrade(&kernel))
                || hovered.outstanding(&attempt.key, attempt.index) != Some(attempt)
            {
                return;
            }
            let Some(card) = hovered.cards.get(&attempt.key) else { return };
            let current = kernel.placed(Point::Hover);
            if card.owner.strong_count() == 0 || !current.iter().any(|placed| card.matches(placed))
                || self.failed.borrow().contains(&card.at())
            {
                hovered.record(attempt, Some(Stale));
                return;
            }
            if !hovered.record(attempt, outcome) { return; }
            let Some(island) = hovered.island.clone() else { return };
            if !hovered.cards.values().all(|card| current.iter().any(|placed| card.matches(placed))) {
                return;
            }
            (island, hovered.entries.clone())
        };
        if island.update(cx, |island, cx| island.set_hovers(entries, cx)).is_err() {
            self.hovered.borrow_mut().island = None;
        }
    }
}
