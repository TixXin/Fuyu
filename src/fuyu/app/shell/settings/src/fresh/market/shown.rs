use std::{collections::HashMap, rc::Rc, sync::Arc};

use app_kit::{Lang, Size, Theme, entry::Entry, side_shell::SideShell, unit};
use gpui::{AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div};

use super::{Narrowed, Sort};
use crate::{
    Word,
    fresh::{
        FreshSettings, body, try_update::TryUpdate,
        plugins::{listing::Asked, views::{self, Category, FoldSection, Group, Section, View, board}},
    },
    search::text::narrow,
    shop::{Good, Shop},
    spec::said,
};

impl FreshSettings {
    fn has_head(&self, shop: &Shop, good: &Good) -> bool {
        self.market.query.trim().is_empty() && self.market.narrowed == Narrowed::default() && !good.can_update
            && good.part_of.as_deref().is_some_and(|head| shop.goods.iter().any(|good| good.id == head && good.part_of.is_none()))
    }

    fn shown_goods(&self, shop: &Shop, lang: Lang) -> Vec<usize> {
        let goods = &shop.goods;
        let shown: Vec<usize> = (0..goods.len()).filter(|&at| !self.has_head(shop, &goods[at]) && self.market.narrowed.takes(&goods[at])).collect();
        let query = self.spelling.query(&self.market.query);
        let mut shown = narrow(query.as_ref(), shown, |query, &at| {
            let Good { title, summary, id, publisher, .. } = &goods[at];
            query.text(&title.zh, &title.en, &[&summary.zh, &summary.en, id, publisher])
        });
        let name = |at: usize| self.spelling.order(&said(&goods[at].title, lang), lang);
        match self.market.sort {
            Sort::Usual => shown.sort_by_cached_key(|&at| (!goods[at].can_update, goods[at].installed.is_some(), !goods[at].official, name(at))),
            Sort::Name => shown.sort_by_cached_key(|&at| name(at)),
            Sort::Size => shown.sort_by_cached_key(|&at| (std::cmp::Reverse(goods[at].size), name(at))),
        }
        shown
    }

    fn market_sections(&self, shop: &Shop, shown: Vec<usize>, lang: Lang) -> Vec<Section> {
        let goods = &shop.goods;
        match self.market.group {
            Group::None => Section::whole(shown),
            Group::Category => Section::by_category(shown, lang, |at| Category::of(&goods[at].categories)),
            Group::State => {
                let (updates, rest): (Vec<_>, Vec<_>) = shown.into_iter().partition(|&at| goods[at].can_update);
                let (installed, missing): (Vec<_>, Vec<_>) = rest.into_iter().partition(|&at| goods[at].installed.is_some());
                vec![
                    Section { key: "updates", title: Some(Word::ShopHasUpdate.shared(lang)), items: updates },
                    Section { key: "missing", title: Some(Word::ShopMissing.shared(lang)), items: missing },
                    Section { key: "installed", title: Some(Word::ShopInstalled.shared(lang)), items: installed },
                ]
            }
        }
    }

    fn arrange_market(&mut self, shop: &Shop, shape: (View, usize), theme: &Theme, cx: &Context<Self>) {
        let (market, lang) = (&self.market, theme.lang);
        let asked = Asked {
            stamp: self.known.stamp,
            lang,
            scale: theme.font_scale,
            query: market.query.clone(),
            filter: market.narrowed.clone(),
            sort: market.sort,
            group: market.group,
            shape,
            held: HashMap::new(),
            closed: market.closed.clone(),
        };
        if market.listing.answers(&asked) {
            return;
        }
        let among = Narrowed { category: None, ..market.narrowed.clone() };
        let categories = shop.goods.iter().filter(|good| !self.has_head(shop, good) && among.takes(good)).map(|good| Category::of(&good.categories)).collect();
        let order = self.shown_goods(shop, lang);
        let lines = board(shape, self.market_sections(shop, order.clone(), lang), &asked.closed);
        self.market.listing.fill(asked, categories, order, lines, cx);
    }

