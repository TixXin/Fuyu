use std::{collections::HashSet, rc::Rc, sync::Arc};

use serde::{Deserialize, Serialize};

use app_kit::{
    Amount, Lang, Opt, Size, Theme, Tone,
    badge::Badge,
    drawer::Drawer,
    entry::{Entry, Shape},
    button::{Button, ButtonStyle},
    empty::{Empty, EmptyKind},
    icon::{Icon, IconSource},
    input::{Input, InputSent},
    select::Select,
    side_shell::SideShell,
    progress::Progress,
    stack::{Fill, Stack},
    text::Text,
    toggle::Toggle,
    unit,
};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Subscription, WeakEntity, Window, div, prelude::FluentBuilder,
};

use super::{
    FreshSettings, abilities, before::Before, pages, panels::looks,
    plugins::{Kind, views::{self, Category, Group, MARKET_GROUP, MARKET_VIEW, Section, View, arrange_button, board, category_tabs, group_choice, sort_choice, view_switch}},
    toolbar::{Maker, chips, filter_button, group, switch, toolbar},
};
use crate::{
    Act, Doing, Source, Word,
    shop::{Going, Good, Hitch, Moved, Shop, Stock},
    spec::said,
    search::hits::Query,
};

const MEGABYTE: f64 = 1_048_576.0;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Have {
    #[default]
    All,
    Missing,
    Installed,
    Updates,
}

const HAVE: [(Have, &str, Word); 4] = [(Have::All, "all", Word::ShownAll), (Have::Missing, "missing", Word::ShopMissing), (Have::Installed, "installed", Word::ShopInstalled), (Have::Updates, "updates", Word::ShopHasUpdate)];

const MAKERS: [(Maker, &str, Word); 3] = [(Maker::All, "all", Word::ShownAll), (Maker::Official, "official", Word::ShopOfficial), (Maker::Community, "community", Word::ShownCommunity)];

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
    let have = chips("have", Word::FilterInstall.shared(lang), &HAVE, narrowed.have, lang, to, |this, have, _| this.market.narrowed.have = have);
    let kind = chips("kind", Word::FilterKind.shared(lang), &Kind::EVERY, narrowed.kind, lang, to, |this, kind, _| this.market.narrowed.kind = kind);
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
                cx.notify();
            });
        });
        made.push(group("by-author", Word::FilterAuthor.shared(lang), select).into_any_element());
    }
    made.push(switch("with-beta", Word::ShopHasBeta.shared(lang), narrowed.beta, to, |this, on| this.market.narrowed.beta = on).into_any_element());
    made
}

pub(super) const BY_ITSELF: &str = "market/by-itself";

