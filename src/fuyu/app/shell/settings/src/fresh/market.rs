use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::{Arc, atomic::{AtomicBool, Ordering}},
};

use serde::{Deserialize, Serialize};

use app_kit::{
    Amount, Lang, Opt, Size, Theme, Tone,
    badge::Badge,
    entry::{Entry, Shape},
    button::{Button, ButtonStyle},
    empty::{Empty, EmptyKind},
    icon::{Icon, IconSource},
    input::{Input, InputSent},
    select::Select,
    side_shell::SideShell,
    progress::Progress,
    stack::Stack,
    text::Text,
    toggle::Toggle,
    unit,
};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Subscription, WeakEntity, Window, div, prelude::FluentBuilder, px, transparent_black,
};

use super::{
    FreshSettings, before::Before, pages, panels::looks,
    plugins::{Kind, views::{self, Category, Group, MARKET_GROUP, MARKET_VIEW, Section, View, arrange_button, board, category_tabs, group_choice, say, second_row, sort_choice, view_switch}},
    toolbar::{Maker, NodePanel, chips, filter_button, group, header_bar, maker_switch, switch, toolbar},
};
use crate::{
    Act, Doing, PutError, Source, Word,
    shop::{Going, Good, Hitch, Moved, Shop, Stock},
    spec::said,
    search::hits::Query,
};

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
struct Narrowed {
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

pub(super) const SORTED: &str = "settings-market-sort";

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
    pub(super) sort: Sort,
    pub(super) view: View,
    pub(super) group: Group,
    closed: HashSet<&'static str>,
    pub(super) peeking: bool,
    pub(super) checking: bool,
    cancels: HashMap<String, Arc<AtomicBool>>,
    pub(super) node: NodePanel,
    side: ScrollHandle,
    query: SharedString,
    search: Entity<Input>,
    opened: Option<String>,
    _heard: Subscription,
}

impl Market {
    pub(super) fn new(lang: Lang, window: &mut Window, cx: &mut Context<FreshSettings>) -> Self {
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
            sort: Sort::default(),
            view: View::default(),
            group: Group::default(),
            closed: HashSet::new(),
            peeking: false,
            checking: false,
            cancels: HashMap::new(),
            node: NodePanel::default(),
            side: ScrollHandle::new(),
            query: SharedString::default(),
            search,
            opened: None,
            _heard: heard,
        }
    }

    pub(super) fn splits(&self, width: f32) -> bool {
        self.view == View::Split && width >= views::SPLIT_LEAST
    }

    pub(super) fn look_for(&mut self, words: SharedString, window: &mut Window, cx: &mut Context<FreshSettings>) {
        self.narrowed = Narrowed::default();
        self.side = ScrollHandle::new();
        self.query = words.clone();
        self.search.update(cx, |search, cx| search.set_text(words, window, cx));
    }

    pub(super) fn speak(&self, lang: Lang, window: &mut Window, cx: &mut Context<FreshSettings>) {
        self.search.update(cx, |search, cx| search.respec(looks(Word::ShopSearch, lang), window, cx));
    }
}

const fn moved_to(moved: Moved) -> Word {
    match moved {
        Moved::Repository => Word::MovedRepository,
        Moved::Signer => Word::MovedSigner,
    }
}

fn hitch_text(hitch: &Hitch, lang: Lang) -> SharedString {
    let (word, detail) = match hitch {
        Hitch::Offline => (Word::HitchOffline, None),
        Hitch::NotTrusted => (Word::HitchNotTrusted, None),
        Hitch::Behind => (Word::HitchBehind, None),
        Hitch::TooOld => (Word::HitchTooOld, None),
        Hitch::Damaged => (Word::HitchDamaged, None),
        Hitch::Moved(moved) => (moved_to(*moved), None),
        Hitch::Withdrawn(why) => (Word::StateRevoked, Some(why)),
        Hitch::Other(why) => (Word::NotDone, Some(why)),
    };
    detail.map_or_else(|| word.shared(lang), |detail| format!("{}: {detail}", word.text(lang)).into())
}

