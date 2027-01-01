use app_kit::{Lang, Size, button::{Button, ButtonStyle}, input::{MenuActivity, MenuSample}};
use gpui::{
    App, Context, FocusHandle, InteractiveElement, IntoElement, MouseButton, ParentElement, RenderOnce,
    Styled, WeakEntity, Window, div, prelude::FluentBuilder, relative,
};

use super::{FreshSettings, Going, Good, Moved, Place, PutError, Request, TryUpdate, Word, action, is_barred, moved_word, target};
use crate::{Hitch, ShopOffer, fresh::plugins::views::{View, say}, spec::said};

#[derive(IntoElement)]
pub(in crate::fresh) struct Control {
    view: WeakEntity<FreshSettings>,
    button: Button,
    request: Option<Request>,
    prepare: bool,
    wide: bool,
}

impl Control {
    pub(in crate::fresh) fn style(mut self, style: ButtonStyle) -> Self {
        self.button = self.button.style(style);
        self
    }

    pub(in crate::fresh) fn wide(mut self, wide: bool) -> Self {
        self.button = self.button.wide(wide);
        self.wide = wide;
        self
    }

    pub(in crate::fresh) fn size(mut self, size: Size) -> Self {
        self.button = self.button.size(size);
        self
    }
}

struct Shown {
    focus: FocusHandle,
    focused: bool,
    number: usize,
    down: Option<&'static str>,
    request: Option<Request>,
    menu: Option<MenuSample>,
}

impl Shown {
    fn invalidate(&mut self) {
        self.number += 1;
        self.down = None;
    }

    fn bind(&mut self, request: Option<Request>) {
        let same = match (&self.request, &request) {
            (Some(before), Some(now)) => before.same(now),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.invalidate();
            self.request = request;
        }
    }
}

impl RenderOnce for Control {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { view, button, request, prepare, wide } = self;
        let state = window.use_keyed_state("market-offer", cx, |_, cx| Shown {
            focus: cx.focus_handle(),
            focused: false,
            number: 0,
            down: None,
            request: None,
            menu: None,
        });
        state.update(cx, |shown, cx| {
            let focused = shown.focus.contains_focused(window, cx);
            if shown.focused && !focused {
                shown.invalidate();
            }
            shown.focused = focused;
            shown.bind(request);
        });
        let shown = state.read(cx);
        let number = shown.number;
        let held = state.downgrade();
        let button = button.when(prepare || shown.request.is_some(), |button| button.on_press(move |window, cx| {
            let Some(held) = held.upgrade() else { return };
            let sample = held.update(cx, |shown, _| shown.menu.take());
            if sample.is_some_and(|sample| sample.check(window, cx) != MenuActivity::Idle) {
                return;
            }
            let shown = held.read(cx);
            if shown.number != number {
                return;
            }
            match shown.request.clone() {
                Some(request) => view.try_update(cx, |this, cx| this.submit_offer(request, cx)),
                None => view.try_update(cx, |this, cx| this.prepare_node(cx)),
            };
        }));
        let pressed = state.clone();
        let touched = state.clone();
        div().id("market-action").flex_none().flex().max_w(relative(1.0)).when(wide, |row| row.w_full())
            .track_focus(&shown.focus)
            .capture_any_mouse_down(move |event, window, cx| {
                if event.button == MouseButton::Left {
                    let sample = MenuSample::take(window, cx);
                    touched.update(cx, |shown, _| shown.menu = Some(sample));
                }
            })
            .capture_key_down(move |event, window, cx| {
                let key = match event.keystroke.key.as_str() {
                    "enter" => Some("enter"),
                    "space" => Some("space"),
                    _ => None,
                };
                if event.is_held && key.is_some() {
                    window.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                let sample = key.map(|_| MenuSample::take(window, cx));
                pressed.update(cx, |shown, _| {
                    shown.down = key.filter(|_| shown.number == number && !event.keystroke.modifiers.modified());
                    shown.menu = sample.or_else(|| shown.menu.take());
                });
            })
            .capture_key_up(move |event, window, cx| {
                let key = event.keystroke.key.as_str();
                let down = state.update(cx, |shown, _| shown.down.take());
                if matches!(key, "enter" | "space") && down != Some(key) {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            })
            .child(div().id(("put-slot", number)).flex().when(wide, |row| row.w_full()).child(button))
    }
}

impl FreshSettings {
    fn prepare_button(&self, good: &Good, lang: Lang) -> Option<Button> {
        if !self.is_node_missing_for(&good.id) || self.source.node_manager().is_none() {
            return None;
        }
        let label = say(lang, ("准备 Node", "Prepare Node"));
        Some(Button::new("prepare-node", label.clone())
            .name(format!("{}: {label}", said(&good.title, lang)))
            .style(ButtonStyle::Primary)
            .busy(self.node.busy)
            .disabled(self.node_blocked(good)))
    }

