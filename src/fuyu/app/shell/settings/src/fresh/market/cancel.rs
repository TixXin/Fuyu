#[path = "offer/control.rs"]
mod control;
#[path = "offer/rows.rs"]
mod rows;

use std::collections::HashMap;

use app_kit::{Lang, Theme};
use gpui::{AppContext, Context, SharedString};

use super::{FreshSettings, notes::{hitch_text, is_barred}};
use crate::{
    Going, Good, Moved, PutError, ShopOffer, Word,
    fresh::{changes::Problem, plugins::views::say, try_update::TryUpdate},
    shop::offer::{PutOutcome, PutStop, StopStatus},
    spec::said,
};

#[derive(Default)]
pub(super) struct Offers {
    next: u64,
    button: u64,
    pending: HashMap<String, Pending>,
}

struct Pending {
    number: u64,
    attempt: u64,
    offer: ShopOffer,
    stop: PutStop,
    status: Option<StopStatus>,
    title: fuyu_api::Words,
    runtime: fuyu_api::PluginRuntime,
    version: String,
}

impl Offers {
    pub(super) fn is_putting(&self, id: &str) -> bool {
        self.pending.contains_key(id)
    }

    pub(super) fn rebind(&mut self) {
        for pending in self.pending.values_mut() {
            self.button += 1;
            pending.number = self.button;
        }
    }

    fn take(&mut self, id: &str, stop: &PutStop) -> Option<Pending> {
        if !self.pending.get(id)?.stop.same_request(stop) {
            return None;
        }
        self.pending.remove(id)
    }
}

impl Pending {
    fn label(&self, lang: Lang, installed: Option<&str>) -> SharedString {
        let title = said(&self.title, lang);
        let version = installed.unwrap_or(&self.version);
        let runtime = Word::runtime(self.runtime).text(lang);
        format!("#{} · {title} · {version} · {runtime}", self.attempt).into()
    }

    fn ask(&mut self, number: u64, offer: &ShopOffer) -> Option<StopStatus> {
        if number != self.number || !self.offer.same_candidate(offer) || self.status.is_some() {
            return None;
        }
        let status = self.stop.cancel();
        self.status = Some(status);
        Some(status)
    }
}

fn waiting(status: StopStatus, lang: Lang) -> SharedString {
    say(lang, match status {
        StopStatus::Requested => ("已请求取消，正在等待结果。", "Cancellation requested. Waiting for the result."),
        StopStatus::Stopped => ("下载已停止，正在核对结果。", "Download stopped. Checking the result."),
        StopStatus::Installing => ("已开始安装，无法取消。", "Installation has started and can’t be cancelled."),
        StopStatus::Finished => ("任务已结束，正在核对结果。", "The task has ended. Checking the result."),
        StopStatus::Unsupported => ("这个来源不支持取消，正在等待结果。", "This source can’t cancel the download. Waiting for the result."),
        StopStatus::Unknown => ("还不能确认是否已取消，正在等待结果。", "Cancellation is unconfirmed. Waiting for the result."),
    })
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
        let title = current.title.clone();
        let version = current.version.clone();
        let runtime = current.runtime;
        let (stop, task) = if request.moved.is_some() {
            request.offer.put_confirmed_checked()
        } else {
            request.offer.put_checked()
        };
        let state = &mut self.market.offers;
        state.next += 1;
        state.button += 1;
        state.pending.insert(id.clone(), Pending {
            number: state.button,
            attempt: state.next,
            offer: request.offer.clone(),
            stop: stop.clone(),
            status: None,
            title,
            version,
            runtime,
        });
        self.busy.insert(id.clone(), true);
        self.problem = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(task).await;
            this.try_update(cx, |this, cx| this.finish_offer(&stop, request, result, cx));
        }).detach();
    }

    fn finish_offer(&mut self, stop: &PutStop, request: Request, result: Result<PutOutcome, PutError>, cx: &mut Context<Self>) {
        let Some(pending) = self.market.offers.take(&request.id, stop) else { return };
        self.busy.remove(&request.id);
        let lang = Theme::of(cx).lang;
        let asked = pending.status.is_some();
        match result {
            Ok(PutOutcome::Installed(version)) => {
                if asked {
                    self.say_note(pending.label(lang, Some(&version)), Word::ShopInstalled, cx);
                } else if self.market.offers.next == pending.attempt && self.problem.is_none() && request.place.here(self)
                    && let Some(good) = request.current(self)
                {
                    let name = said(&good.title, lang);
                    self.say_note(format!("{name} · {version}").into(), Word::ShopInstalled, cx);
                }
            }
            Ok(PutOutcome::Stopped) => {
                let why = say(lang, ("下载已取消。", "Download cancelled."));
                self.problem = Some(Problem { what: pending.label(lang, None), why, is_note: true });
            }
            Ok(PutOutcome::Unknown) => {
                let why = say(lang, ("无法核实安装结果，请刷新市场后查看。", "Couldn’t verify the result. Refresh the market to check."));
                self.problem = Some(Problem { what: pending.label(lang, None), why, is_note: false });
            }
            Err(why) => {
                let label = if asked || request.current(self).is_none() {
                    pending.label(lang, None)
                } else if self.list_width.now() < 540.0 {
                    request.id.into()
                } else {
                    request.target
                };
                self.say_problem_of(&label, Word::NotDone, &error_text(&why, lang), cx);
            }
        }
        self.reload(cx);
        cx.notify();
    }

    fn cancel_target(&self, id: &str, offer: &ShopOffer) -> Option<&Good> {
        let market = &self.market;
        if self.at != crate::pages::MARKET || self.options {
            return None;
        }
        let shop = self.known.facts.shop.as_ref()?;
        let at = shop.goods.iter().position(|good| good.id == id)?;
        let good = &shop.goods[at];
        let row = self.known.market_row(good).ok()?;
        if !offer.same_candidate(row.offer.ok()?) || matches!(good.going, Some(Going::Installing)) {
            return None;
        }
        let visible = if market.splits(self.list_width.now()) {
            Place::of(self, true).opened.as_deref() == Some(id) && self.matches_detail(good)
        } else {
            !market.peeking && market.listing.lines.iter().any(|line| line.items().contains(&at))
        };
        visible.then_some(good)
    }

    fn cancel_offer(&mut self, id: &str, number: Option<u64>, offer: &ShopOffer, cx: &mut Context<Self>) {
        let Some(good) = self.cancel_target(id, offer) else { return };
        let lang = Theme::of(cx).lang;
        let Some(number) = number else {
            if good.going.is_some() && !self.market.is_putting(id) {
                let what = self.good_name(good, lang);
                let why = say(lang, ("本窗无法核对这笔下载，未发送取消请求。", "This window can’t identify that download. No cancellation was sent."));
                self.problem = Some(Problem { what, why, is_note: true });
                cx.notify();
            }
            return;
        };
        let Some(pending) = self.market.offers.pending.get_mut(id) else { return };
        let Some(status) = pending.ask(number, offer) else { return };
        self.problem = Some(Problem { what: pending.label(lang, None), why: waiting(status, lang), is_note: true });
        cx.notify();
    }
}

#[cfg(test)]
#[path = "offer/tests.rs"]
mod offer_tests;

#[cfg(test)]
mod tests;
