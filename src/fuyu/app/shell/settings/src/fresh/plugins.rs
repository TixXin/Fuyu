pub(in crate::fresh) mod listing;
mod row;
pub(in crate::fresh) mod views;

use std::{cell::RefCell, collections::{HashMap, HashSet}, rc::Rc, sync::Arc};

use app_kernel::{Status, SwitchAction, SwitchError, SwitchOutcome, SwitchStart, supports_runtime};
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
    Styled, Subscription, WeakEntity, Window, canvas, div,
};

use super::{FreshSettings, panels::looks, toolbar::{Maker, chips, filter_button, group, header_bar, maker_switch, switch, toolbar}};
use listing::{Asked, Listing};
use views::{Category, FoldSection, Group, Line, PLUGIN_GROUP, PLUGIN_VIEW, Section, View, arrange_button, board, category_tabs, group_choice, second_row, say, sort_choice, view_switch};
use crate::{Act, Card, Facts, Offer, Word, spec::said, search::{hits::cached, text::{Query, Spells, Text, narrow, sound}}};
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
    fn takes(self, card: &Card, given: &Given) -> bool {
        let stands = match self.state {
            State::All => true,
            State::On => enabled(card),
            State::Off => matches!(card.status, Status::Off { .. }),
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

    fn rank(self, card: &Card) -> bool {
        match self {
            Self::Name => false,
            Self::On => !enabled(card),
            Self::Care => !needs_care(card),
        }
    }
}

pub(super) const SORTED: &str = "settings-plugin-sort";

fn groups(view: &FreshSettings, lang: Lang, to: &WeakEntity<FreshSettings>) -> Vec<AnyElement> {
    let filter = view.shelf.filter;
    let state = chips("state", Word::FilterState.shared(lang), &STATES, filter.state, lang, to, |this, state, _| this.shelf.narrow(|filter| filter.state = state));
    let kind = chips("kind", Word::FilterKind.shared(lang), &Kind::EVERY, filter.kind, lang, to, |this, kind, _| this.shelf.narrow(|filter| filter.kind = kind));
    let gives = chips("gives", Word::FilterGives.shared(lang), &GIVES, filter.gives, lang, to, |this, gives, _| this.shelf.narrow(|filter| filter.gives = gives));
    vec![
        group("by-state", Word::FilterState.shared(lang), state).into_any_element(),
        group("by-kind", Word::FilterKind.shared(lang), kind).into_any_element(),
        group("by-gives", Word::FilterGives.shared(lang), gives).into_any_element(),
        switch("with-settings", Word::ShownSettings.shared(lang), filter.settings, to, |this, on| this.shelf.narrow(|filter| filter.settings = on)).into_any_element(),
        switch("with-update", Word::ShopHasUpdate.shared(lang), filter.update, to, |this, on| this.shelf.narrow(|filter| filter.update = on)).into_any_element(),
    ]
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Room {
    Narrow,
    Medium,
    Wide,
}

pub(super) struct Shelf {
    sounds: RefCell<HashMap<String, String>>,
    pub(super) spells: Spells,
    pub(super) search: Entity<Input>,
    pub(super) query: SharedString,
    pub(super) filter: Filter,
    pub(super) sort: Sort,
    pub(super) view: View,
    pub(super) group: Group,
    closed: HashSet<&'static str>,
    pub(super) held: HashMap<String, bool>,
    pub(super) listing: Listing<Filter, Sort>,
    places: HashMap<String, usize>,
    pub(super) width: f32,
    pub(super) peeked: Option<String>,
    pub(super) peeking: bool,
    visible: RefCell<HashMap<String, FocusHandle>>,
    revealed: Option<(usize, Room)>,
    room: Room,
    _heard: Subscription,
}

pub(super) fn enabled(card: &Card) -> bool {
    supports_runtime(card.runtime) && !matches!(card.status, Status::Off { .. })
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
    pub(super) fn new(lang: Lang, window: &mut Window, cx: &mut Context<FreshSettings>) -> Self {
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
            sounds: RefCell::default(),
            spells: Spells::default(),
            search,
            query: SharedString::default(),
            filter: Filter::default(),
            sort: Sort::default(),
            view: View::default(),
            group: Group::default(),
            closed: HashSet::new(),
            held: HashMap::new(),
            listing: Listing::default(),
            places: HashMap::new(),
            width: 0.0,
            peeked: None,
            peeking: false,
            visible: RefCell::default(),
            revealed: None,
            room: Room::Narrow,
            _heard: heard,
        }
    }

    pub(super) fn speak(&self, lang: Lang, window: &mut Window, cx: &mut App) {
        self.search.update(cx, |search, cx| search.respec(looks(Word::SearchPlugins, lang), window, cx));
    }

    pub(super) fn narrow(&mut self, change: impl FnOnce(&mut Filter)) {
        change(&mut self.filter);
        self.first();
    }

    fn first(&mut self) {
        self.listing.roll.top();
        self.visible.get_mut().clear();
        self.revealed = None;
        self.held.clear();
    }

    pub(super) fn return_to(&mut self, plugin: &str, window: &mut Window, cx: &mut App) {
        let handle = self.visible.get_mut().entry(plugin.to_owned()).or_insert_with(|| cx.focus_handle());
        window.focus(handle, cx);
        self.revealed = None;
    }

    fn reveal(&mut self, window: &mut Window, cx: &mut App) {
        self.listing.roll.follow(window, cx);
        let last = self.revealed.take();
        let visible = self.visible.get_mut();
        let focused = visible.iter().find(|(_, handle)| handle.is_focused(window) || handle.contains_focused(window, cx));
        let Some((plugin, handle)) = focused else { return };
        if let Some(&at) = self.places.get(plugin) {
            if last != Some((at, self.room)) && (window.last_input_was_keyboard() || !handle.is_rendered(window)) {
                self.listing.roll.reveal(at);
            }
            self.revealed = Some((at, self.room));
        } else {
            visible.clear();
            self.search.update(cx, |search, cx| search.focus(window, cx));
        }
    }

    pub(super) fn splits(&self) -> bool {
        self.view == View::Split && self.width >= views::SPLIT_LEAST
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

    pub(super) fn measure(&self, cx: &Context<FreshSettings>) -> impl IntoElement + use<> {
        let (this, room, known) = (cx.entity().downgrade(), self.room, self.width);
        canvas(move |bounds, window, cx| {
            let scale = Theme::of(cx).font_scale.max(1.0);
            let width = (bounds.size.width / window.rem_size() * 16.0 / scale).round();
            let next = if width < 360.0 {
                Room::Narrow
            } else if width < 620.0 {
                Room::Medium
            } else {
                Room::Wide
            };
            if room != next || (width - known).abs() >= 4.0 {
                cx.defer(move |cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.shelf.room = next;
                        this.shelf.width = width;
                        cx.notify();
                    });
                });
            }
        }, |_, (), _, _| {}).absolute().size_full()
    }
}

