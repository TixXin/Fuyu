pub(super) mod bar;
pub(super) mod rows;

use std::{collections::HashSet, rc::Rc};

use app_kit::{
    Draw, Lang, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    empty::{Empty, EmptyKind},
    form::Value,
    icon::Icon,
    input::{Input, InputSent, draw},
    side_shell::SideShell,
    switch_table::{SwitchEvent, SwitchTable, SwitchTableSpec, Way},
    text::Text,
    unit,
};
use app_shell_core::pages::layout::Dock;
use gpui::{
    AnyElement, App, AppContext, Context, Entity, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, SharedString, Styled,
    Role, StatefulInteractiveElement, Subscription, WeakEntity, Window, div,
};

use super::{FreshSettings, before::Before, body::FORM_WIDTH, kept::{Provider, read}, pages, panels::looks, topics::order::BesideStep};
use crate::{
    Source, Word, desktop, island, writes::Write,
    pages::{DESKTOP, GENERAL, LAYOUT, MARKET, TRAY},
    tray,
};

const OUTDENT: f32 = 8.0;

#[derive(Clone, PartialEq)]
enum Position {
    Tray(Vec<String>),
    Widget(bool),
    Page(bool),
    Dock(Dock, bool),
}

impl Position {
    fn matches(&self, source: &dyn Source, id: &str) -> Result<bool, String> {
        Ok(match self {
            Self::Tray(cards) => read(source.tray())?.cards == *cards,
            Self::Widget(on) => desktop::is_on(&read(source.desktop())?, id) == *on,
            Self::Page(on) => island::is_page_on(&read(source.island())?, id) == *on,
            Self::Dock(side, hidden) => {
                let layout = read(source.island())?.layout;
                layout.docks.get(id).copied().unwrap_or_default() == *side && layout.is_hidden(id) == *hidden
            }
        })
    }
}

#[derive(Clone)]
struct Target {
    plugin: String,
    id: String,
    owner: Option<app_kernel::PluginState>,
    before: Position,
    after: Position,
}

impl Target {
    fn installed(&self, source: &dyn Source) -> bool {
        match (&self.owner, source.plugin_states()) {
            (Some(original), Some(states)) => matches!(states.get(&self.plugin), Some(app_kernel::PluginRecord::Installed(now))
                if !now.update_pending && !matches!(now.status, Some(app_kernel::Status::Updating))
                    && now.same_package(original) == Some(true)),
            (None, None) => true,
            _ => false,
        }
    }

    fn run(self, source: &dyn Source, reverting: bool, write: Write) -> Result<Option<std::path::PathBuf>, String> {
        let (old, new) = if reverting { (&self.after, &self.before) } else { (&self.before, &self.after) };
        if old == new || !self.installed(source) || !old.matches(source, &self.id)? {
            return Err("conflict".into());
        }
        let aside = write(source)?;
        if !new.matches(source, &self.id)? || !self.installed(source) {
            return Err("conflict".into());
        }
        Ok(aside)
    }
}

pub(super) struct PlaceStep {
    target: Target,
    field: SharedString,
    before: Before,
}

impl PlaceStep {
    pub(super) fn confirmed(&self) -> bool {
        self.target.owner.is_some()
    }

    pub(super) fn current(&self, view: &FreshSettings, plugin: &str, key: &str) -> bool {
        let target = &self.target;
        let known = &view.known;
        let id = &target.id;
        if target.plugin != plugin || known.facts.owner(id) != plugin || !target.installed(view.source.as_ref()) {
            return false;
        }
        let (offers, same) = match &target.after {
            Position::Tray(cards) => (&known.tray_cards, known.tray.cards == *cards),
            Position::Widget(on) => (&known.facts.widgets, desktop::is_on(&known.desktop, id) == *on),
            Position::Page(on) => (&known.facts.pages, island::is_page_on(&known.island, id) == *on),
            Position::Dock(side, hidden) => {
                let layout = &known.island.layout;
                (&known.facts.pages, layout.docks.get(id).copied().unwrap_or_default() == *side
                    && layout.is_hidden(id) == *hidden && (!key.starts_with("island/wing_page/") || crate::wings::is_on(&known.wings)))
            }
        };
        same && offers.iter().filter(|offer| offer.key == *id).count() == 1
    }
}

pub(super) struct Places {
    table: Entity<SwitchTable>,
    search: Entity<Input>,
    query: SharedString,
    rest: usize,
    visible_bar: HashSet<SharedString>,
    bar_note: Option<SharedString>,
    _heard: Vec<Subscription>,
}

