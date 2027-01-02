mod cancel;
mod company;
mod notes;
mod peek;
mod shown;

pub(super) use company::whole_size;
pub(super) use notes::{measured, native_note, web_note};

use std::{collections::HashSet, sync::Arc};

use serde::{Deserialize, Serialize};

use app_kernel::Preferences;
use app_kit::{
    Lang, Opt, Size, Theme, Tone, empty::{Empty, EmptyKind}, input::{Input, InputSent}, select::Select, text::Text,
};
use gpui::{
    AnyElement, AppContext, Context, Entity, IntoElement, ParentElement, SharedString, Styled, Subscription,
    WeakEntity, Window, div,
};

use self::notes::hitch;
use super::{
    FreshSettings, panels::looks,
    plugins::{Kind, listing::Listing, views::{self, Category, Group, MARKET_GROUP, MARKET_VIEW, View, arrange_button, category_tabs, group_choice, second_row, sort_choice, view_switch}},
    toolbar::{Maker, chips, filter_button, group, header_bar, maker_switch, switch, toolbar},
};
use crate::{Doing, Source, Word, fresh::try_update::TryUpdate, shop::{Good, Hitch, Shop, Stock}};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Have {
    #[default]
    All,
    Missing,
    Installed,
    Updates,
}

const HAVE: [(Have, &str, Word); 4] = [(Have::All, "all", Word::ShownAll), (Have::Missing, "missing", Word::ShopMissing), (Have::Installed, "installed", Word::ShopInstalled), (Have::Updates, "updates", Word::ShopHasUpdate)];

#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Narrowed {
    maker: Maker,
    have: Have,
    kind: Kind,
    author: Option<String>,
    beta: bool,
    category: Option<Category>,
}

impl Narrowed {
    fn takes(&self, good: &Good) -> bool {
        let have = match self.have {
            Have::All => true,
            Have::Missing => good.installed.is_none(),
            Have::Installed => good.installed.is_some(),
            Have::Updates => good.can_update,
        };
        let author = self.author.as_ref().is_none_or(|author| *author == good.publisher);
        let is_in = self.category.is_none_or(|category| category == Category::of(&good.categories));
        is_in && self.maker.takes(good.official) && self.kind.takes(good.runtime) && have && author && (!self.beta || good.has_beta)
    }