impl FreshSettings {
    pub(super) fn order_of(&self, title: &str, lang: Lang) -> String {
        if lang != Lang::Zh {
            return title.to_lowercase();
        }
        let mut sounds = self.shelf.sounds.borrow_mut();
        cached(&mut sounds, title, || sound(title)).to_owned()
    }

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
        let top = toolbar(self.shelf.search.clone().into_any_element(), maker, actions, self.shelf.width, &sheet);
        header_bar(self.shelf.measure(cx).into_any_element(), top, second_row(tabs, switch), &sheet)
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

    fn shown_cards(&self, given: &Given, lang: Lang) -> Vec<usize> {
        let cards = &self.known.facts.cards;
        let is_in = |card: &Card| self.shelf.filter.takes(card, given) || self.shelf.held.contains_key(&card.plugin);
        let shown: Vec<usize> = (0..cards.len()).filter(|&at| is_in(&cards[at])).collect();
        let query = Query::new(&self.shelf.query, &self.shelf.spells);
        let mut shown = narrow(query.as_ref(), shown, |query, &at| text_of(&cards[at], query));
        shown.sort_by_cached_key(|&at| {
            let card = &cards[at];
            (self.shelf.sort.rank(card), self.order_of(&said(&card.title, lang), lang), card.plugin.as_str())
        });
        shown
    }

