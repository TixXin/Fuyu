use std::{
    any::Any,
    collections::HashMap,
    rc::{Rc, Weak},
};

use app_kit::Theme;
use app_shell_core::tray::{Deed, TraySettings};
use gpui::{
    AccessibleAction, App, Context, Div, InteractiveElement, KeyDownEvent, Role, SharedString,
    Stateful, StatefulInteractiveElement, WeakEntity, Window, accesskit,
};

use super::{Card, TrayCard, TrayState};
use crate::Standing;

type Deliver = Rc<dyn Fn(&mut App)>;

struct Ticket {
    turn: u64,
    deliver: Deliver,
}

#[derive(Clone)]
pub(super) struct Button {
    pub(super) turn: u64,
    ticket: Weak<Ticket>,
}

struct Target {
    card: Card,
    basis: Rc<dyn Any>,
    deliver: Deliver,
    shown: Option<Rc<Ticket>>,
}

impl Target {
    fn renew(&mut self, turn: &mut u64) {
        *turn += 1;
        self.shown = Some(Rc::new(Ticket {
            turn: *turn,
            deliver: self.deliver.clone(),
        }));
    }
}

#[derive(Default)]
pub(super) struct Retries {
    targets: Option<HashMap<SharedString, Target>>,
    turn: u64,
}

impl Retries {
    pub(super) fn button(&self, card: &Card) -> Option<Button> {
        let target = self.targets.as_ref()?.get(&card.plugin)?;
        let ticket = target.shown.as_ref()?;
        (target.card == *card).then(|| Button {
            turn: ticket.turn,
            ticket: Rc::downgrade(ticket),
        })
    }

    pub(super) fn retain(&mut self, state: &TrayState) {
        if let Some(targets) = &mut self.targets {
            targets.retain(|_, target| state.cards.contains(&target.card));
        }
    }

    pub(super) fn show(&mut self, state: &TrayState, settings: &TraySettings) {
        let Some(targets) = &mut self.targets else { return };
        if targets.is_empty() {
            return;
        }
        let shown = state.shown_cards(settings);
        for target in targets.values_mut() {
            if !shown.contains(&target.card) {
                target.shown = None;
            } else if target.shown.is_none() {
                target.renew(&mut self.turn);
            }
        }
    }

    pub(super) fn closed(&mut self) {
        if let Some(targets) = &mut self.targets {
            for target in targets.values_mut().filter(|target| target.shown.is_some()) {
                target.renew(&mut self.turn);
            }
        }
    }
}

impl TrayCard {
    pub fn update_with_retries<T: PartialEq + 'static>(
        &mut self,
        cards: Vec<(Card, Option<T>)>,
        deliver: impl Fn(&str, &T, &mut App) + 'static,
        change: impl FnOnce(&mut TrayState),
        cx: &mut Context<Self>,
    ) {
        let mut state = self.state.clone();
        change(&mut state);
        state.cards.clear();
        let mut changed = self.retries.targets.is_none();
        let mut old = self.retries.targets.take().unwrap_or_default();
        let mut targets = HashMap::new();
        let deliver = Rc::new(deliver);
        for (card, basis) in cards {
            if card.standing == Standing::Stuck && let Some(basis) = basis {
                let plugin = card.plugin.clone();
                let kept = old.remove(&plugin).filter(|target| {
                    target.card == card && target.basis.downcast_ref::<T>() == Some(&basis)
                });
                let target = kept.unwrap_or_else(|| {
                    changed = true;
                    let basis = Rc::new(basis);
                    let (send, proof, id) = (deliver.clone(), basis.clone(), plugin.clone());
                    Target {
                        card: card.clone(),
                        basis,
                        deliver: Rc::new(move |cx| send(&id, &proof, cx)),
                        shown: None,
                    }
                });
                targets.insert(plugin, target);
            }
            state.cards.push(card);
        }
        self.retries.targets = Some(targets);
        self.retries.show(&state, &self.settings);
        self.replace_state(state, changed || !old.is_empty(), cx);
    }

    fn press_retry(&mut self, plugin: &SharedString, button: Option<&Button>, cx: &mut Context<Self>) {
        if self.retries.targets.is_none() {
            self.act(Deed::Retry { plugin: plugin.to_string() }, cx);
            return;
        }
        let Some(button) = button else { return };
        let ticket = button.ticket.clone();
        let tray = cx.weak_entity();
        self.refresh(cx);
        cx.defer(move |cx| {
            let Some(ticket) = ticket.upgrade() else { return };
            if tray.read_with(cx, |tray, cx| tray.is_open(cx)).unwrap_or(false) {
                (ticket.deliver)(cx);
            }
        });
    }

    pub(super) fn retry_button(
        &mut self,
        plugin: SharedString,
        button: Option<Button>,
        name: SharedString,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = format!("retry\n{plugin}");
        let accessible = accessible_retry(cx.weak_entity(), plugin.clone(), button.clone());
        self.tap_shell(id, name, Role::Button, theme, cx)
            .on_click(cx.listener(move |tray, _, _, cx| {
                cx.stop_propagation();
                tray.press_retry(&plugin, button.as_ref(), cx);
            }))
            .capture_key_down(|event: &KeyDownEvent, window, _| {
                if event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    window.prevent_default();
                }
            })
            .on_a11y_action(AccessibleAction::Click, accessible)
    }
}

pub(super) fn accessible_retry(
    tray: WeakEntity<TrayCard>,
    plugin: SharedString,
    button: Option<Button>,
) -> impl Fn(Option<&accesskit::ActionData>, &mut Window, &mut App) {
    move |_, _, cx| {
        drop(tray.update(cx, |tray, cx| tray.press_retry(&plugin, button.as_ref(), cx)));
    }
}