fn hitch(item: &Hitch, lang: Lang) -> AnyElement {
    Text::plain("hitch", hitch_text(item, lang)).size(Size::S).paint(Tone::Warn).lines(3).into_any_element()
}

fn put_error_text(error: &PutError, lang: Lang) -> SharedString {
    match error {
        PutError::Unavailable => say(lang, ("市场现在不可用，请稍后再试", "The market is unavailable right now. Try again later")),
        PutError::Missing => say(lang, ("市场里已经找不到这个插件，已刷新列表", "This plugin is no longer listed in the market")),
        PutError::Ambiguous => say(lang, ("市场存在重复条目，无法安全安装", "Duplicate market entries prevent safe installation")),
        PutError::Stale => say(lang, ("报价已过期或插件状态刚变过，请刷新后再试", "This offer is stale or the plugin just changed. Refresh and try again")),
        PutError::Busy => say(lang, ("这个插件正在处理中，请稍候", "This plugin is already busy. Please wait")),
        PutError::NeedsConfirmation(moved) => moved_to(*moved).shared(lang),
        PutError::WriteFailed(why) => format!("{}: {why}", say(lang, ("写入失败", "Write failed"))).into(),
        PutError::Failed(item) => hitch_text(item, lang),
    }
}

const fn is_barred(good: &Good) -> bool {
    matches!(good.hitch, Some(Hitch::NotTrusted | Hitch::Damaged | Hitch::Withdrawn(_)))
}

fn on_its_way(good: &Good, lang: Lang) -> Option<AnyElement> {
    let (word, part) = match good.going? {
        Going::Waiting => (Word::GoingWaiting, None),
        Going::Downloading(part) => (Word::GoingDownloading, Some(part)),
        Going::Installing => (Word::GoingInstalling, None),
    };
    let word = word.shared(lang);
    Some(match part {
        Some(part) => Stack::new("going").gap(Size::Xs)
            .child(Text::plain("part", format!("{word} {:.0}%", part * 100.0)).size(Size::S).paint(Tone::Info))
            .child(Progress::new("progress", word, Amount::Value(part)).size(Size::S)).into_any_element(),
        None => Text::plain("going", word).size(Size::S).paint(Tone::Info).into_any_element(),
    })
}

impl FreshSettings {
    fn node_blocked(&self, good: &Good) -> bool {
        good.runtime == fuyu_api::PluginRuntime::Node
            && (!app_kernel::supports_runtime(good.runtime) || self.node_unsupported())
    }

    fn good_title(&self, id: &str, lang: Lang) -> SharedString {
        self.known.facts.shop.as_ref()
            .and_then(|shop| shop.goods.iter().find(|good| good.id == id))
            .map_or_else(|| id.to_owned().into(), |good| said(&good.title, lang))
    }

    fn finish_market_put(&mut self, id: String, cancelled: Arc<AtomicBool>, result: Result<(), SharedString>, cx: &mut Context<Self>) {
        if self.market.cancels.get(&id).is_some_and(|now| Arc::ptr_eq(now, &cancelled)) {
            self.market.cancels.remove(&id);
            self.busy.remove(&id);
        }
        if !cancelled.load(Ordering::Acquire) {
            if let Err(why) = result {
                let title = self.good_title(&id, Theme::of(cx).lang);
                self.say_problem_of(&title, Word::NotDone, &why, cx);
            }
            self.reload(cx);
        }
    }

    fn cancel_in_market(&mut self, id: String, cx: &mut Context<Self>) {
        if let Some(flag) = self.market.cancels.remove(&id) {
            flag.store(true, Ordering::Release);
        }
        self.busy.remove(&id);
        self.source.cancel_put(&id);
        cx.notify();
        self.reload(cx);
    }