pub(super) struct Market {
    narrowed: Narrowed,
    pub(super) sort: Sort,
    pub(super) view: View,
    pub(super) group: Group,
    closed: HashSet<&'static str>,
    peeking: bool,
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
            this.market.query = text.clone();
            cx.notify();
        });
        Self {
            narrowed: Narrowed::default(),
            sort: Sort::default(),
            view: View::default(),
            group: Group::default(),
            closed: HashSet::new(),
            peeking: false,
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

fn hitch(hitch: &Hitch, lang: Lang) -> AnyElement {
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
    let text = detail.map_or_else(|| word.shared(lang), |detail| format!("{}: {detail}", word.text(lang)).into());
    Text::plain("hitch", text).size(Size::S).paint(Tone::Warn).lines(3).into_any_element()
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
    pub(super) fn do_in_market(&mut self, plugin: Option<String>, work: impl FnOnce(&dyn Source) -> Doing + Send + 'static, cx: &mut Context<Self>) {
        if let Some(plugin) = &plugin {
            if self.busy.contains_key(plugin) {
                return;
            }
            self.busy.insert(plugin.clone(), true);
        }
        self.problem = None;
        cx.notify();
        let source = Arc::clone(&self.source);
        cx.spawn(async move |this, cx| {
            let done = cx.background_spawn(async move { work(source.as_ref()).await }).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(plugin) = &plugin {
                    this.busy.remove(plugin);
                }
                if let Err(why) = done {
                    this.say_problem(Word::NotDone, &why, cx);
                }
                this.reload(cx);
            });
        }).detach();
    }

    fn market_bar(&self, lang: Lang, cx: &Context<Self>) -> AnyElement {
        let to = cx.weak_entity();
        let maker = chips("maker", Word::ShownWhich.shared(lang), &MAKERS, self.market.narrowed.maker, lang, &to, |this, maker, _| this.market.narrowed.maker = maker);
        let narrowed = filter_button(self.market.narrowed.count(), lang, &to, |this| this.market.narrowed = Narrowed { maker: this.market.narrowed.maker, category: this.market.narrowed.category, ..Narrowed::default() }, groups);
        let options = self.options_button(Word::MarketOptions, lang, cx);
        let switch = view_switch(self.market.view, self.shelf.width, lang, &to, |this, view, cx| {
            this.market.view = view;
            this.market.peeking = false;
            this.keep(MARKET_VIEW, view, cx);
        });
        let arrange = arrange_button(lang, &to, |view, lang, to| {
            let grouped = group_choice(view.market.group, lang, to, |this, group, cx| {
                this.market.group = group;
                this.keep(MARKET_GROUP, group, cx);
            });
            let sorted = sort_choice(view.market.sort, &SORTS, lang, to, |this, sort, cx| {
                this.market.sort = sort;
                this.keep(SORTED, sort, cx);
            });
            vec![grouped, sorted]
        });
        let among = Narrowed { category: None, ..self.market.narrowed.clone() };
        let categories = self.known.facts.shop.iter().flat_map(|shop| &shop.goods).filter(|good| among.takes(good)).map(|good| Category::of(&good.categories));
        let tabs = category_tabs(categories, self.market.narrowed.category, lang, &to, |this, category| this.market.narrowed.category = category);
        let items = vec![maker.into_any_element(), switch.into_any_element(), arrange.into_any_element(), narrowed.into_any_element(), options.into_any_element()];
        div()
            .relative()
            .flex_none()
            .w_full()
            .flex()
            .flex_col()
            .gap(unit(10.0))
            .child(self.shelf.measure(cx))
            .child(toolbar(self.market.search.clone().into_any_element(), items))
            .child(div().w_full().child(tabs))
            .into_any_element()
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
        let line = sheet.colors.line;
        let mut previous = "";
        board(view, columns, sections, &self.market.closed, &sheet, |good| good.id.clone(), |good| {
            if view != View::List {
                return self.good_cell(good, view, lang, cx);
            }
            let is_first = previous.is_empty();
            previous = "row";
            div().w_full().when(!is_first, |made| made.border_t_1().border_color(line)).child(self.good(good, theme, cx)).into_any_element()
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
            .child(self.market_peek(shop, view, theme, cx))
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
            Some(good) => div().id("market-detail").size_full().overflow_y_scroll().rounded(unit(Entry::ROUND)).bg(card).p(theme.space(Size::L)).child(self.good_detail(good, lang, cx)).into_any_element(),
            None => div().children(nothing).into_any_element(),
        };
        div()
            .size_full()
            .px(unit(SideShell::INSET))
            .pt(unit(super::body::TOP))
            .pb(unit(SideShell::INSET))
            .child(div().size_full().max_w(unit(super::body::FORM_WIDTH)).mx_auto().flex().flex_col().gap(theme.space(Size::L))
                .child(self.market_bar(lang, cx))
                .children(self.market_trouble(shop, theme, cx))
                .child(div().flex_1().min_h_0().w_full().flex().gap(unit(16.0))
                    .child(div().flex_none().h_full().w(unit(views::SIDE_WIDE - SideShell::INSET)).child(list))
                    .child(div().flex_1().min_w_0().h_full().child(right)))
                .child(self.market_options(shop, theme, cx)))
            .into_any_element()
    }

    fn market_peek(&self, shop: &Shop, view: View, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let chosen = shop.goods.iter().find(|good| self.market.opened.as_deref() == Some(good.id.as_str()));
        let title = chosen.map_or_else(|| Word::PluginDetails.shared(lang), |good| said(&good.title, lang));
        let is_open = self.market.peeking && view != View::List && chosen.is_some();
        let this = cx.weak_entity();
        let drawer = Drawer::new("market-good", title, Word::Close.shared(lang), is_open)
            .on_close(move |_, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.market.peeking = false;
                    cx.notify();
                });
            })
            .children(chosen.map(|good| self.good_detail(good, lang, cx)));
        div().absolute().child(drawer).into_any_element()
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
                    this.market.peeking = true;
                    cx.notify();
                });
            });
        if !good.official && view != View::Split {
            entry = entry.badge(Word::ShownCommunity.shared(lang), Tone::Accent);
        }
        if good.hitch.is_some() || good.moved.is_some() {
            entry = entry.badge(Word::NotDone.shared(lang), Tone::Warn);
        }
        if view == View::Split {
            if good.can_update {
                entry = entry.after(Badge::new(app_kit::badge::BadgeKind::Dot).paint(Tone::Accent));
            }
            return entry.into_any_element();
        }
        if view == View::Cards && good.installed.is_some() {
            entry = entry.after(self.good_settings(good, lang, cx));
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

    fn good_notices(good: &Good, lang: Lang) -> Vec<AnyElement> {
        let runtime = (!app_kernel::supports_runtime(good.runtime)).then(|| Text::plain("runtime", Word::NodeUnavailable.shared(lang)).size(Size::S).paint(Tone::Warn).lines(3).into_any_element());
        let barred = is_barred(good).then(|| Text::plain("barred", Word::ShopBarred.shared(lang)).size(Size::S).paint(Tone::Warn).into_any_element());
        runtime
            .into_iter()
            .chain(on_its_way(good, lang))
            .chain(good.moved.map(|moved| hitch(&Hitch::Moved(moved), lang)))
            .chain(barred)
            .chain(good.hitch.as_ref().filter(|_| good.moved.is_none()).map(|why| hitch(why, lang)))
            .collect()
    }

    fn good_detail(&self, good: &Good, lang: Lang, cx: &Context<Self>) -> AnyElement {
        let icon = good.icon.clone().unwrap_or_else(|| IconSource::Name("puzzle".into()));
        let head = div().w_full().flex().items_center().gap(unit(12.0))
            .child(Icon::new(icon).size(Size::Xl).paint(Tone::Accent))
            .child(div().flex_1().min_w_0().child(Text::plain("title", said(&good.title, lang)).bold(true).size(Size::L)))
            .children(good.installed.is_some().then(|| self.good_settings(good, lang, cx)))
            .children(self.put_button(good, lang, cx));
        Stack::new(SharedString::from(format!("detail-{}", good.id)))
            .gap(Size::M)
            .child(head)
            .child(Text::plain("summary", said(&good.summary, lang)).size(Size::S).paint(Tone::Dim))
            .children(Self::good_notices(good, lang))
            .child(self.more_of(good, lang, cx))
            .into_any_element()
    }

    pub(super) fn put_button(&self, good: &Good, lang: Lang, cx: &Context<Self>) -> Option<Button> {
        let word = match (&good.installed, good.can_update) {
            (None, _) => Word::ShopInstall,
            (Some(_), true) => Word::ShopUpdate,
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
            .disabled(!app_kernel::supports_runtime(good.runtime) || is_barred(good))
            .when(also_moved, |button| button.confirm(Word::ShopUpdateMoved.shared(lang)))
            .on_press(move |_, cx| {
                let id = plugin.clone();
                let _ = this.update(cx, |this, cx| {
                    let name = id.clone();
                    this.do_in_market(Some(id), move |source| source.act(&name, Act::Put { also_moved }), cx);
                });
            }))
    }

    fn good(&self, good: &Good, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let title = said(&good.title, lang);
        let is_open = self.market.opened.as_deref() == Some(good.id.as_str());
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
            .children(Self::good_notices(good, lang));
        let (this, id) = (cx.weak_entity(), good.id.clone());
        let details = Button::icon_only("details", if is_open { "chevron-up" } else { "chevron-down" }, format!("{title}: {}", Word::PluginDetails.text(lang)))
            .style(ButtonStyle::Ghost).expanded(is_open)
            .on_press(move |_, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.market.opened = (!is_open).then(|| id.clone());
                    cx.notify();
                });
            });
        let settings = good.installed.is_some().then(|| self.good_settings(good, lang, cx));
        let icon = good.icon.clone().unwrap_or_else(|| IconSource::Name("puzzle".into()));
        let line = div().w_full().flex().flex_wrap().items_center().gap(theme.space(Size::L))
            .child(div().flex_1().min_w(unit(230.0)).flex().items_center().gap(theme.space(Size::L))
                .child(Icon::new(icon).size(Size::Xl).paint(Tone::Accent))
                .child(div().flex_1().min_w_0().child(about)))
            .child(div().flex_none().ml_auto().flex().items_center().gap(theme.space(Size::Xs)).children(self.put_button(good, lang, cx)).children(settings).child(details));
        Stack::new(SharedString::from(good.id.clone())).name(title).padded(Size::L).gap(Size::L)
            .child(line)
            .children(is_open.then(|| self.more_of(good, lang, cx)))
            .into_any_element()
    }

    fn more_of(&self, good: &Good, lang: Lang, cx: &Context<Self>) -> AnyElement {
        let size = format!("{:.1} MB · {} · {} · {}", (good.size as f64 / MEGABYTE).max(0.1), Word::runtime(good.runtime).text(lang), good.publisher, good.id);
        let notes = said(&good.notes, lang);
        let betas = (good.installed.is_some() && (good.beta || good.has_beta)).then(|| {
            let (this, plugin) = (cx.weak_entity(), good.id.clone());
            Toggle::new("beta", Word::ShopBeta.shared(lang), good.beta).hint(Word::ShopBetaHelp.shared(lang)).on_change(move |on, _, cx| {
                let plugin = plugin.clone();
                let _ = this.update(cx, |this, cx| {
                    if let Some(good) = this.known.facts.shop.as_mut().and_then(|shop| shop.goods.iter_mut().find(|good| good.id == plugin)) {
                        good.beta = on;
                    }
                    this.changes += 1;
                    let before = Before::Market { beta_of: Some(plugin.clone()), on: !on };
                    this.remember(format!("market/beta {plugin}").into(), Word::ShopBeta.shared(lang), Some(before), cx);
                    this.send(Box::new(move |source| source.take_betas(&plugin, on).map(|()| None)), cx);
                    this.reload(cx);
                });
            })
        });
        let uses = abilities::listed(good.needs.iter().map(String::as_str), good.runtime, lang)
            .map(|lines| Stack::new("uses").gap(Size::Xs).child(Text::plain("heading", Word::Abilities.shared(lang)).size(Size::S).bold(true)).child(lines));
        Stack::new("more").gap(Size::M)
            .child(Text::plain("size", size).size(Size::S).paint(Tone::Dim).selectable(true))
            .children(uses)
            .children((!notes.is_empty()).then(|| Stack::new("notes").title(Word::ShopNotes.shared(lang)).fill(Fill::Sunken).padded(Size::L)
                .child(Text::plain("notes", notes).size(Size::S))))
            .children(betas.map(super::body::flush))
            .into_any_element()
    }
}