    fn plugin_sections(&self, shown: Vec<usize>, lang: Lang) -> Vec<Section> {
        let all = &self.known.facts.cards;
        match self.shelf.group {
            Group::None => Section::whole(shown),
            Group::Category => Section::by_category(shown, lang, |at| Category::of(&all[at].categories)),
            Group::State => {
                let was_on = |&at: &usize| self.shelf.held.get(&all[at].plugin).copied().unwrap_or_else(|| enabled(&all[at]));
                let (on, off): (Vec<_>, Vec<_>) = shown.into_iter().partition(was_on);
                vec![
                    Section { key: "on", title: Some(say(lang, views::ON)), items: on },
                    Section { key: "off", title: Some(say(lang, views::OFF)), items: off },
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
            held: shelf.held.clone(),
            closed: shelf.closed.clone(),
        };
        if shelf.listing.answers(&asked) {
            return;
        }
        let facts = Arc::clone(&self.known.facts);
        let given = Given::read(shelf.filter, &facts);
        let among = Filter { category: None, ..shelf.filter };
        let categories = facts.cards.iter().filter(|card| among.takes(card, &given)).map(|card| Category::of(&card.categories)).collect();
        let order = self.shown_cards(&given, lang);
        let lines = board(shape, self.plugin_sections(order.clone(), lang), &asked.closed);
        let place = |(at, line): (usize, &Line)| line.items().iter().map(|&card| (facts.cards[card].plugin.clone(), at)).collect::<Vec<_>>();
        self.shelf.places = lines.iter().enumerate().flat_map(place).collect();
        self.shelf.listing.fill(asked, categories, order, lines, cx);
    }

    fn plugin_rows(&mut self, shape: (View, usize), window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.shelf.reveal(window, cx);
        let theme = Theme::of(cx).on_sheet(self.ground);
        let (to, lines) = (cx.entity().downgrade(), Rc::clone(&self.shelf.listing.lines));
        let this = to.clone();
        let fold: FoldSection = Rc::new(move |key: &'static str, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                if !this.shelf.closed.remove(key) {
                    this.shelf.closed.insert(key);
                }
                cx.notify();
            });
        });
        let rows = self.shelf.listing.roll.rows(move |at, _, cx| {
            to.update(cx, |this, cx| lines[at].draw(shape, &theme, &fold, |card| this.shelf_row(card, shape.0, theme.lang, cx))).unwrap_or_else(|_| div().into_any_element())
        });
        div().id("plugins").size_full().child(rows).into_any_element()
    }

    fn shelf_row(&self, at: usize, view: View, lang: Lang, cx: &Context<Self>) -> AnyElement {
        let Some(card) = self.known.facts.cards.get(at) else { return div().into_any_element() };
        let handle = self.shelf.visible.borrow_mut().entry(card.plugin.clone()).or_insert_with(|| cx.focus_handle()).clone();
        let selected = super::pages::plugin_of(&self.at) == Some(card.plugin.as_str());
        Row::new(self, card, lang).draw(&cx.weak_entity(), lang, view, self.shelf.room, handle, selected).into_any_element()
    }

    pub(super) fn plugin_side(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.loaded || !self.shelf.splits() {
            return None;
        }
        self.arrange_shelf((View::Split, 1), cx);
        let rows = self.plugin_rows((View::Split, 1), window, cx);
        Some(div().flex_none().h_full().min_h_0().w(unit(views::SIDE_WIDE)).pl(unit(SideShell::INSET)).py(unit(super::body::TOP)).child(rows).into_any_element())
    }

    pub(super) fn plugin_list(&mut self, lang: Lang, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if !self.loaded {
            return Empty::new("loading", EmptyKind::Loading, "").rows(6).carded().into_any_element();
        }
        let splits = self.shelf.splits();
        let view = if self.shelf.view == View::Split && !splits { View::Compact } else { self.shelf.view };
        let shape = (view, view.columns(self.shelf.width));
        self.arrange_shelf(shape, cx);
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
        let list = if let Some(empty) = empty {
            empty.into_any_element()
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
            .children(self.draft_entries(lang, is_bare, cx))
            .children((!is_bare).then(|| self.plugin_bar(lang, cx)))
            .child(self.plugin_options(lang, &Theme::of(cx), cx))
            .child(self.detail_drawer(self.shelf.peeked.as_deref(), self.shelf.peeking, &Theme::of(cx), cx, |this| this.shelf.peeking = false))
            .child(div().flex_1().min_h_0().w_full().pb(bottom).child(list)));
        div().size_full().flex().flex_col().child(body).children(latest.map(super::body::docked)).into_any_element()
    }

    pub(super) fn turn(&mut self, plugin: String, on: bool, cx: &mut Context<Self>) {
        self.apply_switch(plugin, on, false, cx);
    }

    pub(super) fn retry_plugin(&mut self, plugin: String, cx: &mut Context<Self>) {
        self.apply_switch(plugin, true, true, cx);
    }

    fn apply_switch(&mut self, plugin: String, on: bool, retry: bool, cx: &mut Context<Self>) {
        let Some(card) = self.known.facts.card(&plugin) else { return };
        if !supports_runtime(card.runtime) || self.busy.contains_key(&plugin) {
            return;
        }
        let lang = Theme::of(cx).lang;
        let expected = if self.known.switches.available() {
            match self.known.switches.for_card(card) {
                Ok(snapshot) => Some(snapshot.clone()),
                Err(why) => {
                    let title = said(&card.title, lang);
                    self.say_problem_of(&title, Word::NotDone, &switch_error_text(why, lang), cx);
                    self.reload(cx);
                    return;
                }
            }
        } else {
            None
        };
        let action = if retry || (on && expected.as_ref().is_some_and(app_kernel::SwitchSnapshot::can_retry)) {
            SwitchAction::Retry
        } else if on {
            SwitchAction::Enable
        } else {
            SwitchAction::Disable
        };
        self.busy.insert(plugin.clone(), on);
        if matches!(self.at.as_ref(), super::pages::PLUGIN_LIST) || self.shelf.splits() {
            self.shelf.held.entry(plugin.clone()).or_insert(!on);
        }
        if super::pages::plugin_of(&self.at) == Some(plugin.as_str()) {
            self.forget_topic();
        }
        self.problem = None;
        cx.notify();
        let source = Arc::clone(&self.source);
        cx.spawn(async move |this, cx| {
            let id = plugin.clone();
            let done = cx.background_spawn(async move {
                match expected {
                    Some(snapshot) => SwitchDone::Safe(source.apply_plugin_switch(&snapshot, action).await),
                    None => SwitchDone::Legacy(source.act(&id, if on { Act::TurnOn } else { Act::TurnOff }).await),
                }
            }).await;
            let read = this.update(cx, |this, cx| {
                this.changes += 1;
                let lang = Theme::of(cx).lang;
                let title = this.known.facts.card(&plugin).map_or_else(|| plugin.clone().into(), |card| said(&card.title, lang));
                match done {
                    SwitchDone::Safe(Ok(outcome)) => {
                        if let Some(warning) = switch_outcome_warning(outcome, lang) {
                            this.say_problem_of(&title, Word::NotDone, &warning, cx);
                        }
                    }
                    SwitchDone::Safe(Err(why)) => {
                        this.say_problem_of(&title, Word::NotDone, &switch_error_text(why, lang), cx);
                    }
                    SwitchDone::Legacy(Ok(())) => {}
                    SwitchDone::Legacy(Err(why)) => {
                        this.say_problem_of(&title, Word::NotDone, &why, cx);
                    }
                }
                this.read(cx)
            });
            if let Ok(read) = read {
                read.await;
            }
            let _ = this.update(cx, |this, cx| {
                this.busy.remove(&plugin);
                cx.notify();
            });
        })
        .detach();
    }
}