    fn market_rows(&mut self, shape: (View, usize), theme: &Rc<Theme>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.market.listing.roll.follow(window, cx);
        let (to, lines, theme) = (cx.entity().downgrade(), Rc::clone(&self.market.listing.lines), Rc::clone(theme));
        let this = to.clone();
        let fold: FoldSection = Rc::new(move |key: &'static str, cx: &mut App| {
            this.try_update(cx, |this, cx| {
                if !this.market.closed.remove(key) {
                    this.market.closed.insert(key);
                }
                cx.notify();
            });
        });
        let sheet = theme.on_sheet(self.ground);
        let rows = self.market.listing.roll.rows(move |at, _, cx| {
            to.update(cx, |this, cx| lines[at].draw(shape, &sheet, &fold, |good| this.market_row(good, shape.0, &theme, cx))).unwrap_or_else(|_| div().into_any_element())
        });
        div().id("market-list").size_full().child(rows).into_any_element()
    }

    fn market_row(&self, at: usize, view: View, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let Some(good) = self.known.facts.shop.as_ref().and_then(|shop| shop.goods.get(at)) else { return div().into_any_element() };
        let row = if view == View::List { self.good(good, theme, cx) } else { self.good_cell(good, view, theme.lang, cx) };
        self.peeked(at, good, theme.lang, row)
    }

    fn market_chosen(&self, shop: &Shop, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let shown = || self.market.listing.order.iter().filter_map(|&at| shop.goods.get(at));
        let good = self.market.opened.as_deref()
            .and_then(|id| shown().find(|good| good.id == id).or_else(|| shop.goods.iter().find(|good| good.id == id && self.has_head(shop, good))))
            .or_else(|| shown().next())?;
        let cancel = self.cancel_button(good, theme.lang, cx);
        let has_cancel = cancel.is_some();
        let sheet = self.detail(&good.id, theme, cx).map(|sheet| {
            div().w_full().flex().flex_col().gap(theme.space(Size::L))
                .child(sheet.head)
                .child(sheet.body)
                .children(sheet.foot.or_else(|| has_cancel.then(|| div().into_any_element())).map(|foot| {
                    div().w_full().flex().items_center().gap(theme.space(Size::S))
                        .child(div().flex_1().min_w_0().child(foot))
                        .children(cancel)
                }))
        });
        let card = theme.on_sheet(self.ground).colors.card;
        Some(div().id("market-detail").size_full().overflow_y_scroll().rounded(unit(Entry::ROUND)).bg(card).p(theme.space(Size::L)).children(sheet).into_any_element())
    }

    pub(in crate::fresh) fn market_page(&mut self, theme: &Rc<Theme>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let facts = Arc::clone(&self.known.facts);
        let Some(shop) = &facts.shop else { return Self::market_missing(lang) };
        let splits = self.market.splits(self.list_width.now());
        let view = if self.market.view == View::Split && !splits { View::Compact } else { self.market.view };
        let shape = (view, view.columns(self.list_width.now()));
        self.arrange_market(shop, shape, theme, cx);
        let nothing = self.market.listing.order.is_empty().then(|| Self::market_nothing(shop, lang).into_any_element());
        let rows = self.market_rows(shape, theme, window, cx);
        let list = if splits {
            let right = self.market_chosen(shop, theme, cx).or(nothing);
            div().size_full().flex().gap(unit(16.0))
                .child(div().flex_none().h_full().w(unit(views::SIDE_WIDE - SideShell::INSET)).child(rows))
                .child(div().flex_1().min_w_0().h_full().children(right))
                .into_any_element()
        } else {
            nothing.unwrap_or(rows)
        };
        let drawer = (!splits).then(|| self.detail_drawer(self.market.opened.as_deref(), self.market.peeking, theme, cx, |this| this.market.close_peek()));
        let latest = self.topic_feedback(theme, cx);
        let bottom = if latest.is_some() { theme.space(Size::S) } else { unit(SideShell::INSET) };
        let body = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .px(unit(SideShell::INSET))
            .pt(unit(body::TOP))
            .pb(bottom)
            .child(div().size_full().max_w(unit(body::FORM_WIDTH)).mx_auto().flex().flex_col().gap(theme.space(Size::L))
                .child(self.market_bar(lang, cx))
                .children(self.market_trouble(shop, theme, cx))
                .child(div().flex_1().min_h_0().w_full().child(list)));
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(body)
            .children(latest.map(body::docked))
            .children(drawer)
            .child(self.market_options(shop, theme, cx))
            .child(self.confirm_dialog(theme, cx))
            .into_any_element()
    }

    pub(in crate::fresh) fn show_good(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.market.look_for(SharedString::default(), window, cx);
        self.market.peeking = !self.market.splits(self.list_width.now());
        self.market.pending_peek = true;
        self.market.opened = Some(id);
        cx.notify();
    }
}