    fn put_in_market(&mut self, id: String, also_moved: bool, cx: &mut Context<Self>) {
        if self.busy.contains_key(&id) {
            return;
        }
        let lang = Theme::of(cx).lang;
        if let Some(offered) = &self.known.offered_shop {
            let offer = match offered.for_plugin(&id).and_then(|row| row.offer.map(Clone::clone)) {
                Ok(offer) => offer,
                Err(why) => {
                    let title = self.good_title(&id, lang);
                    self.say_problem_of(&title, Word::NotDone, &put_error_text(&why, lang), cx);
                    self.reload(cx);
                    return;
                }
            };
            let cancelled = Arc::new(AtomicBool::new(false));
            self.market.cancels.insert(id.clone(), Arc::clone(&cancelled));
            self.busy.insert(id.clone(), true);
            self.problem = None;
            cx.notify();
            cx.spawn(async move |this, cx| {
                let done = cx.background_spawn(async move {
                    if also_moved { offer.put_confirmed().await } else { offer.put().await }
                }).await;
                let _ = this.update(cx, |this, cx| {
                    let result = done.map(drop).map_err(|why| put_error_text(&why, Theme::of(cx).lang));
                    this.finish_market_put(id, cancelled, result, cx);
                });
            }).detach();
            return;
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        self.market.cancels.insert(id.clone(), Arc::clone(&cancelled));
        self.busy.insert(id.clone(), true);
        self.problem = None;
        cx.notify();
        let source = Arc::clone(&self.source);
        let name = id.clone();
        cx.spawn(async move |this, cx| {
            let done = cx.background_spawn(async move { source.act(&name, Act::Put { also_moved }).await }).await;
            let _ = this.update(cx, |this, cx| {
                let result = done.map_err(SharedString::from);
                this.finish_market_put(id, cancelled, result, cx);
            });
        }).detach();
    }

    pub(super) fn do_in_market(&mut self, plugin: Option<String>, work: impl FnOnce(&dyn Source) -> Doing + Send + 'static, cx: &mut Context<Self>) {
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
            let _ = this.update(cx, |this, cx| {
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

    fn reset_market_scroll(&mut self) {
        self.market.side = ScrollHandle::new();
        if self.at == crate::pages::MARKET {
            self.scroll = ScrollHandle::new();
        }
    }

    fn market_bar(&self, lang: Lang, cx: &Context<Self>) -> AnyElement {
        let to = cx.weak_entity();
        let sheet = Theme::of(cx).on_sheet(self.ground);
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
            this.market.peeking = false;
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
        let among = Narrowed { category: None, ..self.market.narrowed.clone() };
        let categories = self.known.facts.shop.iter().flat_map(|shop| &shop.goods).filter(|good| among.takes(good)).map(|good| Category::of(&good.categories));
        let tabs = category_tabs(categories, self.market.narrowed.category, lang, &to, |this, category| {
            this.market.narrowed.category = category;
            this.reset_market_scroll();
        });
        let actions = vec![arrange.into_any_element(), narrowed.into_any_element(), options.into_any_element()];
        let top = toolbar(self.market.search.clone().into_any_element(), maker, actions, self.shelf.width, &sheet);
        header_bar(self.shelf.measure(cx).into_any_element(), top, second_row(tabs, switch), &sheet).into_any_element()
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

    fn shown_goods<'a>(&self, shop: &'a Shop, lang: Lang) -> Vec<&'a Good> {
        let mut initials = self.shelf.initials.borrow_mut();
        let mut query = Query::new(&self.market.query, &mut initials, true);
        let mut goods: Vec<_> = shop.goods.iter().filter(|good| {
            self.market.narrowed.takes(good) && query.as_mut().is_none_or(|query| {
                query.rank(&good.title.zh, &good.title.en, &[&good.summary.zh, &good.summary.en, &good.id, &good.publisher]).is_some()
            })
        }).collect();
        drop(initials);
        match self.market.sort {
            Sort::Usual => goods.sort_by_cached_key(|good| (!good.can_update, good.installed.is_some(), !good.official, self.order_of(&said(&good.title, lang), lang))),
            Sort::Name => goods.sort_by_cached_key(|good| self.order_of(&said(&good.title, lang), lang)),
            Sort::Size => goods.sort_by_cached_key(|good| (std::cmp::Reverse(good.size), self.order_of(&said(&good.title, lang), lang))),
        }
        goods
    }

    fn market_lines(&self, goods: Vec<&Good>, view: View, columns: usize, theme: &Theme, cx: &Context<Self>) -> Vec<AnyElement> {
        let lang = theme.lang;
        let sections = match self.market.group {
            Group::None => Section::whole(goods),
            Group::Category => Section::by_category(goods, lang, |good| Category::of(&good.categories)),
            Group::State => {
                let (updates, rest): (Vec<_>, Vec<_>) = goods.into_iter().partition(|good| good.can_update);
                let (installed, missing): (Vec<_>, Vec<_>) = rest.into_iter().partition(|good| good.installed.is_some());
                vec![
                    Section { key: "updates", title: Some(Word::ShopHasUpdate.shared(lang)), items: updates },
                    Section { key: "missing", title: Some(Word::ShopMissing.shared(lang)), items: missing },
                    Section { key: "installed", title: Some(Word::ShopInstalled.shared(lang)), items: installed },
                ]
            }
        };
        let to = cx.weak_entity();
        let fold = Rc::new(move |key: &'static str, cx: &mut App| {
            let _ = to.update(cx, |this, cx| {
                if !this.market.closed.remove(key) {
                    this.market.closed.insert(key);
                }
                cx.notify();
            });
        });
        let sheet = theme.on_sheet(self.ground);
        board((view, columns), sections, &self.market.closed, &sheet, |good| good.id.clone(), |good| {
            if view == View::List { self.good(good, theme, cx) } else { self.good_cell(good, view, lang, cx) }
        }, fold).lines
    }

    fn market_trouble(&self, shop: &Shop, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let lang = theme.lang;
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

    fn market_missing(lang: Lang) -> AnyElement {
        Empty::new("unavailable", EmptyKind::Nothing, Word::ShopNotRead.shared(lang)).hint(Word::ShopUnavailable.shared(lang)).into_any_element()
    }

    pub(super) fn market_page(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let Some(shop) = &self.known.facts.shop else {
            return Self::market_missing(lang);
        };
        let goods = self.shown_goods(shop, lang);
        let nothing = goods.is_empty().then(|| Self::market_nothing(shop, lang));
        let view = if self.market.view == View::Split { View::Compact } else { self.market.view };
        let lines = self.market_lines(goods, view, view.columns(self.shelf.width), theme, cx);
        div().w_full().flex().flex_col().gap(theme.space(Size::L))
            .child(self.market_bar(lang, cx))
            .children(self.market_trouble(shop, theme, cx))
            .children(nothing)
            .child(div().w_full().flex().flex_col().children(lines))
            .child(self.detail_drawer(self.market.opened.as_deref(), self.market.peeking, theme, cx, |this| this.market.peeking = false))
            .child(self.market_options(shop, theme, cx))
            .into_any_element()
    }

    pub(super) fn market_split(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let Some(shop) = &self.known.facts.shop else {
            return Self::market_missing(lang);
        };
        let goods = self.shown_goods(shop, lang);
        let chosen = goods.iter().find(|good| self.market.opened.as_deref() == Some(good.id.as_str())).or_else(|| goods.first()).copied();
        let nothing = goods.is_empty().then(|| Self::market_nothing(shop, lang));
        let lines = self.market_lines(goods, View::Split, 1, theme, cx);
        let list = div().id("market-list").size_full().flex().flex_col().overflow_y_scroll().track_scroll(&self.market.side).children(lines);
        let card = theme.on_sheet(self.ground).colors.card;
        let right = match chosen {
            Some(good) => {
                let cancel = self.cancel_button(good, lang, cx);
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
                div().id("market-detail").size_full().overflow_y_scroll().rounded(unit(Entry::ROUND)).bg(card).p(theme.space(Size::L)).children(sheet).into_any_element()
            },
            None => div().children(nothing).into_any_element(),
        };
        let latest = self.topic_feedback(theme, cx);
        let bottom = if latest.is_some() { theme.space(Size::S) } else { unit(SideShell::INSET) };
        let body = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .px(unit(SideShell::INSET))
            .pt(unit(super::body::TOP))
            .pb(bottom)
            .child(div().size_full().max_w(unit(super::body::FORM_WIDTH)).mx_auto().flex().flex_col().gap(theme.space(Size::L))
                .child(self.market_bar(lang, cx))
                .children(self.market_trouble(shop, theme, cx))
                .child(div().flex_1().min_h_0().w_full().flex().gap(unit(16.0))
                    .child(div().flex_none().h_full().w(unit(views::SIDE_WIDE - SideShell::INSET)).child(list))
                    .child(div().flex_1().min_w_0().h_full().child(right)))
                .child(self.market_options(shop, theme, cx)));
        div().size_full().flex().flex_col().child(body).children(latest.map(super::body::docked)).into_any_element()
    }

    fn good_cell(&self, good: &Good, view: View, lang: Lang, cx: &Context<Self>) -> AnyElement {
        let title = said(&good.title, lang);
        let shape = if view == View::Cards { Shape::Tile } else { Shape::Compact };
        let chosen = self.market.opened.as_deref() == Some(good.id.as_str());
        let (this, id) = (cx.weak_entity(), good.id.clone());
        let mut entry = Entry::new(SharedString::from(good.id.clone()), title.clone())
            .shape(shape)
            .selected(view == View::Split && chosen)
            .icon(good.icon.clone().unwrap_or_else(|| IconSource::Name("puzzle".into())))
            .note(said(&good.summary, lang))
            .on_press(move |_, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.market.opened = Some(id.clone());
                    this.market.peeking = view != View::Split;
                    cx.notify();
                });
            });
        if !good.official && view != View::Split {
            entry = entry.badge(Word::ShownCommunity.shared(lang), Tone::Accent);
        }
        if good.hitch.is_some() || good.moved.is_some() {
            entry = entry.badge(Word::NotDone.shared(lang), Tone::Warn);
        } else if self.node_blocked(good) {
            entry = entry.badge(say(lang, ("不支持", "Unsupported")), Tone::Warn);
        }
        if view == View::Split {
            if good.can_update {
                entry = entry.after(Badge::new(app_kit::badge::BadgeKind::Dot).paint(Tone::Accent));
            }
            return entry.into_any_element();
        }
        if view == View::Cards && good.installed.is_some() && self.has_plugin_page(&good.id) {
            entry = entry.after(self.good_settings(good, lang, cx));
        }
        if let Some(cancel) = self.cancel_button(good, lang, cx) {
            entry = entry.after(cancel);
        }
        entry = match self.put_button(good, lang, cx) {
            Some(button) => entry.after(button.size(Size::S)),
            None => entry.after(Text::plain("installed", Word::ShopInstalled.shared(lang)).size(Size::S).paint(Tone::Dim)),
        };
        entry.into_any_element()
    }

