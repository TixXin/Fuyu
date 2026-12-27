mod row;

use std::{cell::RefCell, collections::{HashMap, HashSet, hash_map::Entry as Slot}, sync::Arc};

use app_kernel::{Status, supports_runtime};
use app_kit::{
    Lang, Opt, Radius, Size, Theme, Tone,
    button::Button,
    choice::Choice,
    empty::{Empty, EmptyKind},
    entry::Entry,
    icon::Icon,
    input::{Input, InputSent},
    select::Select,
    side_shell::SideShell,
    stack::{Fill, Stack},
    unit,
};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, IntoElement, ParentElement, ScrollStrategy, SharedString, Styled,
    Subscription, UniformListScrollHandle, Window, canvas, div, prelude::FluentBuilder, uniform_list,
};

use super::{FreshSettings, panels::looks};
use crate::{Act, Card, Word, spec::said, window::hits::Query};
use row::Row;

const BETWEEN: f32 = 2.0;
const AROUND: f32 = 4.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) enum Shown {
    #[default]
    All,
    On,
    Settings,
    Off,
    Trouble,
}

impl Shown {
    const EVERY: [(Self, &str, Word); 5] = [
        (Self::All, "all", Word::ShownAll),
        (Self::On, "on", Word::ShownOn),
        (Self::Off, "off", Word::StateOff),
        (Self::Settings, "settings", Word::ShownSettings),
        (Self::Trouble, "trouble", Word::ShownTrouble),
    ];

    fn takes(self, card: &Card) -> bool {
        match self {
            Self::All => true,
            Self::On => enabled(card),
            Self::Off => matches!(card.status, Status::Off { .. }),
            Self::Settings => card.settings,
            Self::Trouble => needs_care(card),
        }
    }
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
    pub(super) shown: Shown,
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
    matches!(crate::window::plugins::state(card).1, Tone::Warn | Tone::Danger)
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
            shown: Shown::default(),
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
        self.shown = Shown::default();
        self.clear(window, cx);
    }

    fn filter(&self, lang: Lang, troubled: usize, cx: &Context<FreshSettings>) -> AnyElement {
        let options: Vec<_> = Shown::EVERY.iter().filter(|(shown, ..)| *shown != Shown::Trouble || troubled > 0 || self.shown == *shown).map(|(shown, id, word)| {
            if *shown == Shown::Trouble { Opt::new(*id, format!("{} {troubled}", word.text(lang))) } else { Opt::new(*id, word.shared(lang)) }
        }).collect();
        let value = Shown::EVERY.iter().find(|one| one.0 == self.shown).map_or("all", |one| one.1);
        let name = Word::ShownName.shared(lang);
        let this = cx.entity().downgrade();
        let pick = move |id: SharedString, cx: &mut App| {
            let Some(&(shown, _, _)) = Shown::EVERY.iter().find(|one| id == one.1) else { return };
            let _ = this.update(cx, |this, cx| {
                this.shelf.shown = shown;
                this.shelf.first();
                cx.notify();
            });
        };
        if self.room == Room::Wide {
            let choice = Choice::new("shown", name, options).picked([value]).on_pick(move |picks, _, cx| {
                if let Some(id) = picks.into_iter().next() {
                    pick(id, cx);
                }
            });
            return div().flex_none().child(choice).into_any_element();
        }
        let select = Select::new("shown", name, options).value(value).on_pick(move |id, _, cx| pick(id, cx));
        div()
            .flex_none()
            .map(|made| if self.room == Room::Narrow { made.w_full() } else { made.w(unit(154.0)) })
            .child(select)
            .into_any_element()
    }

    fn toolbar(&self, lang: Lang, troubled: usize, cx: &Context<FreshSettings>) -> impl IntoElement + use<> {
        let this = cx.entity().downgrade();
        let clear = (!self.query.is_empty()).then(|| {
            Button::icon_only("clear", "x", Word::ClearSearch.shared(lang)).on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.shelf.clear(window, cx);
                    this.shelf.search.update(cx, |search, cx| search.focus(window, cx));
                    cx.notify();
                });
            })
        });
        let (this, room) = (cx.entity().downgrade(), self.room);
        let measure = canvas(move |bounds, window, cx| {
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
        }, |_, (), _, _| {}).absolute().size_full();
        let narrow = self.room == Room::Narrow;
        let search = div()
            .flex()
            .items_center()
            .gap(unit(4.0))
            .map(|made| if narrow { made.w_full() } else { made.flex_1().min_w_0() })
            .child(div().flex_1().min_w_0().child(self.search.clone()))
            .children(clear);
        div()
            .relative()
            .flex_none()
            .w_full()
            .pb(unit(12.0))
            .flex()
            .items_center()
            .gap(unit(if narrow { 8.0 } else { 12.0 }))
            .when(narrow, |made| made.flex_col())
            .child(measure)
            .child(search)
            .child(self.filter(lang, troubled, cx))
    }
}