    fn count(&self) -> usize {
        [self.have != Have::All, self.kind != Kind::All, self.author.is_some(), self.beta].into_iter().filter(|set| *set).count()
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Sort {
    #[default]
    Usual,
    Name,
    Size,
}

const SORTS: [(Sort, &str, Word); 3] = [(Sort::Usual, "usual", Word::SortUsual), (Sort::Name, "name", Word::SortName), (Sort::Size, "size", Word::SortSize)];

const SORTED: &str = "settings-market-sort";

const EVERYONE: &str = "";

fn groups(view: &FreshSettings, lang: Lang, to: &WeakEntity<FreshSettings>) -> Vec<AnyElement> {
    let narrowed = &view.market.narrowed;
    let have = chips("have", Word::FilterInstall.shared(lang), &HAVE, narrowed.have, lang, to, |this, have, _| {
        this.market.narrowed.have = have;
        this.reset_market_scroll();
    });
    let kind = chips("kind", Word::FilterKind.shared(lang), &Kind::EVERY, narrowed.kind, lang, to, |this, kind, _| {
        this.market.narrowed.kind = kind;
        this.reset_market_scroll();
    });
    let mut authors: Vec<_> = view.known.facts.shop.iter().flat_map(|shop| &shop.goods).map(|good| good.publisher.clone()).filter(|author| !author.is_empty()).collect();
    authors.sort();
    authors.dedup();
    let mut made = vec![
        group("by-have", Word::FilterInstall.shared(lang), have).into_any_element(),
        group("by-kind", Word::FilterKind.shared(lang), kind).into_any_element(),
    ];
    if authors.len() > 1 || narrowed.author.is_some() {
        let to = to.clone();
        let options: Vec<_> = std::iter::once(Opt::new(EVERYONE, Word::AuthorAll.shared(lang))).chain(authors.into_iter().map(|author| Opt::new(author.clone(), author))).collect();
        let select = Select::new("author", Word::FilterAuthor.shared(lang), options).value(narrowed.author.clone().unwrap_or_default()).on_pick(move |id, _, cx| {
            let _ = to.update(cx, |this, cx| {
                this.market.narrowed.author = (id != EVERYONE).then(|| id.to_string());
                this.reset_market_scroll();
                cx.notify();
            });
        });
        made.push(group("by-author", Word::FilterAuthor.shared(lang), select).into_any_element());
    }
    made.push(switch("with-beta", Word::ShopHasBeta.shared(lang), narrowed.beta, to, |this, on| {
        this.market.narrowed.beta = on;
        this.reset_market_scroll();
    }).into_any_element());
    made
}

pub(super) const BY_ITSELF: &str = "market/by-itself";

pub(super) struct Market {
    narrowed: Narrowed,
    sort: Sort,
    view: View,
    group: Group,
    closed: HashSet<&'static str>,
    peeking: bool,
    pending_peek: bool,
    checking: bool,
    offers: cancel::Offers,
    listing: Listing<Narrowed, Sort>,
    query: SharedString,
    search: Entity<Input>,
    opened: Option<String>,
    _heard: Subscription,
}

impl Market {
    pub(super) fn new(kept: &Preferences, lang: Lang, window: &mut Window, cx: &mut Context<FreshSettings>) -> Self {
        let search = cx.new(|cx| Input::new(looks(Word::ShopSearch, lang), window, cx));
        let heard = cx.subscribe_in(&search, window, |this: &mut FreshSettings, _, event: &InputSent, _, cx| {
            let (InputSent::Text(text) | InputSent::Entered(text)) = event;
            if this.market.query != *text {
                this.market.query = text.clone();
                this.reset_market_scroll();
                cx.notify();
            }
        });
        Self {
            narrowed: Narrowed::default(),
            sort: kept.get(SORTED).ok().flatten().unwrap_or_default(),
            view: kept.get(MARKET_VIEW).ok().flatten().unwrap_or_default(),
            group: kept.get(MARKET_GROUP).ok().flatten().unwrap_or_default(),
            closed: HashSet::new(),
            peeking: false,
            pending_peek: false,
            checking: false,
            offers: cancel::Offers::default(),
            listing: Listing::default(),
            query: SharedString::default(),
            search,
            opened: None,
            _heard: heard,
        }
    }

    pub(super) fn is_putting(&self, plugin: &str) -> bool {
        self.offers.is_putting(plugin)
    }

    pub(super) fn is_checking(&self) -> bool {
        self.checking
    }

    pub(super) fn close_peek(&mut self) {
        self.pending_peek = false;
        if self.peeking {
            self.offers.rebind();
        }
        self.peeking = false;
    }

    pub(super) fn sync_width(&mut self, width: f32) {
        if std::mem::take(&mut self.pending_peek) {
            self.peeking = !self.splits(width);
        }
    }

    pub(super) fn clear_opened(&mut self) {
        self.close_peek();
        if self.opened.take().is_some() {
            self.offers.rebind();
        }
    }

    pub(super) fn detail_view(&self, width: f32) -> Option<(View, Option<String>)> {
        if self.splits(width) {
            return Some((View::Split, self.opened.clone()));
        }
        let view = if self.view == View::Split { View::Compact } else { self.view };
        self.peeking.then(|| (view, self.opened.clone()))
    }

    pub(super) fn line(&self) -> (usize, f32) {
        self.listing.roll.place()
    }

    pub(super) fn restore_line(&mut self, line: (usize, f32)) {
        self.listing.roll.restore(line);
    }

    #[cfg(test)]
    pub(super) fn lines(&self) -> std::rc::Rc<Vec<views::Line>> {
        std::rc::Rc::clone(&self.listing.lines)
    }

    fn splits(&self, width: f32) -> bool {
        self.view == View::Split && width >= views::SPLIT_LEAST
    }

    pub(super) fn look_for(&mut self, words: SharedString, window: &mut Window, cx: &mut Context<FreshSettings>) {
        self.pending_peek = false;
        self.offers.rebind();
        self.narrowed = Narrowed::default();
        self.listing.roll.top();
        self.query = words.clone();
        self.search.update(cx, |search, cx| search.set_text(words, window, cx));
    }

    pub(super) fn speak(&self, lang: Lang, window: &mut Window, cx: &mut Context<FreshSettings>) {
        self.search.update(cx, |search, cx| search.respec(looks(Word::ShopSearch, lang), window, cx));
    }
}

impl FreshSettings {
    fn node_blocked(&self, good: &Good) -> bool {
        good.runtime == fuyu_api::PluginRuntime::Node
            && (!app_kernel::supports_runtime(good.runtime) || self.node_unsupported())
    }

    pub(in crate::fresh) fn do_in_market(&mut self, plugin: Option<String>, work: impl FnOnce(&dyn Source) -> Doing + Send + 'static, cx: &mut Context<Self>) {
        if let Some(plugin) = &plugin {
            if self.busy.contains_key(plugin) {
                return;
            }
            self.busy.insert(plugin.clone(), true);
        } else {
            if self.market.checking {
                return;
            }
            self.market.checking = true;
        }
        self.problem = None;
        cx.notify();
        let source = Arc::clone(&self.source);
        cx.spawn(async move |this, cx| {
            let done = cx.background_spawn(async move { work(source.as_ref()).await }).await;
            this.try_update(cx, |this, cx| {
                if let Some(plugin) = &plugin {
                    this.busy.remove(plugin);
                } else {
                    this.market.checking = false;
                }
                if let Err(why) = done {
                    this.say_problem(Word::NotDone, &why, cx);
                }
                this.reload(cx);
            });
        }).detach();
    }

    pub(super) fn reset_market_scroll(&mut self) {
        self.market.offers.rebind();
        self.market.listing.roll.top();
    }

    fn market_bar(&self, lang: Lang, cx: &Context<Self>) -> AnyElement {
        let to = cx.weak_entity();
        let sheet = Theme::of(cx);
        let maker = maker_switch(self.market.narrowed.maker, lang, &to, |this, maker, _| {
            this.market.narrowed.maker = maker;
            this.reset_market_scroll();
        });
        let narrowed = filter_button(self.market.narrowed.count(), lang, &to, |this| {
            this.market.narrowed = Narrowed { maker: this.market.narrowed.maker, category: this.market.narrowed.category, ..Narrowed::default() };
            this.reset_market_scroll();
        }, groups);
        let options = self.options_button(Word::MarketOptions, lang, cx);
        let switch = view_switch(self.market.view, lang, &to, |this, view, cx| {
            this.market.view = view;
            this.market.close_peek();
            this.reset_market_scroll();
            this.keep(MARKET_VIEW, view, cx);
        });
        let arranged = self.market.group != Group::default() || self.market.sort != Sort::default();
        let arrange = arrange_button(arranged, lang, &to, |view, lang, to| {
            let grouped = group_choice(view.market.group, lang, to, |this, group, cx| {
                this.market.group = group;
                this.reset_market_scroll();
                this.keep(MARKET_GROUP, group, cx);
            });
            let sorted = sort_choice(view.market.sort, &SORTS, lang, to, |this, sort, cx| {
                this.market.sort = sort;
                this.reset_market_scroll();
                this.keep(SORTED, sort, cx);
            });
            vec![grouped, sorted]
        });
        let tabs = category_tabs(self.market.listing.categories.iter().copied(), self.market.narrowed.category, lang, &to, |this, category| {
            this.market.narrowed.category = category;
            this.reset_market_scroll();
        });
        let actions = vec![arrange.into_any_element(), narrowed.into_any_element(), options.into_any_element()];
        let top = toolbar(self.market.search.clone().into_any_element(), maker, actions, self.list_width.now(), &sheet);
        header_bar(self.list_width.measure_with(self.market.pending_peek, cx).into_any_element(), top, second_row(tabs, switch), &sheet).into_any_element()
    }

    fn market_options(&self, shop: &Shop, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let children = vec![
            self.updates_card(shop, theme, cx),
            self.links_card(&[
                (super::pages::PLUGIN_LIST, "blocks", Word::TabPlugins),
                (crate::pages::NETWORK, "globe", Word::TabNetwork),
            ], lang, cx),
        ];
        self.drawer(Word::MarketOptions, lang, children, cx)
    }

    fn market_trouble(&self, shop: &Shop, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let lang = theme.lang;
        if self.known.offered_shop.is_none() && !shop.goods.is_empty() && shop.hitch.is_none() {
            return Some(Text::plain("read-only", Word::MarketNoReader.shared(lang)).size(Size::S).paint(Tone::Warn).into_any_element());
        }
        let said = shop.hitch.as_ref().map(|why| match why {
            Hitch::Offline => Text::plain("hitch", Word::HitchNoMarket.shared(lang)).size(Size::S).paint(Tone::Warn).lines(3).into_any_element(),
            why => hitch(why, lang),
        })?;
        Some(div().flex().items_center().gap(theme.space(Size::M)).child(div().flex_1().min_w_0().child(said)).child(self.check_button(shop, lang, cx).size(Size::S)).into_any_element())
    }

    fn market_nothing(shop: &Shop, lang: Lang) -> Empty {
        match (shop.stock, shop.is_checking, shop.goods.is_empty()) {
            (_, _, false) => Empty::new("none", EmptyKind::NoMatch, Word::ShopNoMatch.shared(lang)),
            (Stock::Never, true, _) => Empty::new("loading", EmptyKind::Loading, "").rows(3).carded(),
            (Stock::Ready, ..) => Empty::new("none", EmptyKind::Nothing, Word::ShopNothing.shared(lang)),
            _ => Empty::new("none", EmptyKind::Nothing, Word::ShopNotRead.shared(lang)).hint(Word::ShopNotReadHint.shared(lang)),
        }
    }

    pub(super) fn market_missing(lang: Lang) -> AnyElement {
        Empty::new("unavailable", EmptyKind::Nothing, Word::ShopNotRead.shared(lang)).hint(Word::ShopUnavailable.shared(lang)).into_any_element()
    }
}
