use app_kernel::{SwitchError, SwitchSnapshot};
use gpui::{
    AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    SharedString, Styled, WeakEntity, Window, div,
};

use super::{FreshSettings, Shown};
use crate::{Card, Good, PutError, ShopOffer, Word, fresh::plugins::views::View};

pub(in crate::fresh) struct Target<'a> {
    pub(super) shown: Shown<'a>,
    pub issue: Option<Word>,
    view: &'a FreshSettings,
    pub id: &'a str,
    installation: Option<&'a SwitchSnapshot>,
    candidate: Option<&'a ShopOffer>,
}

fn unique<T>(mut rows: impl Iterator<Item = T>) -> Result<Option<T>, Word> {
    let first = rows.next();
    if rows.next().is_some() {
        return Err(Word::DetailDuplicate);
    }
    Ok(first)
}

impl<'a> Target<'a> {
    pub fn read(view: &'a FreshSettings, id: &'a str) -> Self {
        let known = &view.known;
        let cards = unique(known.facts.cards.iter().filter(|card| card.plugin == id));
        let goods = unique(known.facts.shop.iter().flat_map(|shop| &shop.goods).filter(|good| good.id == id));
        let shown = Shown { card: cards.ok().flatten(), good: goods.ok().flatten() };
        let mut target = Self {
            shown, id, view, issue: cards.err().or(goods.err()), installation: None, candidate: None,
        };
        if let Some(card) = target.shown.card {
            match known.switch_for(card) {
                Ok(original) => target.installation = Some(original),
                Err(SwitchError::Busy) => target.issue = target.issue.or(Some(Word::MarketBusy)),
                Err(_) => target.issue = target.issue.or(Some(Word::PluginSourceUnknown)),
            }
        }
        if target.issue.is_none() {
            match target.pair() {
                Ok(candidate) => target.candidate = candidate,
                Err(issue) => target.issue = Some(issue),
            }
        }
        target
    }

    fn pair(&self) -> Result<Option<&'a ShopOffer>, Word> {
        let Some(good) = self.shown.good else {
            return if self.view.at == crate::pages::MARKET { Err(Word::MarketMissing) } else { Ok(None) };
        };
        if self.shown.card.map(|card| card.version.as_str()) != good.installed.as_deref()
            || good.can_update && good.installed.is_none()
        {
            return Err(Word::DetailMismatch);
        }
        let row = self.view.known.market_row(good).map_err(|why| match why {
            PutError::Unavailable => Word::MarketNoReader,
            _ => Word::DetailRefresh,
        })?;
        if self.shown.card.is_some_and(|card| card.runtime != good.runtime) {
            return Err(Word::DetailRuntimeChanged);
        }
        if good.installed.is_some() && !good.can_update {
            return Ok(None);
        }
        match row.offer {
            Ok(offer) => Ok(Some(offer)),
            Err(PutError::Ambiguous) => Err(Word::DetailDuplicate),
            Err(_) => Err(Word::DetailRefresh),
        }
    }

    pub fn actionable(&self) -> Option<&'a Good> {
        self.shown.good.filter(|_| self.issue.is_none())
    }

    pub fn update_for(&self, card: &Card) -> Option<&'a Good> {
        self.shown.good.filter(|good| good.can_update && self.matches_card(card))
    }

    fn matches_card(&self, card: &Card) -> bool {
        self.shown.card.is_some_and(|own| std::ptr::eq(own, card))
    }

    fn layout(&self) -> Option<(View, Option<String>)> {
        if self.view.at == crate::pages::MARKET {
            self.view.market.detail_view(self.view.list_width.now())
        } else {
            None
        }
    }

    pub(super) fn split(&self) -> bool {
        matches!(self.layout(), Some((View::Split, _)))
    }

    fn key(&self) -> Key {
        Key {
            page: self.view.at.clone(),
            layout: self.layout(),
            id: self.id.to_owned(),
            installation: self.installation.cloned(),
            candidate: self.candidate.cloned(),
            issue: self.issue,
        }
    }

    pub fn bind(&self, slot: &'static str, child: impl IntoElement, cx: &Context<FreshSettings>) -> AnyElement {
        Bound {
            slot,
            view: cx.weak_entity(),
            key: self.key(),
            child: child.into_any_element(),
        }.into_any_element()
    }
}

struct Key {
    page: SharedString,
    layout: Option<(View, Option<String>)>,
    id: String,
    installation: Option<SwitchSnapshot>,
    candidate: Option<ShopOffer>,
    issue: Option<Word>,
}

impl Key {
    fn same(&self, other: &Self) -> bool {
        self.page == other.page && self.layout == other.layout && self.id == other.id
            && self.issue == other.issue && self.installation == other.installation
            && match (&self.candidate, &other.candidate) {
                (Some(a), Some(b)) => a.same_candidate(b),
                (None, None) => true,
                _ => false,
            }
    }
}

#[derive(IntoElement)]
struct Bound {
    slot: &'static str,
    view: WeakEntity<FreshSettings>,
    key: Key,
    child: AnyElement,
}

impl RenderOnce for Bound {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.slot, cx, |_, _| (0usize, None::<Key>));
        let number = state.update(cx, |(number, current), _| {
            if current.as_ref().is_none_or(|before| !before.same(&self.key)) {
                *number += 1;
                *current = Some(self.key);
            }
            *number
        });
        let valid = move |cx: &App| {
            let Some(view) = self.view.upgrade() else { return false };
            let (current, key) = state.read(cx);
            *current == number && key.as_ref().is_some_and(|key| key.same(&Target::read(view.read(cx), &key.id).key()))
        };
        let mouse = valid.clone();
        div().id((self.slot, number)).w_full()
            .capture_any_mouse_up(move |_, window, cx| {
                if !mouse(cx) {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            })
            .capture_key_up(move |event, window, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") && !valid(cx) {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            })
            .child(self.child)
    }
}
