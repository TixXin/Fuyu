mod row;

use std::{cell::RefCell, collections::{HashMap, HashSet, hash_map::Entry as Slot}, sync::Arc};

use app_kernel::{Status, supports_runtime};
use fuyu_api::PluginRuntime;
use serde::{Deserialize, Serialize};
use app_kit::{
    Lang, Theme, Tone,
    button::Button,
    empty::{Empty, EmptyKind},
    entry::Entry,
    input::{Input, InputSent},
    side_shell::SideShell,
    unit,
};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, IntoElement, ParentElement, ScrollStrategy, SharedString, Styled,
    Subscription, UniformListScrollHandle, WeakEntity, Window, canvas, div, uniform_list,
};

use super::{FreshSettings, panels::looks, toolbar::{Maker, chips, filter_button, group, switch, toolbar}};
use crate::{Act, Card, Facts, Offer, Word, spec::said, search::hits::Query};
use row::Row;

const BETWEEN: f32 = 2.0;
const MAKERS: [(Maker, &str, Word); 3] = [(Maker::All, "all", Word::ShownAll), (Maker::Official, "official", Word::ShopOfficial), (Maker::Community, "community", Word::ShownCommunity)];
const AROUND: f32 = 4.0;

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
        self.maker.takes(card.official) && self.kind.takes(card.runtime) && stands && gives && (!self.settings || card.settings) && (!self.update || has_update())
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
    pub(super) held: HashSet<String>,
    pub(super) scroll: UniformListScrollHandle,
    visible: RefCell<HashMap<String, FocusHandle>>,
    revealed: Option<(usize, Room)>,
    room: Room,
    _heard: Subscription,
}