enum SwitchDone {
    Safe(Result<SwitchOutcome, SwitchError>),
    Legacy(Result<(), String>),
}

fn switch_error_text(error: SwitchError, lang: Lang) -> SharedString {
    say(lang, match error {
        SwitchError::NotInstalled => ("插件已不在本机，已刷新列表", "This plugin is no longer installed"),
        SwitchError::Conflict => ("插件状态刚变过，请刷新后再试", "This plugin just changed. Refresh and try again"),
        SwitchError::Unavailable => ("现在无法切换这个插件", "This plugin cannot be switched right now"),
        SwitchError::Busy => ("这个插件正在处理中，请稍候", "This plugin is busy. Please wait"),
        SwitchError::Revoked => ("这个插件已被撤下，无法开启", "This plugin has been withdrawn and cannot be enabled"),
        SwitchError::Paused => ("故障排查正在暂停这个插件，请先结束排查", "This plugin is paused by troubleshooting"),
        SwitchError::UserDisabled => ("这个插件已被手动关闭，请先开启", "This plugin is turned off. Enable it first"),
        SwitchError::ReadFailed => ("读取插件信息失败，请检查文件后重试", "Could not read plugin files. Try again"),
        SwitchError::ReleaseFailed => ("停止旧运行状态失败，请稍后重试", "Could not release the previous plugin state"),
        SwitchError::SaveFailed => ("保存插件开关状态失败", "Could not save the plugin switch state"),
        SwitchError::Interrupted => ("操作已中断，请重试", "The operation was interrupted. Try again"),
    })
}

fn switch_outcome_warning(outcome: SwitchOutcome, lang: Lang) -> Option<SharedString> {
    match outcome {
        SwitchOutcome::DisabledCleanupFailed => Some(say(lang, ("已停用，但部分运行资源未正常清理", "Disabled, though some resources did not clean up cleanly"))),
        SwitchOutcome::Enabled { start: SwitchStart::Unavailable, .. } => Some(say(lang, ("已开启，但插件运行通道当前不可用", "Enabled, though the plugin runtime channel is unavailable"))),
        SwitchOutcome::Unchanged | SwitchOutcome::Enabled { .. } | SwitchOutcome::Disabled => None,
    }
}
