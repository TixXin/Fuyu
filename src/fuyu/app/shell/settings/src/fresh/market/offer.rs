mod control;
mod rows;

use std::collections::HashMap;

use app_kit::{Lang, Theme};
use gpui::{AppContext, Context, SharedString};

use super::{FreshSettings, notes::{hitch_text, is_barred}};
use crate::{Going, Good, Moved, PutError, PutTask, ShopOffer, Word, fresh::try_update::TryUpdate, spec::said};

#[derive(Default)]
pub(super) struct Offers {
    next: u64,
    pub(super) pending: HashMap<String, Pending>,
}

pub(super) struct Pending {
    number: u64,
    offer: ShopOffer,
}

#[derive(Clone, PartialEq)]
struct Place {
    page: SharedString,
    opened: Option<String>,
    peeking: bool,
    detail: bool,
}

impl Place {
    fn of(view: &FreshSettings, detail: bool) -> Self {
        let market = &view.market;
        let opened = if detail && view.at.as_ref() == crate::pages::MARKET && market.splits(view.list_width.now()) {
            let shop = view.known.facts.shop.as_ref();
            let mut shown = market.listing.order.iter().filter_map(|&at| shop?.goods.get(at));
            shown.clone().find(|good| Some(&good.id) == market.opened.as_ref())
                .or_else(|| shown.next()).map(|good| good.id.clone())
        } else {
            market.opened.clone()
        };
        Self { page: view.at.clone(), opened, peeking: market.peeking, detail }
    }

    fn here(&self, view: &FreshSettings) -> bool {
        *self == Self::of(view, self.detail)
    }
}

#[derive(Clone)]
struct Request {
    id: String,
    offer: ShopOffer,
    action: Word,
    moved: Option<Moved>,
    place: Place,
    target: SharedString,
}

fn action(good: &Good) -> Option<Word> {
    match (&good.installed, good.can_update) {
        (None, _) => Some(Word::ShopInstall),
        (Some(_), true) => Some(Word::ShopUpdate),
        _ => None,
    }
}

fn moved_word(moved: Moved) -> Word {
    match moved {
        Moved::Repository => Word::MarketRepo,
        Moved::Signer => Word::MarketSigner,
    }
}

fn versions(good: &Good) -> String {
    good.installed.as_ref().map_or_else(|| good.version.clone(), |old| format!("{old} → {}", good.version))
}

fn target(good: &Good, lang: Lang) -> SharedString {
    let title = said(&good.title, lang);
    let runtime = Word::runtime(good.runtime).text(lang);
    let publisher = if good.official { Word::ShopOfficial.text(lang) } else { &good.publisher };
    let version = versions(good);
    format!("{title} · {} · {runtime} · {publisher} · {version}", good.id).into()
}

fn error_text(error: &PutError, lang: Lang) -> SharedString {
    match error {
        PutError::Unavailable => Word::MarketOffline.shared(lang),
        PutError::Missing => Word::MarketMissing.shared(lang),
        PutError::Ambiguous => Word::MarketConflict.shared(lang),
        PutError::Stale => Word::MarketRefresh.shared(lang),
        PutError::Busy => Word::MarketBusy.shared(lang),
        PutError::NeedsConfirmation(moved) => {
            format!("{} · {}", moved_word(*moved).text(lang), Word::MarketReview.text(lang)).into()
        }
        PutError::WriteFailed(_) => Word::MarketWrite.shared(lang),
        PutError::Failed(hitch) => hitch_text(hitch, lang),
    }
}

impl Request {
    fn same(&self, other: &Self) -> bool {
        self.offer.same_candidate(&other.offer) && self.place == other.place
            && self.action == other.action && self.moved == other.moved
    }

    fn current<'a>(&self, view: &'a FreshSettings) -> Option<&'a Good> {
        let good = view.known.facts.shop.as_ref()?.goods.iter().find(|item| item.id == self.id)?;
        let row = view.known.market_row(good).ok()?;
        let valid = self.offer.same_candidate(row.offer.ok()?)
            && action(row.good) == Some(self.action) && row.good.moved == self.moved
            && !view.node_blocked(row.good) && !is_barred(row.good)
            && (!self.place.detail || view.matches_detail(row.good));
        valid.then_some(row.good)
    }

    fn submit(&self) -> PutTask {
        if self.moved.is_some() { self.offer.put_confirmed() } else { self.offer.put() }
    }
}

impl FreshSettings {
    fn matches_detail(&self, good: &Good) -> bool {
        self.known.facts.card(&good.id).is_none_or(|card| {
            card.runtime == good.runtime && good.installed.as_deref() == Some(card.version.as_str())
        })
    }

    fn submit_offer(&mut self, request: Request, cx: &mut Context<Self>) {
        let id = &request.id;
        if self.busy.contains_key(id) || self.market.is_putting(id) || !request.place.here(self) {
            return;
        }
        let Some(current) = request.current(self) else {
            self.say_problem_of(&request.target, Word::NotDone, Word::MarketRefresh.text(Theme::of(cx).lang), cx);
            self.reload(cx);
            return;
        };
        if current.going.is_some() {
            return;
        }
        let state = &mut self.market.offers;
        state.next += 1;
        let number = state.next;
        state.pending.insert(id.clone(), Pending { number, offer: request.offer.clone() });
        self.busy.insert(id.clone(), true);
        self.problem = None;
        cx.notify();
        let task = request.submit();
        cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(task).await;
            this.try_update(cx, |this, cx| this.finish_offer(number, request, result, cx));
        }).detach();
    }

    fn finish_offer(&mut self, number: u64, request: Request, result: Result<String, PutError>, cx: &mut Context<Self>) {
        let state = &mut self.market.offers;
        if state.pending.get(&request.id).is_none_or(|now| now.number != number) {
            return;
        }
        state.pending.remove(&request.id);
        self.busy.remove(&request.id);
        let latest = state.next == number && self.problem.is_none() && request.place.here(self);
        let lang = Theme::of(cx).lang;
        let named = request.current(self).map(|good| said(&good.title, lang));
        match result {
            Ok(version) => {
                if let Some(name) = named.filter(|_| latest) {
                    self.say_note(format!("{name} · {version}").into(), Word::ShopInstalled, cx);
                }
            }
            Err(why) => {
                let title: &str = if self.list_width.now() < 540.0 { &request.id } else { &request.target };
                self.say_problem_of(title, Word::NotDone, &error_text(&why, lang), cx);
            }
        }
        self.reload(cx);
        cx.notify();
    }

    fn cancel_offer(&mut self, id: &str, number: Option<u64>, offer: &ShopOffer, cx: &mut Context<Self>) {
        let pending = &mut self.market.offers.pending;
        if pending.get(id).map(|now| now.number) != number {
            return;
        }
        let Some(row) = self.known.offered_shop.as_ref().and_then(|shop| shop.for_plugin(id).ok()) else { return };
        if !row.offer.is_ok_and(|current| offer.same_candidate(current))
            || !matches!(row.good.going, Some(Going::Waiting | Going::Downloading(_)) | None)
            || row.good.going.is_none() && number.is_none()
        {
            return;
        }
        if pending.remove(id).is_some() {
            self.busy.remove(id);
        }
        self.source.cancel_put(id);
        cx.notify();
        self.reload(cx);
    }
}

#[cfg(test)]
mod tests;