fn enabled(card: &Card) -> bool {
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
            held: HashSet::new(),
            scroll: UniformListScrollHandle::new(),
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
        self.scroll = UniformListScrollHandle::new();
        self.visible.get_mut().clear();
        self.revealed = None;
        self.held.clear();
    }

    pub(super) fn return_to(&mut self, plugin: &str, window: &mut Window, cx: &mut App) {
        let handle = self.visible.get_mut().entry(plugin.to_owned()).or_insert_with(|| cx.focus_handle());
        window.focus(handle, cx);
        self.revealed = None;
    }

    fn reveal(&mut self, cards: &[(usize, &Card)], window: &mut Window, cx: &mut App) -> HashMap<String, FocusHandle> {
        let previous = self.visible.take();
        let last = self.revealed.take();
        let focused = previous.iter().find(|(_, handle)| handle.is_focused(window) || handle.contains_focused(window, cx));
        let Some((plugin, handle)) = focused else { return previous };
        if let Some(at) = cards.iter().position(|(_, card)| &card.plugin == plugin) {
            if last != Some((at, self.room)) && (window.last_input_was_keyboard() || !handle.is_rendered(window)) {
                self.scroll.scroll_to_item(at, ScrollStrategy::Center);
            }
            self.revealed = Some((at, self.room));
        } else {
            self.search.update(cx, |search, cx| search.focus(window, cx));
        }
        previous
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

    fn measure(&self, cx: &Context<FreshSettings>) -> impl IntoElement + use<> {
        let (this, room) = (cx.entity().downgrade(), self.room);
        canvas(move |bounds, window, cx| {
            let width = bounds.size.width / window.rem_size() * 16.0;
            let scale = Theme::of(cx).font_scale.max(1.0);
            let next = if width < 360.0 * scale {
                Room::Narrow
            } else if width < 620.0 * scale {
                Room::Medium
            } else {
                Room::Wide
            };
            if room != next {
                cx.defer(move |cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.shelf.room = next;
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
        let narrowed = filter_button(filter.count(), lang, &to, |this| this.shelf.narrow(|filter| *filter = Filter { maker: filter.maker, ..Filter::default() }), groups);
        let options = self.options_button(Word::PluginSettings, lang, cx);
        div()
            .relative()
            .flex_none()
            .w_full()
            .pb(unit(12.0))
            .child(self.shelf.measure(cx))
            .child(toolbar(self.shelf.search.clone().into_any_element(), maker, narrowed, options))
            .into_any_element()
    }

    fn plugin_options(&self, lang: Lang, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let to = cx.weak_entity();
        let sort = chips("sort", Word::SortBy.shared(lang), &Sort::EVERY, self.shelf.sort, lang, &to, |this, sort, cx| {
            this.shelf.sort = sort;
            this.shelf.first();
            this.keep(SORTED, sort, cx);
        });
        let mut children = vec![group("by-sort", Word::SortBy.shared(lang), sort).into_any_element()];
        children.extend(self.known.facts.shop.as_ref().map(|shop| self.updates_card(shop, theme, cx)));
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

    pub(super) fn plugin_list(&mut self, lang: Lang, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if !self.loaded {
            return Empty::new("loading", EmptyKind::Loading, "").rows(6).carded().into_any_element();
        }
        let facts = &self.known.facts;
        let mut cards: Vec<_> = facts.cards.iter().enumerate().collect();
        let empty = if !facts.trouble.is_running && facts.cards.is_empty() {
            let this = cx.entity().downgrade();
            Some(Empty::new("error", EmptyKind::Failed, Word::PluginsNotRunning.shared(lang)).hint(Word::PluginsNotRunningHint.shared(lang))
                .action(Button::new("trouble", Word::TabTrouble.shared(lang)).on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.enter(crate::pages::TROUBLE.into(), window, cx));
                })))
        } else if cards.is_empty() {
            let this = cx.entity().downgrade();
            Some(Empty::new("nothing", EmptyKind::Nothing, Word::PluginsNothing.shared(lang)).hint(Word::PluginsHint.shared(lang))
                .action(Button::new("market", Word::BrowseMarket.shared(lang)).icon("package").on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.enter(crate::pages::MARKET.into(), window, cx));
                })))
        } else {
            None
        };
        let is_bare = empty.is_some();
        let mut initials = self.shelf.initials.borrow_mut();
        let mut query = Query::new(&self.shelf.query, &mut initials, true);
        cards.retain(|(_, card)| (self.shelf.filter.takes(card, facts) || self.shelf.held.contains(&card.plugin)) && query.as_mut().is_none_or(|query| matches(card, query)));
        drop(initials);
        cards.sort_by_cached_key(|(_, card)| (self.shelf.sort.rank(card), self.order_of(&said(&card.title, lang), lang), card.plugin.as_str()));
        let previous = self.shelf.reveal(&cards, window, cx);
        let list = if let Some(empty) = empty {
            empty.into_any_element()
        } else if cards.is_empty() {
            self.no_match(lang, cx)
        } else {
            let rows: Vec<_> = cards.into_iter().map(|(index, _)| index).collect();
            let (count, to, room) = (rows.len(), cx.entity().downgrade(), self.shelf.room);
            let draw = move |range: std::ops::Range<usize>, _: &mut Window, cx: &mut App| {
                to.read_with(cx, |view, cx| {
                    let mut handles = view.shelf.visible.borrow_mut();
                    handles.clear();
                    rows[range].iter().map(|&index| {
                        let card = &view.known.facts.cards[index];
                        let handle = previous.get(&card.plugin).cloned().unwrap_or_else(|| cx.focus_handle());
                        handles.insert(card.plugin.clone(), handle.clone());
                        let row = Row::new(view, card, lang);
                        div().w_full().pb(unit(BETWEEN)).child(row.draw(&to, lang, room, handle))
                    }).collect::<Vec<_>>()
                }).unwrap_or_default()
            };
            let theme = Theme::of(cx).on_sheet(self.ground);
            let tall = (Entry::HEIGHT + BETWEEN) * count as f32 + AROUND * 2.0;
            div().w_full().h(unit(tall)).max_h_full().p(unit(AROUND)).rounded(unit(Entry::ROUND + AROUND)).bg(theme.colors.card).overflow_hidden()
                .child(uniform_list("plugins", count, draw).track_scroll(&self.shelf.scroll).size_full())
                .into_any_element()
        };
        div()
            .size_full()
            .px(unit(SideShell::INSET))
            .pt(unit(super::body::TOP))
            .child(div().size_full().max_w(unit(super::body::FORM_WIDTH)).mx_auto().flex().flex_col()
            .children((!is_bare).then(|| self.plugin_bar(lang, cx)))
            .child(self.plugin_options(lang, &Theme::of(cx), cx))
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
        if matches!(self.at.as_ref(), super::pages::PLUGIN_LIST) {
            self.shelf.held.insert(plugin.clone());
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