impl Places {
    pub(super) fn new(lang: Lang, window: &mut Window, cx: &mut Context<FreshSettings>) -> Self {
        let table = cx.new(|cx| SwitchTable::new(SwitchTableSpec::default(), cx));
        let search = cx.new(|cx| Input::new(looks(Word::PlacesSearch, lang), window, cx));
        let heard = vec![
            cx.subscribe_in(&search, window, |this, _, sent: &InputSent, window, cx| match sent {
                InputSent::Entered(_) => {
                    this.focus_places(window, cx);
                }
                InputSent::Text(text) => {
                    if let Some(places) = &mut this.places && places.query != *text {
                        places.query = text.clone();
                        this.show_places(cx);
                    }
                }
            }),
            cx.subscribe_in(&table, window, |this, _, event: &SwitchEvent, window, cx| this.placed(event, window, cx)),
        ];
        Self { table, search, query: SharedString::default(), rest: 0, visible_bar: HashSet::new(), bar_note: None, _heard: heard }
    }

    pub(super) fn speak(&self, lang: Lang, window: &mut Window, cx: &mut App) {
        self.search.update(cx, |search, cx| search.respec(looks(Word::PlacesSearch, lang), window, cx));
    }

    fn back(&self, window: &mut Window, cx: &mut App) {
        self.table.update(cx, |table, cx| table.focus_first(window, cx));
    }

    fn clear(&mut self, window: &mut Window, cx: &mut App) {
        self.query = SharedString::default();
        self.search.update(cx, |search, cx| {
            search.set_text("", window, cx);
            search.focus(window, cx);
        });
    }
}