    fn good_settings(&self, good: &Good, lang: Lang, cx: &Context<Self>) -> Button {
        let (this, id) = (cx.weak_entity(), good.id.clone());
        let name = format!("{}: {}", said(&good.title, lang), Word::PluginSettings.text(lang));
        Button::icon_only("open", "settings", name).style(ButtonStyle::Ghost).on_press(move |window, cx| {
            let _ = this.update(cx, |this, cx| this.enter(pages::plugin_page(&id).into(), window, cx));
        })
    }

    pub(super) fn good_notices(good: &Good, lang: Lang) -> Vec<AnyElement> {
        let runtime = (!app_kernel::supports_runtime(good.runtime)).then(|| {
            Text::plain("runtime", say(lang, ("此系统不支持 Node 插件", "Node plugins are unavailable on this system")))
                .size(Size::S)
                .paint(Tone::Warn)
                .lines(3)
                .into_any_element()
        });
        let barred = is_barred(good).then(|| Text::plain("barred", Word::ShopBarred.shared(lang)).size(Size::S).paint(Tone::Warn).into_any_element());
        runtime
            .into_iter()
            .chain(on_its_way(good, lang))
            .chain(good.moved.map(|moved| hitch(&Hitch::Moved(moved), lang)))
            .chain(barred)
            .chain(good.hitch.as_ref().filter(|_| good.moved.is_none()).map(|why| hitch(why, lang)))
            .collect()
    }

