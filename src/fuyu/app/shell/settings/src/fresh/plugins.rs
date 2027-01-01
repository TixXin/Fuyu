pub(in crate::fresh) mod listing;
mod row;
pub(in crate::fresh) mod switch;
pub(in crate::fresh) mod views;

use std::{cell::RefCell, collections::{HashMap, HashSet}, rc::Rc, sync::Arc};

use app_kernel::Preferences;
use fuyu_api::PluginRuntime;
use serde::{Deserialize, Serialize};
use app_kit::{
    Lang, Size, Theme, Tone,
    button::Button,
    empty::{Empty, EmptyKind},
    input::{Input, InputSent},
    side_shell::SideShell,
    unit,
};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement, SharedString,
    Styled, Subscription, WeakEntity, Window, div,
};

use super::{
    FreshSettings, panels::looks,
    toolbar::{Maker, chips, filter_button, group, header_bar, maker_switch, switch as filter_switch, toolbar},
    try_update::TryUpdate, width::Room,
};
use listing::{Asked, Listing};
use views::{Category, FoldSection, Group, Line, PLUGIN_GROUP, PLUGIN_VIEW, Section, View, arrange_button, board, category_tabs, group_choice, second_row, say, sort_choice, view_switch};
use crate::{Card, Facts, Offer, Word, search::text::{Query, Text, narrow}, spec::said};
use row::Row;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum State {
    #[default]
    All,
    On,
    Off,
    Trouble,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Kind {
    #[default]
    All,
    Rust,
    Node,
}

impl Kind {
    pub(super) const EVERY: [(Self, &str, Word); 3] = [(Self::All, "all", Word::ShownAll), (Self::Rust, "rust", Word::RustPlugin), (Self::Node, "node", Word::NodePlugin)];

    pub(super) fn takes(self, runtime: PluginRuntime) -> bool {
        match self {
            Self::All => true,
            Self::Rust => runtime == PluginRuntime::Rust,
            Self::Node => runtime == PluginRuntime::Node,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Gives {
    #[default]
    All,
    Page,
    Bar,
    Widget,
    Key,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Filter {
    pub(super) maker: Maker,
    pub(super) state: State,
    pub(super) kind: Kind,
    pub(super) gives: Gives,
    pub(super) settings: bool,
    pub(super) update: bool,
    pub(super) category: Option<Category>,
}

const STATES: [(State, &str, Word); 4] = [(State::All, "all", Word::ShownAll), (State::On, "on", Word::ShownOn), (State::Off, "off", Word::StateOff), (State::Trouble, "trouble", Word::ShownTrouble)];

const GIVES: [(Gives, &str, Word); 5] = [
    (Gives::All, "all", Word::ShownAll),
    (Gives::Page, "page", Word::GivesPage),
    (Gives::Bar, "bar", Word::GivesBar),
    (Gives::Widget, "widget", Word::GivesWidget),
    (Gives::Key, "key", Word::TabShortcuts),
];

struct Given<'a> {
    givers: HashSet<&'a str>,
    updates: HashSet<&'a str>,
}

impl<'a> Given<'a> {
    fn read(filter: Filter, facts: &'a Facts) -> Self {
        let of = |offers: &'a [Offer]| offers.iter().map(Offer::plugin).collect();
        let givers = match filter.gives {
            Gives::All => HashSet::new(),
            Gives::Page => of(&facts.pages),
            Gives::Bar => of(&facts.bar),
            Gives::Widget => of(&facts.widgets),
            Gives::Key => facts.commands.iter().map(|command| command.plugin.as_str()).collect(),
        };
        let goods = facts.shop.iter().filter(|_| filter.update).flat_map(|shop| &shop.goods);
        Self { givers, updates: goods.filter(|good| good.can_update).map(|good| good.id.as_str()).collect() }
    }
}

impl Filter {
    fn takes(self, card: &Card, given: &Given, on: Option<bool>) -> bool {
        let stands = match self.state {
            State::All => true,
            State::On => on == Some(true),
            State::Off => on == Some(false),
            State::Trouble => needs_care(card),
        };
        let gives = self.gives == Gives::All || given.givers.contains(card.plugin.as_str());
        let is_in = self.category.is_none_or(|category| category == Category::of(&card.categories));
        is_in && self.maker.takes(card.official) && self.kind.takes(card.runtime) && stands && gives && (!self.settings || card.settings) && (!self.update || given.updates.contains(card.plugin.as_str()))
    }

    fn count(self) -> usize {
        [self.state != State::All, self.kind != Kind::All, self.gives != Gives::All, self.settings, self.update].into_iter().filter(|set| *set).count()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Sort {
    #[default]
    Name,
    On,
    Care,
}

impl Sort {
    const EVERY: [(Self, &str, Word); 3] = [(Self::Name, "name", Word::SortName), (Self::On, "on", Word::SortOn), (Self::Care, "care", Word::SortCare)];

    fn rank(self, card: &Card, on: Option<bool>) -> bool {
        match self {
            Self::Name => false,
            Self::On => on != Some(true),
            Self::Care => !needs_care(card),
        }
    }
}

const SORTED: &str = "settings-plugin-sort";

fn groups(view: &FreshSettings, lang: Lang, to: &WeakEntity<FreshSettings>) -> Vec<AnyElement> {
    let filter = view.shelf.filter;
    let state = chips("state", Word::FilterState.shared(lang), &STATES, filter.state, lang, to, |this, state, _| this.shelf.narrow(|filter| filter.state = state));
    let kind = chips("kind", Word::FilterKind.shared(lang), &Kind::EVERY, filter.kind, lang, to, |this, kind, _| this.shelf.narrow(|filter| filter.kind = kind));
    let gives = chips("gives", Word::FilterGives.shared(lang), &GIVES, filter.gives, lang, to, |this, gives, _| this.shelf.narrow(|filter| filter.gives = gives));
    vec![
        group("by-state", Word::FilterState.shared(lang), state).into_any_element(),
        group("by-kind", Word::FilterKind.shared(lang), kind).into_any_element(),
        group("by-gives", Word::FilterGives.shared(lang), gives).into_any_element(),
        filter_switch("with-settings", Word::ShownSettings.shared(lang), filter.settings, to, |this, on| this.shelf.narrow(|filter| filter.settings = on)).into_any_element(),
        filter_switch("with-update", Word::ShopHasUpdate.shared(lang), filter.update, to, |this, on| this.shelf.narrow(|filter| filter.update = on)).into_any_element(),
    ]
}

pub(super) struct Shelf {
    search: Entity<Input>,
    query: SharedString,
    filter: Filter,
    sort: Sort,
    view: View,
    group: Group,
    closed: HashSet<&'static str>,
    switching: switch::Switching,
    listing: Listing<Filter, Sort>,
    places: HashMap<String, usize>,
    peeked: Option<String>,
    peeking: bool,
    visible: RefCell<HashMap<String, FocusHandle>>,
    empty_focus: FocusHandle,
    revealed: Option<(usize, Room)>,
    _heard: Subscription,
}

pub(super) fn needs_care(card: &Card) -> bool {
    matches!(crate::card_state::state(card).1, Tone::Warn | Tone::Danger)
}

fn text_of(card: &Card, query: &Query) -> Text {
    let (title, about) = (&card.title, &card.summary);
    let runtime = Word::runtime(card.runtime);
    query.text(&title.zh, &title.en, &[&about.zh, &about.en, &card.plugin, runtime.text(Lang::Zh), runtime.text(Lang::En)])
}

impl Shelf {
    pub(super) fn new(kept: &Preferences, lang: Lang, window: &mut Window, cx: &mut Context<FreshSettings>) -> Self {
        let search = cx.new(|cx| Input::new(looks(Word::SearchPlugins, lang), window, cx));
        let heard = cx.subscribe(&search, |this, _, sent: &InputSent, cx| {
            let (InputSent::Text(text) | InputSent::Entered(text)) = sent;
            if this.shelf.query != *text {
                this.shelf.query = text.clone();
                this.shelf.first();
                cx.notify();
            }
        });
        Self {
            search,
            query: SharedString::default(),
            filter: Filter::default(),
            sort: kept.get(SORTED).ok().flatten().unwrap_or_default(),
            view: kept.get(PLUGIN_VIEW).ok().flatten().unwrap_or_default(),
            group: kept.get(PLUGIN_GROUP).ok().flatten().unwrap_or_default(),
            closed: HashSet::new(),
            switching: switch::Switching::default(),
            listing: Listing::default(),
            places: HashMap::new(),
            peeked: None,
            peeking: false,
            visible: RefCell::default(),
            empty_focus: cx.focus_handle().tab_stop(false),
            revealed: None,
            _heard: heard,
        }
    }

    pub(super) fn speak(&self, lang: Lang, window: &mut Window, cx: &mut App) {
        self.search.update(cx, |search, cx| search.respec(looks(Word::SearchPlugins, lang), window, cx));
    }

    fn narrow(&mut self, change: impl FnOnce(&mut Filter)) {
        change(&mut self.filter);
        self.first();
    }

    fn first(&mut self) {
        self.listing.roll.top();
        self.visible.get_mut().clear();
        self.revealed = None;
        self.switching.selection_changed();
    }

    pub(super) fn return_to(&mut self, plugin: &str, window: &mut Window, cx: &mut App) {
        let handle = self.visible.get_mut().entry(plugin.to_owned()).or_insert_with(|| cx.focus_handle());
        window.focus(handle, cx);
        self.revealed = None;
    }

    fn reveal(&mut self, room: Room, window: &mut Window, cx: &mut App) {
        self.listing.roll.follow(window, cx);
        let last = self.revealed.take();
        let visible = self.visible.get_mut();
        let focused = visible.iter().find(|(_, handle)| handle.is_focused(window) || handle.contains_focused(window, cx));
        let Some((plugin, handle)) = focused else { return };
        if let Some(&at) = self.places.get(plugin) {
            if last != Some((at, room)) && (window.last_input_was_keyboard() || !handle.is_rendered(window)) {
                self.listing.roll.reveal(at);
            }
            self.revealed = Some((at, room));
        } else {
            visible.clear();
            self.search.update(cx, |search, cx| search.focus(window, cx));
        }
    }

    fn splits(&self, width: f32) -> bool {
        self.view == View::Split && width >= views::SPLIT_LEAST
    }

    pub(super) const fn is_peeking(&self) -> bool {
        self.peeking
    }

    pub(super) fn close_peek(&mut self) {
        if self.peeking {
            self.switching.selection_changed();
            self.peeking = false;
        }
    }

    pub(super) fn uninstalled(&mut self, plugin: &str) {
        if self.peeked.as_deref() == Some(plugin) {
            self.peeked = None;
            self.close_peek();
        }
    }

    pub(super) fn show_switched_off(&mut self) {
        self.filter = Filter { state: State::Off, ..Filter::default() };
    }

    pub(super) fn bookmark(&self) -> (Filter, String, (usize, f32)) {
        let (filter, query, line) = self.trail_position();
        (filter, query.to_string(), line)
    }

    pub(super) fn trail_position(&self) -> (Filter, SharedString, (usize, f32)) {
        (self.filter, self.query.clone(), self.listing.roll.place())
    }

    pub(super) fn resume(&mut self, filter: Filter, query: String, window: &mut Window, cx: &mut App) {
        if self.filter != filter || self.query.as_ref() != query.as_str() {
            self.switching.selection_changed();
        }
        self.filter = filter;
        self.query = query.clone().into();
        self.search.update(cx, |search, cx| search.set_text(query, window, cx));
    }

    pub(super) fn restore_line(&mut self, line: (usize, f32)) {
        self.listing.roll.restore(line);
    }

    #[cfg(test)]
    pub(super) fn lines(&self) -> Rc<Vec<Line>> {
        Rc::clone(&self.listing.lines)
    }

    fn clear(&mut self, window: &mut Window, cx: &mut App) {
        self.query = SharedString::default();
        self.first();
        self.search.update(cx, |search, cx| search.set_text("", window, cx));
    }

    pub(super) fn reset(&mut self, window: &mut Window, cx: &mut App) {
        self.filter = Filter::default();
        self.clear(window, cx);
    }
}

impl FreshSettings {
    fn plugin_bar(&self, lang: Lang, cx: &Context<Self>) -> AnyElement {
        let to = cx.weak_entity();
        let sheet = Theme::of(cx);
        let filter = self.shelf.filter;
        let maker = maker_switch(filter.maker, lang, &to, |this, maker, _| this.shelf.narrow(|filter| filter.maker = maker));
        let narrowed = filter_button(filter.count(), lang, &to, |this| this.shelf.narrow(|filter| *filter = Filter { maker: filter.maker, category: filter.category, ..Filter::default() }), groups);
        let options = self.options_button(Word::PluginSettings, lang, cx);
        let switch = view_switch(self.shelf.view, lang, &to, |this, view, cx| {
            this.shelf.view = view;
            this.shelf.first();
            this.keep(PLUGIN_VIEW, view, cx);
        });
        let arranged = self.shelf.group != Group::default() || self.shelf.sort != Sort::default();
        let arrange = arrange_button(arranged, lang, &to, |view, lang, to| {
            let grouped = group_choice(view.shelf.group, lang, to, |this, group, cx| {
                this.shelf.group = group;
                this.shelf.first();
                this.keep(PLUGIN_GROUP, group, cx);
            });
            let sorted = sort_choice(view.shelf.sort, &Sort::EVERY, lang, to, |this, sort, cx| {
                this.shelf.sort = sort;
                this.shelf.first();
                this.keep(SORTED, sort, cx);
            });
            vec![grouped, sorted]
        });
        let tabs = category_tabs(self.shelf.listing.categories.iter().copied(), filter.category, lang, &to, |this, category| this.shelf.narrow(|filter| filter.category = category));
        let actions = vec![arrange.into_any_element(), narrowed.into_any_element(), options.into_any_element()];
        let top = toolbar(self.shelf.search.clone().into_any_element(), maker, actions, self.list_width.now(), &sheet);
        header_bar(self.list_width.measure(cx).into_any_element(), top, second_row(tabs, switch), &sheet)
            .mb(sheet.space(Size::L))
            .into_any_element()
    }

    fn plugin_options(&self, lang: Lang, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let mut children: Vec<_> = self.known.facts.shop.as_ref().map(|shop| self.updates_card(shop, theme, cx)).into_iter().collect();
        children.push(self.links_card(&[
            (crate::pages::PROVIDERS, "arrow-left-right", Word::TabHandlers),
            (super::pages::PLUGIN_KEYS, "keyboard", Word::TabPluginKeys),
            (crate::pages::TROUBLE, "life-buoy", Word::TabTrouble),
        ], lang, cx));
        self.drawer(Word::PluginSettings, lang, children, cx)
    }

    fn no_match(&self, lang: Lang, cx: &Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let clear = Button::new("reset", Word::PluginReset.shared(lang)).on_press(move |window, cx| {
            let _ = this.update(cx, |this, cx| {
                this.shelf.reset(window, cx);
                this.shelf.search.update(cx, |search, cx| search.focus(window, cx));
                cx.notify();
            });
        });
        Empty::new("nothing", EmptyKind::NoMatch, Word::SearchNothing.shared(lang))
            .action(clear)
            .into_any_element()
    }

    fn is_folded(&self, card: &Card) -> bool {
        self.shelf.query.trim().is_empty() && self.shelf.filter == Filter::default() && self.known.facts.head_of(card).is_some()
    }

    fn shown_cards(&self, given: &Given, lang: Lang) -> Vec<usize> {
        let cards = &self.known.facts.cards;
        let is_in = |card: &Card| !self.is_folded(card) && self.shelf.filter.takes(card, given, self.known.saved_on(card));
        let shown: Vec<usize> = (0..cards.len()).filter(|&at| is_in(&cards[at])).collect();
        let query = self.spelling.query(&self.shelf.query);
        let mut shown = narrow(query.as_ref(), shown, |query, &at| text_of(&cards[at], query));
        shown.sort_by_cached_key(|&at| {
            let card = &cards[at];
            (self.shelf.sort.rank(card, self.known.saved_on(card)), self.spelling.order(&said(&card.title, lang), lang), card.plugin.as_str())
        });
        shown
    }

    fn plugin_sections(&self, shown: Vec<usize>, lang: Lang) -> Vec<Section> {
        let all = &self.known.facts.cards;
        match self.shelf.group {
            Group::None => Section::whole(shown),
            Group::Category => Section::by_category(shown, lang, |at| Category::of(&all[at].categories)),
            Group::State => {
                let (mut on, mut off, mut unknown) = (Vec::new(), Vec::new(), Vec::new());
                for at in shown {
                    match self.known.saved_on(&all[at]) {
                        Some(true) => on.push(at),
                        Some(false) => off.push(at),
                        None => unknown.push(at),
                    }
                }
                vec![
                    Section { key: "on", title: Some(say(lang, views::ON)), items: on },
                    Section { key: "off", title: Some(say(lang, views::OFF)), items: off },
                    Section { key: "unknown", title: Some(say(lang, switch::UNKNOWN)), items: unknown },
                ]
            }
        }
    }

    fn arrange_shelf(&mut self, shape: (View, usize), cx: &Context<Self>) {
        let theme = Theme::of(cx);
        let (shelf, lang) = (&self.shelf, theme.lang);
        let asked = Asked {
            stamp: self.known.stamp,
            lang,
            scale: theme.font_scale,
            query: shelf.query.clone(),
            filter: shelf.filter,
            sort: shelf.sort,
            group: shelf.group,
            shape,
            held: HashMap::new(),
            closed: shelf.closed.clone(),
        };
        if shelf.listing.answers(&asked) {
            return;
        }
        let facts = Arc::clone(&self.known.facts);
        let given = Given::read(shelf.filter, &facts);
        let among = Filter { category: None, ..shelf.filter };
        let categories = facts.cards.iter().filter(|card| !self.is_folded(card) && among.takes(card, &given, self.known.saved_on(card))).map(|card| Category::of(&card.categories)).collect();
        let order = self.shown_cards(&given, lang);
        let lines = board(shape, self.plugin_sections(order.clone(), lang), &asked.closed);
        let place = |(at, line): (usize, &Line)| line.items().iter().map(|&card| (facts.cards[card].plugin.clone(), at)).collect::<Vec<_>>();
        self.shelf.places = lines.iter().enumerate().flat_map(place).collect();
        self.shelf.listing.fill(asked, categories, order, lines, cx);
    }

    fn plugin_rows(&mut self, shape: (View, usize), window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.shelf.reveal(self.list_width.room(), window, cx);
        let theme = Theme::of(cx).on_sheet(self.ground);
        let (to, lines) = (cx.entity().downgrade(), Rc::clone(&self.shelf.listing.lines));
        let stamp = self.known.stamp;
        let this = to.clone();
        let fold: FoldSection = Rc::new(move |key: &'static str, cx: &mut App| {
            this.try_update(cx, |this, cx| {
                if !this.shelf.closed.remove(key) {
                    this.shelf.closed.insert(key);
                }
                cx.notify();
            });
        });
        let rows = self.shelf.listing.roll.rows(move |at, _, cx| {
            to.update(cx, |this, cx| {
                if this.known.stamp != stamp || !Rc::ptr_eq(&lines, &this.shelf.listing.lines) {
                    return div().into_any_element();
                }
                lines[at].draw(shape, &theme, &fold, |card| this.shelf_row(card, shape.0, theme.lang, cx))
            }).unwrap_or_else(|_| div().into_any_element())
        });
        div().id("plugins").size_full().child(rows).into_any_element()
    }

    fn shelf_row(&self, at: usize, view: View, lang: Lang, cx: &Context<Self>) -> AnyElement {
        let Some(card) = self.known.facts.cards.get(at) else { return div().into_any_element() };
        let handle = self.shelf.visible.borrow_mut().entry(card.plugin.clone()).or_insert_with(|| cx.focus_handle()).clone();
        let selected = super::pages::plugin_of(&self.at) == Some(card.plugin.as_str());
        Row::new(self, card, lang).draw(&cx.weak_entity(), lang, view, self.list_width.room(), handle, selected).into_any_element()
    }

    pub(super) fn plugin_side(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.loaded || !self.shelf.splits(self.list_width.now()) {
            return None;
        }
        self.arrange_shelf((View::Split, 1), cx);
        let rows = self.plugin_rows((View::Split, 1), window, cx);
        Some(div().flex_none().h_full().min_h_0().w(unit(views::SIDE_WIDE)).pl(unit(SideShell::INSET)).py(unit(super::body::TOP)).child(rows).into_any_element())
    }

    pub(super) fn focus_plugin_list(&self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.loaded {
            return;
        }
        if self.known.facts.cards.is_empty() {
            window.focus(&self.shelf.empty_focus, cx);
        } else {
            self.shelf.search.update(cx, |search, cx| search.focus(window, cx));
        }
    }

    pub(super) fn plugin_list(&mut self, lang: Lang, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if !self.loaded {
            return Empty::new("loading", EmptyKind::Loading, "").rows(6).carded().into_any_element();
        }
        let splits = self.shelf.splits(self.list_width.now());
        let view = if self.shelf.view == View::Split && !splits { View::Compact } else { self.shelf.view };
        let shape = (view, view.columns(self.list_width.now()));
        self.arrange_shelf(shape, cx);
        let returning = self.returning_from_draft();
        let facts = &self.known.facts;
        let empty = if !facts.trouble.is_running && facts.cards.is_empty() {
            let this = cx.entity().downgrade();
            Some(Empty::new("error", EmptyKind::Failed, Word::PluginsNotRunning.shared(lang)).hint(Word::PluginsNotRunningHint.shared(lang))
                .action(Button::new("trouble", Word::TabTrouble.shared(lang)).on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.enter(crate::pages::TROUBLE.into(), window, cx));
                })))
        } else if facts.cards.is_empty() {
            let this = cx.entity().downgrade();
            Some(Empty::new("nothing", EmptyKind::Nothing, Word::PluginsNothing.shared(lang)).hint(Word::PluginsHint.shared(lang))
                .action(Button::new("market", Word::BrowseMarket.shared(lang)).icon("package").on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.enter(crate::pages::MARKET.into(), window, cx));
                })))
        } else {
            None
        };
        let is_bare = empty.is_some();
        if returning && is_bare && self.shelf.search.read(cx).is_focused(window, cx)
            && (self.hidden || window.is_window_active())
        {
            window.focus(&self.shelf.empty_focus, cx);
        }
        let list = if let Some(empty) = empty {
            let focus = self.shelf.empty_focus.clone();
            if focus.is_focused(window) {
                let hidden = self.hidden;
                window.defer(cx, move |window, cx| {
                    if focus.is_focused(window) && focus.is_rendered(window) && (hidden || window.is_window_active()) {
                        window.focus_next(cx);
                    }
                });
            }
            let load = self.load_button(lang, cx).filter(|_| facts.trouble.is_running);
            div().w_full().track_focus(&self.shelf.empty_focus).child(empty)
                .children(load.map(|load| div().w_full().flex().justify_center().child(load)))
                .into_any_element()
        } else if self.shelf.listing.order.is_empty() {
            self.shelf.visible.borrow_mut().clear();
            self.no_match(lang, cx)
        } else {
            let rows = self.plugin_rows(shape, window, cx);
            if splits {
                let pick = Empty::new("pick", EmptyKind::Nothing, say(lang, views::PICK_ONE));
                div().size_full().flex().gap(unit(16.0))
                    .child(div().flex_none().h_full().w(unit(views::SIDE_WIDE - SideShell::INSET)).child(rows))
                    .child(div().flex_1().min_w_0().child(pick))
                    .into_any_element()
            } else {
                rows
            }
        };
        let sheet = Theme::of(cx);
        let latest = self.topic_feedback(&sheet, cx);
        let bottom = if latest.is_some() { sheet.space(Size::S) } else { unit(SideShell::INSET) };
        let body = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .px(unit(SideShell::INSET))
            .pt(unit(super::body::TOP))
            .child(div().size_full().max_w(unit(super::body::FORM_WIDTH)).mx_auto().flex().flex_col()
            .children(self.draft_entries(lang, is_bare, self.shelf.filter.maker, window, cx))
            .children((!is_bare).then(|| self.plugin_bar(lang, cx)))
            .children(self.switch_feedback(None, lang, cx))
            .child(self.plugin_options(lang, &Theme::of(cx), cx))
            .child(self.installed_drawer(&sheet, cx))
            .child(div().flex_1().min_h_0().w_full().pb(bottom).child(list)));
        div().size_full().flex().flex_col().child(body).children(latest.map(super::body::docked)).into_any_element()
    }
}
