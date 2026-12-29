mod row;
pub(in crate::fresh) mod views;

use std::{cell::RefCell, collections::{HashMap, HashSet, hash_map::Entry as Slot}, rc::Rc, sync::Arc};

use app_kernel::{Status, supports_runtime};
use fuyu_api::PluginRuntime;
use serde::{Deserialize, Serialize};
use app_kit::{
    Lang, Theme, Tone,
    button::Button,
    empty::{Empty, EmptyKind},
    input::{Input, InputSent},
    side_shell::SideShell,
    unit,
};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Subscription, WeakEntity, Window, canvas, div,
};

use super::{FreshSettings, panels::looks, toolbar::{Maker, chips, filter_button, group, switch, toolbar}};
use views::{Category, Group, PLUGIN_GROUP, PLUGIN_VIEW, Section, View, arrange_button, board, category_tabs, group_choice, second_row, say, sort_choice, view_switch};
use crate::{Act, Card, Facts, Offer, Word, spec::said, search::hits::Query};
use row::Row;

const MAKERS: [(Maker, &str, Word); 3] = [(Maker::All, "all", Word::ShownAll), (Maker::Official, "official", Word::ShopOfficial), (Maker::Community, "community", Word::ShownCommunity)];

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
    pub(super) const EVERY: [(Self, &str, Word); 3] = [(Self::All, "all", Word::ShownAll), (Self::Rust, "rust", Word::KindRust), (Self::Node, "node", Word::KindNode)];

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