impl FreshSettings {
    pub(super) fn order_of(&self, title: &str, lang: Lang) -> String {
        if lang != Lang::Zh {
            return title.to_lowercase();
        }
        self.shelf.sounds.borrow_mut().entry(title.to_owned()).or_insert_with(|| crate::window::hits::sound(title)).clone()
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

    pub(super) fn plugin_list(&mut self, official: bool, lang: Lang, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if !self.loaded {
            return Empty::new("loading", EmptyKind::Loading, "").rows(6).into_any_element();
        }
        let facts = &self.known.facts;
        let mut cards: Vec<_> = facts.cards.iter().enumerate().filter(|(_, card)| card.official == official).collect();
        let empty = if !facts.trouble.is_running && facts.cards.is_empty() {
            let this = cx.entity().downgrade();
            Some(Empty::new("error", EmptyKind::Failed, Word::PluginsNotRunning.shared(lang)).hint(Word::PluginsNotRunningHint.shared(lang))
                .action(Button::new("trouble", Word::TabTrouble.shared(lang)).on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.enter(crate::pages::TROUBLE.into(), window, cx));
                })))
        } else if cards.is_empty() {
            let title = if facts.cards.is_empty() {
                Word::PluginsNothing
            } else if official {
                Word::NoCorePlugins
            } else {
                Word::NoOtherPlugins
            };
            Some(Empty::new("nothing", EmptyKind::Nothing, title.shared(lang)).hint(Word::PluginsHint.shared(lang)))
        } else {
            None
        };
        let is_bare = empty.is_some();
        let troubled = cards.iter().filter(|(_, card)| needs_care(card)).count();
        let mut initials = self.shelf.initials.borrow_mut();
        let mut query = Query::new(&self.shelf.query, &mut initials, true);
        cards.retain(|(_, card)| (self.shelf.shown.takes(card) || self.shelf.held.contains(&card.plugin)) && query.as_mut().is_none_or(|query| matches(card, query)));
        drop(initials);
        cards.sort_by_cached_key(|(_, card)| (self.order_of(&said(&card.title, lang), lang), card.plugin.as_str()));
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
            div().w_full().h(unit(tall)).max_h_full().p(unit(AROUND)).rounded(theme.radius(Radius::Large)).bg(theme.colors.card).overflow_hidden()
                .child(uniform_list("plugins", count, draw).track_scroll(&self.shelf.scroll).size_full())
                .into_any_element()
        };
        div()
            .size_full()
            .px(unit(SideShell::INSET))
            .pt(unit(super::body::TOP))
            .child(div().size_full().max_w(unit(super::body::FORM_WIDTH)).mx_auto().flex().flex_col()
            .children((!is_bare).then(|| self.shelf.toolbar(lang, troubled, cx)))
            .children((facts.trouble.is_running && self.shelf.query.is_empty()).then(|| self.market_row(official, lang, cx)))
            .child(div().flex_1().min_h_0().w_full().pb(unit(SideShell::INSET)).child(list)))
            .into_any_element()
    }

    fn market_row(&self, official: bool, lang: Lang, cx: &Context<Self>) -> AnyElement {
        let updates = self.known.facts.shop.as_ref().map_or(0, |shop| shop.goods.iter().filter(|good| good.can_update && good.installed.is_some() && good.official == official).count());
        let this = cx.entity().downgrade();
        let mut entry = Entry::new("market", Word::TabMarket.shared(lang))
            .icon("package")
            .note(Word::MarketHelp.shared(lang))
            .after(Icon::new("chevron-right").size(Size::S).paint(Tone::Dim))
            .on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.enter(crate::pages::MARKET.into(), window, cx);
                    if official {
                        this.origin = Some(super::pages::CORE);
                    }
                });
            });
        if updates > 0 {
            entry = entry.badge(Word::MarketUpdates.text(lang).replace("{}", &updates.to_string()), Tone::Accent);
        }
        div().flex_none().pb(unit(10.0)).child(Stack::new("to-market").fill(Fill::Card).child(entry)).into_any_element()
    }

    pub(super) fn turn(&mut self, plugin: String, on: bool, cx: &mut Context<Self>) {
        let Some(card) = self.known.facts.card(&plugin) else { return };
        if !supports_runtime(card.runtime) {
            return;
        }
        let Slot::Vacant(slot) = self.busy.entry(plugin.clone()) else { return };
        slot.insert(on);
        if matches!(self.at.as_ref(), super::pages::CORE | super::pages::OTHER) {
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