    fn good_notices_for(&self, good: &Good, lang: Lang) -> Vec<AnyElement> {
        let mut notices = Self::good_notices(good, lang);
        if good.runtime == fuyu_api::PluginRuntime::Node
            && app_kernel::supports_runtime(good.runtime)
            && self.node_unsupported()
        {
            notices.insert(
                0,
                Text::plain("runtime", say(lang, ("此系统不支持 Node 插件", "Node plugins are unavailable on this system")))
                    .size(Size::S)
                    .paint(Tone::Warn)
                    .lines(3)
                    .into_any_element(),
            );
        } else if good.installed.is_some() && !good.can_update && self.is_node_missing_for(&good.id) {
            notices.insert(
                0,
                Text::plain("node-missing", Word::NodeUnavailable.shared(lang))
                    .size(Size::S)
                    .paint(Tone::Warn)
                    .lines(3)
                    .into_any_element(),
            );
        }
        notices
    }

    fn cancel_button(&self, good: &Good, lang: Lang, cx: &Context<Self>) -> Option<Button> {
        let cancellable = matches!(good.going, Some(Going::Waiting | Going::Downloading(_)))
            || (good.going.is_none() && self.market.cancels.contains_key(&good.id));
        if !cancellable {
            return None;
        }
        let (this, id) = (cx.weak_entity(), good.id.clone());
        let cancel_word = say(lang, ("取消", "Cancel"));
        Some(Button::new("cancel-put", cancel_word.clone())
            .name(format!("{}: {cancel_word}", said(&good.title, lang)))
            .style(ButtonStyle::Ghost)
            .size(Size::S)
            .on_press(move |_, cx| {
                let id = id.clone();
                let _ = this.update(cx, |this, cx| this.cancel_in_market(id, cx));
            }))
    }