impl Filter {
    fn takes(self, card: &Card, facts: &Facts) -> bool {
        let offered = |offers: &[Offer]| offers.iter().any(|offer| offer.plugin() == card.plugin);
        let stands = match self.state {
            State::All => true,
            State::On => enabled(card),
            State::Off => matches!(card.status, Status::Off { .. }),
            State::Trouble => needs_care(card),
        };
        let gives = match self.gives {
            Gives::All => true,
            Gives::Page => offered(&facts.pages),
            Gives::Bar => offered(&facts.bar),
            Gives::Widget => offered(&facts.widgets),
            Gives::Key => facts.commands.iter().any(|command| command.plugin == card.plugin),
        };
        let has_update = || facts.shop.iter().flat_map(|shop| &shop.goods).any(|good| good.id == card.plugin && good.can_update);
        let is_in = self.category.is_none_or(|category| category == Category::of(&card.categories));
        is_in && self.maker.takes(card.official) && self.kind.takes(card.runtime) && stands && gives && (!self.settings || card.settings) && (!self.update || has_update())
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
    pub(super) initials: RefCell<HashMap<String, String>>,
    pub(super) search: Entity<Input>,
    pub(super) query: SharedString,
    pub(super) filter: Filter,
    pub(super) sort: Sort,
    pub(super) view: View,
    pub(super) group: Group,
    closed: HashSet<&'static str>,
    pub(super) held: HashMap<String, bool>,
    pub(super) scroll: ScrollHandle,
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

fn matches(card: &Card, query: &mut Query) -> bool {
    let (title, about) = (&card.title, &card.summary);
    let runtime = Word::runtime(card.runtime);
    query.rank(&title.zh, &title.en, &[&about.zh, &about.en, &card.plugin, runtime.text(Lang::Zh), runtime.text(Lang::En)]).is_some()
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
            initials: RefCell::default(),
            search,
            query: SharedString::default(),
            filter: Filter::default(),
            sort: Sort::default(),
            view: View::default(),
            group: Group::default(),
            closed: HashSet::new(),
            held: HashMap::new(),
            scroll: ScrollHandle::new(),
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
        self.scroll = ScrollHandle::new();
        self.visible.get_mut().clear();
        self.revealed = None;
        self.held.clear();
    }

    pub(super) fn return_to(&mut self, plugin: &str, window: &mut Window, cx: &mut App) {
        let handle = self.visible.get_mut().entry(plugin.to_owned()).or_insert_with(|| cx.focus_handle());
        window.focus(handle, cx);
        self.revealed = None;
    }

    fn reveal(&mut self, previous: &HashMap<String, FocusHandle>, places: &HashMap<String, usize>, window: &mut Window, cx: &mut App) {
        let last = self.revealed.take();
        let focused = previous.iter().find(|(_, handle)| handle.is_focused(window) || handle.contains_focused(window, cx));
        let Some((plugin, handle)) = focused else { return };
        if let Some(&at) = places.get(plugin) {
            if last != Some((at, self.room)) && (window.last_input_was_keyboard() || !handle.is_rendered(window)) {
                self.scroll.scroll_to_item(at);
            }
            self.revealed = Some((at, self.room));
        } else {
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
        self.shelf.sounds.borrow_mut().entry(title.to_owned()).or_insert_with(|| crate::search::hits::sound(title)).clone()
    }

    fn plugin_bar(&self, lang: Lang, cx: &Context<Self>) -> AnyElement {
        let to = cx.weak_entity();
        let filter = self.shelf.filter;
        let maker = chips("maker", Word::ShownWhich.shared(lang), &MAKERS, filter.maker, lang, &to, |this, maker, _| this.shelf.narrow(|filter| filter.maker = maker));
        let narrowed = filter_button(filter.count(), lang, &to, |this| this.shelf.narrow(|filter| *filter = Filter { maker: filter.maker, category: filter.category, ..Filter::default() }), groups);
        let options = self.options_button(Word::PluginSettings, lang, cx);
        let switch = view_switch(self.shelf.view, lang, &to, |this, view, cx| {
            this.shelf.view = view;
            this.shelf.first();
            this.keep(PLUGIN_VIEW, view, cx);
        });
        let arrange = arrange_button(lang, &to, |view, lang, to| {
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
        let among = Filter { category: None, ..filter };
        let categories = self.known.facts.cards.iter().filter(|card| among.takes(card, &self.known.facts)).map(|card| Category::of(&card.categories));
        let tabs = category_tabs(categories, filter.category, lang, &to, |this, category| this.shelf.narrow(|filter| filter.category = category));
        let items = vec![maker.into_any_element(), arrange.into_any_element(), narrowed.into_any_element(), options.into_any_element()];
        div()
            .relative()
            .flex_none()
            .w_full()
            .pb(unit(12.0))
            .flex()
            .flex_col()
            .gap(unit(10.0))
            .child(self.shelf.measure(cx))
            .child(toolbar(self.shelf.search.clone().into_any_element(), items))
            .child(second_row(tabs, switch))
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

    fn shown_cards(&self, lang: Lang) -> Vec<usize> {
        let facts = &self.known.facts;
        let mut initials = self.shelf.initials.borrow_mut();
        let mut query = Query::new(&self.shelf.query, &mut initials, true);
        let mut cards: Vec<_> = facts.cards.iter().enumerate().collect();
        cards.retain(|(_, card)| (self.shelf.filter.takes(card, facts) || self.shelf.held.contains_key(&card.plugin)) && query.as_mut().is_none_or(|query| matches(card, query)));
        drop(initials);
        cards.sort_by_cached_key(|(_, card)| (self.shelf.sort.rank(card), self.order_of(&said(&card.title, lang), lang), card.plugin.as_str()));
        cards.into_iter().map(|(index, _)| index).collect()
    }

    fn plugin_sections(&self, cards: Vec<usize>, lang: Lang) -> Vec<Section<usize>> {
        let all = &self.known.facts.cards;
        match self.shelf.group {
            Group::None => Section::whole(cards),
            Group::Category => Section::by_category(cards, lang, |&at| Category::of(&all[at].categories)),
            Group::State => {
                let was_on = |&at: &usize| self.shelf.held.get(&all[at].plugin).copied().unwrap_or_else(|| enabled(&all[at]));
                let (on, off): (Vec<_>, Vec<_>) = cards.into_iter().partition(was_on);
                vec![
                    Section { key: "on", title: Some(say(lang, views::ON)), items: on },
                    Section { key: "off", title: Some(say(lang, views::OFF)), items: off },
                ]
            }
        }
    }

    fn plugin_lines(&mut self, view: View, columns: usize, cards: Vec<usize>, lang: Lang, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let previous = self.shelf.visible.take();
        let sections = self.plugin_sections(cards, lang);
        let theme = Theme::of(cx).on_sheet(self.ground);
        let to = cx.entity().downgrade();
        let fold = {
            let to = to.clone();
            Rc::new(move |key: &'static str, cx: &mut App| {
                let _ = to.update(cx, |this, cx| {
                    if !this.shelf.closed.remove(key) {
                        this.shelf.closed.insert(key);
                    }
                    cx.notify();
                });
            })
        };
        let open = super::pages::plugin_of(&self.at);
        let made = board((view, columns), sections, &self.shelf.closed, &theme, |&at| self.known.facts.cards[at].plugin.clone(), |&at| {
            let card = &self.known.facts.cards[at];
            let handle = previous.get(&card.plugin).cloned().unwrap_or_else(|| cx.focus_handle());
            self.shelf.visible.borrow_mut().insert(card.plugin.clone(), handle.clone());
            let selected = open == Some(card.plugin.as_str());
            Row::new(self, card, lang).draw(&to, lang, view, self.shelf.room, handle, selected).into_any_element()
        }, fold);
        self.shelf.reveal(&previous, &made.places, window, cx);
        made.lines
    }

    fn plugin_scroll(&self, lines: Vec<AnyElement>) -> impl IntoElement + use<> {
        div().id("plugins").size_full().flex().flex_col().overflow_y_scroll().track_scroll(&self.shelf.scroll).children(lines)
    }

    pub(super) fn plugin_side(&mut self, lang: Lang, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.loaded || !self.shelf.splits() {
            return None;
        }
        let cards = self.shown_cards(lang);
        let lines = self.plugin_lines(View::Split, 1, cards, lang, window, cx);
        Some(div().flex_none().h_full().min_h_0().w(unit(views::SIDE_WIDE)).pl(unit(SideShell::INSET)).py(unit(super::body::TOP)).child(self.plugin_scroll(lines)).into_any_element())
    }

    pub(super) fn plugin_list(&mut self, lang: Lang, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if !self.loaded {
            return Empty::new("loading", EmptyKind::Loading, "").rows(6).carded().into_any_element();
        }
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
        let cards = self.shown_cards(lang);
        let list = if let Some(empty) = empty {
            empty.into_any_element()
        } else if cards.is_empty() {
            self.shelf.visible.borrow_mut().clear();
            self.no_match(lang, cx)
        } else {
            let splits = self.shelf.splits();
            let view = match self.shelf.view {
                View::Split if !splits => View::Compact,
                view => view,
            };
            let columns = view.columns(self.shelf.width);
            let lines = self.plugin_lines(view, columns, cards, lang, window, cx);
            if splits {
                let pick = Empty::new("pick", EmptyKind::Nothing, say(lang, views::PICK_ONE));
                div().size_full().flex().gap(unit(16.0))
                    .child(div().flex_none().h_full().w(unit(views::SIDE_WIDE - SideShell::INSET)).child(self.plugin_scroll(lines)))
                    .child(div().flex_1().min_w_0().child(pick))
                    .into_any_element()
            } else {
                self.plugin_scroll(lines).into_any_element()
            }
        };
        div()
            .size_full()
            .px(unit(SideShell::INSET))
            .pt(unit(super::body::TOP))
            .child(div().size_full().max_w(unit(super::body::FORM_WIDTH)).mx_auto().flex().flex_col()
            .children(self.draft_entries(lang, is_bare, cx))
            .children((!is_bare).then(|| self.plugin_bar(lang, cx)))
            .child(self.plugin_options(lang, &Theme::of(cx), cx))
            .child(self.detail_drawer(self.shelf.peeked.as_deref(), self.shelf.peeking, &Theme::of(cx), cx, |this| this.shelf.peeking = false))
            .child(div().flex_1().min_h_0().w_full().pb(unit(SideShell::INSET)).child(list)))
            .into_any_element()
    }

    pub(super) fn turn(&mut self, plugin: String, on: bool, cx: &mut Context<Self>) {
        let Some(card) = self.known.facts.card(&plugin) else { return };
        if !supports_runtime(card.runtime) {
            return;
        }
        let Slot::Vacant(slot) = self.busy.entry(plugin.clone()) else { return };
        slot.insert(on);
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
            let act = if on { Act::TurnOn } else { Act::TurnOff };
            let doing = source.act(&plugin, act);
            let done = cx.background_spawn(doing).await;
            let read = this.update(cx, |this, cx| {
                this.changes += 1;
                if let Err(why) = done {
                    let title = this.known.facts.card(&plugin).map_or_else(|| plugin.clone().into(), |card| said(&card.title, Theme::of(cx).lang));
                    this.say_problem_of(&title, Word::NotDone, &why, cx);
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