    pub(in crate::fresh) fn put_button(&self, good: &Good, lang: Lang, cx: &Context<Self>) -> Option<Control> {
        self.offer_control(good, None, lang, cx)
    }

    pub(super) fn blocked_reason(&self, good: &Good, detail: bool, offer: &Result<&ShopOffer, PutError>) -> Option<Word> {
        if self.node_blocked(good) {
            Some(Word::MarketUnsupported)
        } else if is_barred(good) {
            Some(if matches!(good.hitch, Some(Hitch::Withdrawn(_))) { Word::MarketRemoved } else { Word::MarketBlocked })
        } else if self.known.offered_shop.is_none() && self.repeated(good) {
            Some(Word::MarketDuplicate)
        } else {
            match offer {
                Ok(_) if detail && !self.matches_detail(good) => Some(Word::MarketMismatch),
                Ok(_) => None,
                Err(PutError::Ambiguous) => Some(Word::MarketDuplicate),
                Err(PutError::Missing) => Some(Word::MarketNoOffer),
                Err(PutError::Unavailable) => Some(Word::MarketReadOnly),
                Err(_) => Some(Word::MarketUnavailable),
            }
        }
    }

    pub(super) fn offer_control(&self, good: &Good, layout: Option<View>, lang: Lang, cx: &Context<Self>) -> Option<Control> {
        let view = cx.weak_entity();
        let Some(action) = action(good) else {
            let button = self.prepare_button(good, lang)?;
            return Some(Control { view, button, request: None, prepare: true, wide: false });
        };
        let detail = layout.is_none();
        let offer = self.known.market_row(good).and_then(|row| row.offer);
        let busy = good.going.is_some() || good.bundle.is_some() || self.busy.contains_key(&good.id);
        let blocked = self.blocked_reason(good, detail, &offer);
        let label = blocked.unwrap_or(match good.going {
            Some(Going::Downloading(_)) => Word::GoingDownloading,
            Some(Going::Installing) => Word::GoingInstalling,
            _ => action,
        });
        let target = target(good, lang);
        let mut name = format!("{} · {target}", label.text(lang));
        if detail {
            name.push_str(&format!(" · {}", Word::PluginDetails.text(lang)));
        }
        if let Some(moved) = good.moved {
            name.push_str(&format!(" · {}", moved_word(moved).text(lang)));
        }
        if self.repeated(good) {
            name.push_str(&format!(" · {}", self.row_number(good, lang)));
        }
        let caption = match (layout, good.going, blocked) {
            (Some(View::Compact), Some(Going::Downloading(part)), None) => format!("{:.0}%", part * 100.0).into(),
            _ => label.shared(lang),
        };
        let mut button = Button::new("put", caption)
            .name(name.clone())
            .style(if good.can_update { ButtonStyle::Primary } else { ButtonStyle::Plain })
            .busy(busy)
            .disabled(blocked.is_some());
        let request = offer.ok().filter(|_| !busy && blocked.is_none()).map(|offer| {
            Request { id: good.id.clone(), offer: offer.clone(), action, moved: good.moved, place: Place::of(self, detail), target }
        });
        if let Some(moved) = good.moved {
            let prompt = match moved {
                Moved::Repository => Word::MarketAskRepo,
                Moved::Signer => Word::MarketAskSigner,
            };
            button = button.confirm(prompt.shared(lang)).confirm_name(format!("{} · {name}", Word::MarketAgree.text(lang)));
        } else if let Some(asks) = super::super::company::asks_about(good, lang) {
            button = button.confirm(asks.clone()).confirm_name(format!("{asks} · {name}"));
        }
        Some(Control { view, button, request, prepare: false, wide: false })
    }

    pub(in crate::fresh::market) fn cancel_button(&self, good: &Good, lang: Lang, cx: &Context<Self>) -> Option<Button> {
        let pending = self.market.offers.pending.get(&good.id);
        let cancellable = matches!(good.going, Some(Going::Waiting | Going::Downloading(_)))
            || (good.going.is_none() && pending.is_some());
        if !cancellable {
            return None;
        }
        let offer = self.known.market_row(good).ok()?.offer.ok()?.clone();
        if pending.is_some_and(|now| !now.offer.same_candidate(&offer)) {
            return None;
        }
        let (this, id) = (cx.weak_entity(), good.id.clone());
        let number = pending.map(|now| now.number);
        let cancel_word = say(lang, ("取消", "Cancel"));
        Some(Button::icon_only(("cancel-put", number.unwrap_or_default() as usize), "x", format!("{}: {cancel_word}", self.good_name(good, lang)))
            .style(ButtonStyle::Ghost)
            .size(Size::S)
            .on_press(move |_, cx| {
                this.try_update(cx, |this, cx| this.cancel_offer(&id, number, &offer, cx));
            }))
    }
}