    pub(super) fn put_button(&self, good: &Good, lang: Lang, cx: &Context<Self>) -> Option<Button> {
        let word = match (&good.installed, good.can_update) {
            (None, _) => Word::ShopInstall,
            (Some(_), true) => Word::ShopUpdate,
            (Some(_), false) if self.is_node_missing_for(&good.id) && self.source.node_manager().is_some() => {
                let unsupported = self.node_blocked(good);
                let this = cx.weak_entity();
                let label = say(lang, ("准备 Node", "Prepare Node"));
                return Some(Button::new("prepare-node", label.clone())
                    .name(format!("{}: {label}", said(&good.title, lang)))
                    .style(ButtonStyle::Primary)
                    .busy(self.market.node.busy)
                    .disabled(unsupported)
                    .on_press(move |_, cx| {
                        let _ = this.update(cx, |this, cx| this.prepare_node(cx));
                    }));
            }
            (Some(_), false) => return None,
        };
        let word = match good.going {
            Some(Going::Downloading(_)) => Word::GoingDownloading,
            Some(Going::Installing) => Word::GoingInstalling,
            _ => word,
        };
        let (this, plugin, also_moved) = (cx.weak_entity(), good.id.clone(), good.moved.is_some());
        Some(Button::new("put", word.shared(lang))
            .name(format!("{}: {}", said(&good.title, lang), word.text(lang)))
            .style(if good.can_update { ButtonStyle::Primary } else { ButtonStyle::Plain })
            .busy(good.going.is_some() || self.busy.contains_key(&good.id))
            .disabled(self.node_blocked(good) || is_barred(good))
            .when(also_moved, |button| button.confirm(Word::ShopUpdateMoved.shared(lang)))
            .on_press(move |_, cx| {
                let id = plugin.clone();
                let _ = this.update(cx, |this, cx| this.put_in_market(id, also_moved, cx));
            }))
    }