pub(super) fn ways(ids: &[&'static str], lang: Lang) -> Vec<Way> {
    let (tray, small) = if cfg!(target_os = "macos") { (Word::PlacesMenuBar, Word::PlacesMenuBar) } else { (Word::PlacesTray, Word::PlacesTrayShort) };
    ids.iter().map(|&id| {
        let (title, short, icon) = match id {
            rows::BAR => (Word::PlacesBar, Word::PlacesBarShort, "rectangle-horizontal"),
            rows::PAGES => (Word::PlacesPages, Word::PlacesPagesShort, "app-window"),
            rows::WINGS => (Word::TabWings, Word::PlacesWingsShort, "panel-right"),
            rows::WIDGETS => (Word::PlacesWidgets, Word::PlacesWidgetsShort, "layout-grid"),
            _ => (tray, small, "panel-bottom"),
        };
        Way::new(id, title.shared(lang), icon).short(short.shared(lang))
    }).collect()
}

fn go_to(this: &WeakEntity<FreshSettings>, page: &'static str) -> impl Fn(&mut Window, &mut App) + 'static {
    let this = this.clone();
    move |window, cx| {
        let _ = this.update(cx, |this, cx| this.enter(page.into(), window, cx));
    }
}

impl FreshSettings {
    pub(super) fn show_places(&mut self, cx: &mut Context<Self>) {
        let Some(places) = &self.places else { return };
        let lang = Theme::of(cx).lang;
        let query = self.spelling.query(&places.query);
        let mut made = rows::made(&self.known, query.as_ref(), lang, |title| self.spelling.order(title, lang));
        let mut visible_bar = HashSet::new();
        let mut bar_note = None;
        for row in &mut made.rows {
            for switch in row.cells.first_mut().into_iter().flatten() {
                if switch.is_blocked() {
                    bar_note.get_or_insert_with(|| {
                        if switch.blocked == Word::PlaceBarSource.text(lang) || switch.blocked == Word::PlaceBarOffer.text(lang) {
                            format!("{} · {}", switch.blocked, row.id).into()
                        } else {
                            switch.blocked.clone()
                        }
                    });
                }
                self.topics.visibility.bind(switch, self.known.stamp, lang);
                if !switch.is_blocked() {
                    visible_bar.insert(switch.id.clone());
                }
            }
        }
        let spec = SwitchTableSpec {
            name: pages::title(LAYOUT, &self.known.facts.cards, lang, &self.panels.layout),
            head: Word::PlacesPlugin.shared(lang),
            ways: ways(&rows::columns(&self.known), lang),
            rows: made.rows,
            on: Word::PlacesShown.shared(lang),
            off: Word::PlacesHidden.shared(lang),
            none: Word::PlacesNone.shared(lang),
            opens: Word::PlacesOpens.shared(lang),
            empty: Some(self.places_empty(made.all, lang, cx)),
        };
        if let Some(places) = &mut self.places {
            places.rest = made.rest;
            places.visible_bar = visible_bar;
            places.bar_note = bar_note;
            places.table.update(cx, |table, cx| table.respec(spec, cx));
        }
        cx.notify();
    }

    fn places_empty(&self, all: usize, lang: Lang, cx: &Context<Self>) -> Draw {
        let this = cx.entity().downgrade();
        let facts = &self.known.facts;
        if all > 0 {
            return draw(move |_, _| {
                let this = this.clone();
                let clear = Button::new("clear", Word::ClearSearch.shared(lang)).on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        if let Some(places) = &mut this.places {
                            places.clear(window, cx);
                        }
                        this.show_places(cx);
                    });
                });
                Empty::new("nothing", EmptyKind::NoMatch, Word::SearchNothing.shared(lang)).action(clear).into_any_element()
            });
        }
        if !facts.trouble.is_running && facts.cards.is_empty() {
            return draw(move |_, _| Empty::new("failed", EmptyKind::Failed, Word::PluginsNotRunning.shared(lang)).into_any_element());
        }
        let title = if facts.cards.is_empty() { Word::PluginsNothing } else { Word::PlacesNoneToPlace };
        draw(move |_, _| {
            let market = Button::new("market", Word::PlacesToMarket.shared(lang)).icon("package").on_press(go_to(&this, MARKET));
            Empty::new("nothing", EmptyKind::Nothing, title.shared(lang)).hint(Word::PlacesNothingHint.shared(lang)).action(market).into_any_element()
        })
    }

    fn placed(&mut self, event: &SwitchEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            SwitchEvent::Open(plugin) => {
                let offset = self.scroll.offset().y;
                self.enter(pages::plugin_page(plugin).into(), window, cx);
                self.trail.remember_scroll(LAYOUT.into(), offset);
                self.origin = Some(LAYOUT);
                self.panels.point(&self.at, &LAYOUT.into(), cx);
                cx.notify();
            }
            SwitchEvent::Turn { row, way, switch, on } if way == rows::BAR => {
                if self.at == LAYOUT && self.places.as_ref().is_some_and(|places| places.visible_bar.contains(switch)) {
                    self.place_bar(row, switch, *on, window, cx);
                } else {
                    self.show_places(cx);
                }
            }
            SwitchEvent::Turn { way, switch, on, .. } => self.place(way, switch, *on, None, window, cx),
        }
    }

    pub(super) fn seat(
        &mut self, page: &str, side: &str, control: (SharedString, SharedString), window: &mut Window, cx: &mut Context<Self>,
    ) {
        self.dock(page, rows::dock_named(side), Some(control), window, cx);
    }

    fn dock(
        &mut self, page: &str, dock: Dock, control: Option<(SharedString, SharedString)>, window: &mut Window, cx: &mut Context<Self>,
    ) {
        let lang = Theme::of(cx).lang;
        if dock != Dock::Top && rows::is_on_top(&self.known, page)
            && self.known.facts.pages.iter().filter(|one| rows::is_on_top(&self.known, &one.key)).count() <= 1
        {
            self.say_problem(Word::NotSaved, Word::PlacesKeepOne.text(lang), cx);
            self.show_places(cx);
            return;
        }
        let name = self.known.facts.pages.iter().find(|offer| offer.key == page).map_or_else(|| page.to_owned().into(), |offer| offer.name(lang));
        let key: SharedString = format!("island/wing_page/{page}").into();
        let row = match super::topics::docks::Row::read(&self.known, key, name.clone()) {
            Ok(row) => row,
            Err(why) => {
                self.say_problem_of(&name, Word::NotSaved, &why.message(lang), cx);
                self.reload(cx);
                self.show_places(cx);
                return;
            }
        };
        let edit = match row.plan(&self.known, dock) {
            Ok(edit) => edit,
            Err(why) => {
                self.say_problem_of(&name, Word::NotSaved, &why.message(lang), cx);
                self.reload(cx);
                self.show_places(cx);
                return;
            }
        };
        let was_hidden = self.known.island.layout.is_hidden(page);
        let before = Before::Page { hidden: was_hidden, dock: row.before_dock() };
        let unhide = if was_hidden && dock != Dock::Top {
            let (field, value) = island::turned_page(&self.known.island, &self.known.facts, page, true);
            self.known.keep(&field, &value)
        } else {
            None
        };
        let page_id = page.to_owned();
        if let Some((control, name)) = control {
            let original = Position::Dock(row.before_dock(), was_hidden);
            let after = Position::Dock(dock, self.known.island.layout.is_hidden(page));
            let Some(target) = self.place_target(page, original, after) else { return self.reload(cx) };
            let step = PlaceStep { target: target.clone(), field: page_id.into(), before };
            self.begin_beside(control, name.clone(), BesideStep::Place(step), cx);
            let write: Write = Box::new(move |source| {
                let aside = unhide.map(|write| write(source)).transpose()?.flatten();
                row.write(source, &edit, dock).map_err(|why| why.message(lang).to_string())?;
                Ok(aside)
            });
            self.write_place(target, name, write, false, window, cx);
            return;
        }
        if let Some(write) = unhide {
            self.send(write, cx);
        }
        self.changes += 1;
        self.problem = None;
        self.save(
            move |source| row.write(source, &edit, dock),
            move |this, result, _, cx| {
                match result {
                    Ok(snapshot) => {
                        let snapshot = std::sync::Arc::new(snapshot);
                        this.known.island.layout.docks.clone_from(&snapshot.shown.layout.docks);
                        this.known.island.gestures.clone_from(&snapshot.shown.gestures);
                        this.known.gestures = Some(snapshot);
                        this.remember(page_id.into(), name, Some(before), cx);
                    }
                    Err(why) => {
                        let lang = Theme::of(cx).lang;
                        this.say_problem_of(&name, Word::NotSaved, &why.message(lang), cx);
                        this.reload(cx);
                    }
                }
                this.panels.look_again(cx);
                this.show_places(cx);
                cx.notify();
            },
            window,
            cx,
        );
        self.show_places(cx);
        cx.notify();
    }

    pub(super) fn place(
        &mut self, way: &str, key: &str, on: bool, control: Option<(SharedString, SharedString)>, window: &mut Window, cx: &mut Context<Self>,
    ) {
        if let Some((dock, page)) = rows::side_of(key).filter(|_| way == rows::WINGS) {
            return self.dock(page, if on { dock } else { Dock::Top }, control, window, cx);
        }
        if way == rows::PAGES && on && rows::docked(&self.known, key) != Dock::Top {
            return self.dock(key, Dock::Top, control, window, cx);
        }
        if way == rows::PAGES && !on && rows::is_on_top(&self.known, key)
            && self.known.facts.pages.iter().filter(|page| rows::is_on_top(&self.known, &page.key)).count() <= 1
        {
            self.say_problem(Word::NotSaved, Word::PlacesKeepOne.text(Theme::of(cx).lang), cx);
            self.show_places(cx);
            return;
        }
        let (field, value) = match way {
            rows::PAGES => island::turned_page(&self.known.island, &self.known.facts, key, on),
            rows::WIDGETS => (desktop::card_key(key), Value::Flag(on)),
            rows::TRAY => (tray::card_key(key), Value::Flag(on)),
            _ => return,
        };
        let name = [&self.known.facts.bar, &self.known.facts.pages, &self.known.facts.widgets, &self.known.tray_cards].into_iter()
            .flatten().find(|offer| offer.key == key).map_or_else(|| key.to_owned().into(), |offer| offer.name(Theme::of(cx).lang));
        let tabs = (way == rows::PAGES).then(|| island::turned_page(&self.known.island, &self.known.facts, key, !on).1);
        let undo = self.before(&field, tabs);
        if let Some(write) = self.known.keep(&field, &value) {
            if let Some((control, name)) = control {
                let Some(before) = undo else { return self.reload(cx) };
                let (original, after) = match &before {
                    Before::Tray(cards) => (Position::Tray(cards.clone()), Position::Tray(self.known.tray.cards.clone())),
                    Before::Widgets(_) => (Position::Widget(!on), Position::Widget(on)),
                    Before::Value(_) => (Position::Page(!on), Position::Page(on)),
                    _ => return self.reload(cx),
                };
                let Some(target) = self.place_target(key, original, after) else { return self.reload(cx) };
                let step = PlaceStep { target: target.clone(), field, before };
                self.begin_beside(control, name.clone(), BesideStep::Place(step), cx);
                self.write_place(target, name, write, false, window, cx);
                return;
            }
            self.changes += 1;
            self.problem = None;
            self.send(write, cx);
            self.panels.look_again(cx);
            if way == rows::WIDGETS {
                self.reload(cx);
            }
            self.remember(field, name, undo, cx);
        }
        self.show_places(cx);
        cx.notify();
    }

    fn place_target(&self, id: &str, before: Position, after: Position) -> Option<Target> {
        let plugin = pages::plugin_of(&self.at)?;
        if before == after || self.known.facts.owner(id) != plugin { return None; }
        let owner = match self.known.providers.get(plugin) {
            Some(Provider::Installed(owner)) => Some(owner.clone()),
            None if !self.known.switches.available() && self.source.plugin_states().is_none() => None,
            _ => return None,
        };
        Some(Target { plugin: plugin.to_owned(), id: id.to_owned(), owner, before, after })
    }

    pub(super) fn undo_place(&mut self, step: &PlaceStep, title: SharedString, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let field = &step.field;
        let write: Write = match &step.before {
            Before::Value(_) => {
                let Position::Page(on) = step.target.before else { return false };
                let (_, value) = island::turned_page(&self.known.island, &self.known.facts, &step.target.id, on);
                let Some(write) = self.known.keep(field, &value) else { return false };
                write
            }
            Before::Widgets(widgets) => {
                let Some(write) = self.known.put_widgets(field, widgets) else { return false };
                write
            }
            Before::Tray(cards) => super::before::put_tray_back(cards.clone()),
            Before::Page { hidden, dock } => {
                let key = format!("island/wing_page/{field}").into();
                let Ok(row) = super::topics::docks::Row::read(&self.known, key, title.clone()) else { return false };
                let Ok(edit) = row.plan(&self.known, *dock) else { return false };
                let hide = if *hidden != self.known.island.layout.is_hidden(field) {
                    let (key, value) = island::turned_page(&self.known.island, &self.known.facts, field, !hidden);
                    let Some(write) = self.known.keep(&key, &value) else { return false };
                    Some(write)
                } else {
                    None
                };
                let dock = *dock;
                let lang = Theme::of(cx).lang;
                Box::new(move |source| {
                    row.write(source, &edit, dock).map_err(|why| why.message(lang).to_string())?;
                    hide.map(|write| write(source)).transpose().map(Option::flatten)
                })
            }
            _ => return false,
        };
        self.changes += 1;
        self.write_place(step.target.clone(), title, write, true, window, cx);
        true
    }

    fn write_place(
        &mut self, target: Target, title: SharedString, write: Write, reverting: bool, window: &mut Window, cx: &mut Context<Self>,
    ) {
        let serial = self.changes;
        let reload = matches!(target.after, Position::Dock(..) | Position::Widget(_));
        let tray = match if reverting { &target.before } else { &target.after } {
            Position::Tray(cards) => Some(cards.clone()),
            _ => None,
        };
        self.save(move |source| target.run(source, reverting, write), move |this, result, window, cx| {
            if !this.pending_detail(serial) {
                this.reload(cx);
                return;
            }
            this.detail_answer(serial, result.is_ok(), reverting, cx);
            let reload = reload || result.is_err();
            if let Some(cards) = tray && result.is_ok() {
                this.known.tray.cards = cards;
            }
            match result {
                Ok(Some(path)) => this.say_problem_of(&title, Word::SetAside, &path.display().to_string(), cx),
                Ok(None) => {}
                Err(why) => {
                    let what = if reverting { Word::UndoFailed } else { Word::NotSaved };
                    this.say_problem_of(&title, what, &why, cx);
                }
            }
            this.panels.look_again(cx);
            this.show_beside(window, cx);
            if reload { this.reload(cx); }
            cx.notify();
        }, window, cx);
    }

    fn places_notes(&self, theme: &Rc<Theme>, cx: &Context<Self>) -> Vec<AnyElement> {
        let (known, lang) = (&self.known, theme.lang);
        let tray_off = if cfg!(target_os = "macos") { Word::PlacesMenuBarOff } else { Word::PlacesTrayOff };
        let island = !known.facts.bar.is_empty() || !known.facts.pages.is_empty();
        let notes = [
            (known.island_off && island, Word::PlacesIslandOff, GENERAL),
            (!known.desktop.settings.on && !known.facts.widgets.is_empty(), Word::PlacesDeskOff, DESKTOP),
            (!known.tray.visible && !known.tray_cards.is_empty(), tray_off, TRAY),
        ];
        let this = cx.entity().downgrade();
        notes.into_iter().filter(|(shown, ..)| *shown).map(|(_, word, page)| {
            let go = Button::new(SharedString::from(format!("turn-on-{page}")), Word::PlacesTurnOn.shared(lang))
                .style(ButtonStyle::Ghost)
                .size(Size::S)
                .on_press(go_to(&this, page));
            div()
                .flex_none()
                .w_full()
                .min_w_0()
                .flex()
                .items_center()
                .gap(theme.space(Size::S))
                .px(theme.space(Size::M))
                .py(theme.space(Size::Xs))
                .rounded(theme.radius(app_kit::Radius::Medium))
                .bg(theme.wash(Tone::Warn))
                .child(Icon::new("eye-off").size(Size::S).paint(Tone::Warn))
                .child(div().flex_1().min_w_0().child(Text::plain("note", word.shared(lang)).size(Size::S).lines(2)))
                .child(go)
                .into_any_element()
        }).collect()
    }

    pub(super) fn places_page(&self, theme: &Rc<Theme>, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let Some(places) = self.places.as_ref().filter(|_| self.loaded) else {
            return Empty::new("loading", EmptyKind::Loading, "").rows(6).carded().into_any_element();
        };
        let table = places.table.clone();
        let bar_note = places.bar_note.as_ref().map(|reason| {
            let this = cx.weak_entity();
            let reload = Button::new("reload-places-bar", Word::ReadAgain.shared(lang))
                .name(format!("{} · {reason}", Word::ReadAgain.text(lang)))
                .size(Size::S)
                .on_press(move |_, cx| {
                    let _ = this.update(cx, |this, cx| this.reload(cx));
                });
            div().id("places-bar-note").role(Role::Status).aria_label(reason.clone())
                .flex_none().w_full().flex().items_center().gap(theme.space(Size::S))
                .child(div().flex_1().min_w_0().child(Text::plain("reason", reason.clone()).size(Size::S).paint(Tone::Warn).lines(2)))
                .child(reload)
        });
        let search = div()
            .flex_none()
            .w_full()
            .flex()
            .items_center()
            .gap(unit(4.0))
            .child(div().flex_1().min_w_0().child(places.search.clone()))
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "down" && !event.keystroke.modifiers.modified() && table.update(cx, |table, cx| table.focus_first(window, cx)) {
                    cx.stop_propagation();
                }
            });
        let rest = (places.rest > 0 && places.query.is_empty()).then(|| {
            let off = self.known.facts.cards.iter().filter(|card| matches!(card.status, app_kernel::Status::Off { .. })).count();
            let words = if off > 0 { Word::PlacesOff.text(lang).replace("{}", &off.to_string()) } else if places.rest == 1 { Word::PlacesRestOne.text(lang).to_owned() } else { Word::PlacesRest.text(lang).replace("{}", &places.rest.to_string()) };
            let to = cx.weak_entity();
            let open = (off > 0).then(|| Button::new("to-plugins", Word::ToPlugins.shared(lang)).size(Size::S).on_press(move |window, cx| {
                let _ = to.update(cx, |this, cx| {
                    this.enter(pages::PLUGIN_LIST.into(), window, cx);
                    this.shelf.show_switched_off();
                });
            }));
            div().flex_none().pt(theme.space(Size::S)).border_t_1().border_color(theme.colors.line).flex().items_center().gap(theme.space(Size::M))
                .child(div().flex_1().min_w_0().child(Text::plain("rest", words).size(Size::S).paint(Tone::Dim).lines(2)))
                .children(open)
        });
        let column = div()
            .size_full()
            .max_w(unit(FORM_WIDTH)).mx_auto()
            .flex()
            .flex_col()
            .gap(theme.space(Size::M))
            .child(search)
            .children(bar_note)
            .children(self.places_notes(theme, cx))
            .child(div().flex_1().min_h_0().mx(unit(-OUTDENT)).child(places.table.clone()))
            .children(rest)
            .children(self.topic_feedback(theme, cx));
        div()
            .size_full()
            .px(unit(SideShell::INSET))
            .pt(unit(super::body::TOP))
            .pb(theme.space(Size::M))
            .child(column)
            .into_any_element()
    }
}

impl FreshSettings {
    pub fn focus_places(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(places) = &self.places {
            places.back(window, cx);
        }
    }

    pub(super) fn open_places(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.at == LAYOUT && self.places.is_none() {
            self.places = Some(Places::new(Theme::of(cx).lang, window, cx));
        }
    }
}