    fn good(&self, good: &Good, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let title = said(&good.title, lang);
        let colors = theme.on_sheet(self.ground).colors;
        let versions = match &good.installed {
            Some(installed) if good.can_update => format!("{installed} → {}", good.version),
            Some(installed) => installed.clone(),
            None => good.version.clone(),
        };
        let from = if good.official { Word::ShopOfficial.shared(lang) } else { good.publisher.clone().into() };
        let heading = Stack::new("heading").across().wrap(true).gap(Size::S)
            .child(Text::plain("title", title.clone()).bold(true))
            .child(Badge::text(Word::runtime(good.runtime).shared(lang)).paint(Tone::Dim))
            .child(Text::plain("version", format!("{from} · {versions}")).size(Size::Xs).paint(Tone::Dim))
            .children((good.installed.is_some() && !good.can_update).then(|| Badge::text(Word::ShopInstalled.shared(lang)).paint(Tone::Good)));
        let about = Stack::new("about").gap(Size::Xs)
            .child(heading)
            .child(Text::plain("summary", said(&good.summary, lang)).size(Size::S).paint(Tone::Dim).lines(2))
            .children(self.good_notices_for(good, lang));
        let (this, id) = (cx.weak_entity(), good.id.clone());
        let icon = good.icon.clone().unwrap_or_else(|| IconSource::Name("puzzle".into()));
        let open = div()
            .id(SharedString::from(format!("good-open-{}", good.id)))
            .role(Role::Button)
            .aria_label(format!("{title}: {}", Word::PluginDetails.text(lang)))
            .tab_index(0)
            .tab_stop(app_kit::lively(cx))
            .flex_1()
            .min_w(unit(230.0))
            .px(theme.space(Size::S))
            .py(theme.space(Size::Xs))
            .rounded(unit(Entry::ROUND))
            .border(px(1.5))
            .border_color(transparent_black())
            .cursor_pointer()
            .hover(move |style| style.bg(colors.hover.opacity(0.5)))
            .focus_visible(move |style| style.border_color(colors.focus))
            .on_click(move |_, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.market.opened = Some(id.clone());
                    this.market.peeking = true;
                    cx.notify();
                });
            })
            .flex()
            .items_center()
            .gap(theme.space(Size::L))
            .child(Icon::new(icon).size(Size::Xl).paint(Tone::Accent))
            .child(div().flex_1().min_w_0().child(about));
        let settings = (good.installed.is_some() && self.has_plugin_page(&good.id)).then(|| self.good_settings(good, lang, cx));
        let line = div().w_full().flex().flex_wrap().items_center().gap(theme.space(Size::L))
            .child(open)
            .child(div().flex_none().ml_auto().flex().items_center().gap(theme.space(Size::Xs)).children(self.cancel_button(good, lang, cx)).children(self.put_button(good, lang, cx)).children(settings));
        Stack::new(SharedString::from(good.id.clone())).name(title).padded(Size::M).child(line).into_any_element()
    }

    pub(super) fn beta_toggle(&self, good: &Good, lang: Lang, cx: &Context<Self>) -> Option<Toggle> {
        (good.installed.is_some() && (good.beta || good.has_beta)).then(|| {
            let (this, plugin) = (cx.weak_entity(), good.id.clone());
            Toggle::new("beta", Word::ShopBeta.shared(lang), good.beta).hint(Word::ShopBetaHelp.shared(lang)).on_change(move |on, _, cx| {
                let plugin = plugin.clone();
                let _ = this.update(cx, |this, cx| {
                    if let Some(good) = Arc::make_mut(&mut this.known.facts).shop.as_mut().and_then(|shop| shop.goods.iter_mut().find(|good| good.id == plugin)) {
                        good.beta = on;
                    }
                    this.changes += 1;
                    let before = Before::Market { beta_of: Some(plugin.clone()), on: !on };
                    this.remember(format!("market/beta {plugin}").into(), Word::ShopBeta.shared(lang), Some(before), cx);
                    this.send(Box::new(move |source| source.take_betas(&plugin, on).map(|()| None)), cx);
                    this.reload(cx);
                });
            })
        })
    }
}
