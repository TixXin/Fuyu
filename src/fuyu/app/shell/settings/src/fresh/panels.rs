mod plugin_restore;
mod restore_scope;

use std::collections::HashSet;

use app_kit::{
    Arrive, Lang, Radius, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    capsule::Capsule,
    empty::{Empty, EmptyKind},
    icon::Icon,
    input::{EditorFocus, Input, InputSent, InputSpec, SendWhen, draw, editor_focus},
    side_nav::{NavItem, NavPicked, NavRail, NavSection, NavState, SideNav},
    side_shell::Sides,
    text::{Span, Text},
    unit,
};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Render, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Subscription, WeakEntity, Window, div, prelude::FluentBuilder, transparent_black,
};

use super::{FreshSettings, before::{Again, Before}, known::Known, marks, pages, topics::{docks, gestures}};
use crate::{Facts, Word};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) enum Panel {
    Menu,
    Search,
    Changed,
}

impl Panel {
    const ALL: [(Self, &str, Word, &str); 3] = [
        (Self::Menu, "menu", Word::PanelMenu, "menu"),
        (Self::Search, "search", Word::PanelSearch, "search"),
        (Self::Changed, "changed", Word::PanelChanged, "pencil-line"),
    ];

    const fn id(self) -> &'static str {
        Self::ALL[self as usize].1
    }

    fn find(id: &str) -> Option<Self> {
        let mut all = Self::ALL.into_iter();
        all.find(|panel| panel.1 == id).map(|panel| panel.0)
    }
}

pub(super) struct Panels {
    pub(super) panel: Panel,
    pub(super) layout: super::SettingsLayout,
    menu: Entity<NavState>,
    pub(super) search: Entity<Input>,
    pub(super) query: SharedString,
    index: pages::Index,
    found: Entity<Results>,
    changed: Entity<NavState>,
    changes: Vec<NavSection>,
    has_page_only: bool,
    docks: docks::Rows,
    marks: marks::Marks,
    after_read: Option<Jump>,
    restore: plugin_restore::Restore,
    restore_focus: FocusHandle,
    bound_tail: Option<restore_scope::BoundTail>,
    pub(super) undo_keys: &'static str,
    pub(super) back: WeakEntity<FreshSettings>,
    pub(super) lang: Lang,
    arrive: Arrive,
    _heard: [Subscription; 4],
}

struct Jump {
    id: SharedString,
    panel: Panel,
    request: u64,
    changes: u64,
}

pub(super) fn looks(word: Word, lang: Lang) -> InputSpec {
    InputSpec {
        name: word.shared(lang),
        placeholder: word.shared(lang),
        send: SendWhen::Every,
        max_chars: 100,
        wipes: true,
        before: Some(draw(|_, _| Icon::new("search").size(Size::S).paint(Tone::Dim).into_any_element())),
        ..InputSpec::default()
    }
}

impl Panels {
    pub(super) fn new(window: &mut Window, cx: &mut Context<FreshSettings>) -> Self {
        let lang = Theme::of(cx).lang;
        let menu = cx.new(|cx| NavState::new(pages::HOME, cx));
        let found = cx.new(Results::new);
        let changed = cx.new(|cx| NavState::new("", cx));
        let search = cx.new(|cx| Input::new(looks(Word::Search, lang), window, cx));
        let heard = [
            cx.subscribe_in(&menu, window, |this, _, NavPicked(page): &NavPicked, window, cx| {
                if !window.last_input_was_keyboard() {
                    this.land(window, cx);
                }
                this.go(page.clone(), window, cx);
            }),
            cx.subscribe_in(&found, window, |this, _, NavPicked(id): &NavPicked, window, cx| {
                this.follow(Panel::Search, id, window, cx);
            }),
            cx.subscribe_in(&changed, window, |this, _, NavPicked(id): &NavPicked, window, cx| {
                this.follow(Panel::Changed, id, window, cx);
            }),
            cx.subscribe_in(&search, window, |this, _, sent: &InputSent, window, cx| {
                let (InputSent::Text(text) | InputSent::Entered(text)) = sent;
                if this.panels.query != *text {
                    this.panels.query = text.clone();
                    this.panels.find(&this.known, true, cx);
                }
                if matches!(sent, InputSent::Entered(_)) && this.panels.found.update(cx, |results, cx| results.first(cx)) {
                    this.land(window, cx);
                }
            }),
        ];
        Self {
            panel: Panel::Menu,
            layout: super::SettingsLayout::default(),
            menu,
            search,
            query: SharedString::default(),
            index: pages::Index::default(),
            found,
            changed,
            changes: Vec::new(),
            has_page_only: false,
            docks: docks::Rows::default(),
            marks: Vec::new(),
            after_read: None,
            restore: plugin_restore::Restore::default(),
            restore_focus: cx.focus_handle(),
            bound_tail: None,
            undo_keys: "",
            back: cx.weak_entity(),
            lang,
            arrive: Arrive::default(),
            _heard: heard,
        }
    }

    pub(super) fn look_again(&mut self, known: &Known, cx: &mut Context<FreshSettings>) {
        (self.index, self.changes) = pages::Index::read(known, self.lang, &self.layout);
        gestures::changed_rows(&mut self.changes, known, self.lang);
        self.docks = docks::changed_rows(&mut self.changes, known, self.lang);
        self.restore.rebuild(&mut self.changes, &self.index, known, self.lang);
        self.has_page_only = restore_scope::mark(&mut self.changes, self.lang);
        self.marks = marks::read(known, self.lang);
        self.changed.update(cx, |list, cx| {
            if !self.changes.iter().flat_map(|group| &group.items).any(|row| row.id == *list.picked()) {
                list.clear(cx);
            }
        });
        self.find(known, false, cx);
        if let Some(jump) = self.after_read.take() {
            let this = cx.entity().downgrade();
            cx.defer(move |cx| {
                let _ = this.update(cx, |this, cx| {
                    if pages::is_notices(&this.at) && this.reading.get() == jump.request && this.changes == jump.changes
                        && this.panels.selected(jump.panel, &jump.id, cx)
                    {
                        this.point_field(jump.panel, &jump.id, cx);
                    }
                });
            });
        }
    }

    fn selected(&self, panel: Panel, id: &SharedString, cx: &App) -> bool {
        if self.panel != panel {
            return false;
        }
        let results = self.found.read(cx);
        let (picked, groups) = match panel {
            Panel::Search => (&results.picked, &results.groups),
            Panel::Changed => (self.changed.read(cx).picked(), &self.changes),
            Panel::Menu => return false,
        };
        picked == id && groups.iter().flat_map(|group| &group.items).any(|row| row.id == *id || pages::page_of(&row.id) == id.as_ref())
    }

    pub(super) fn fields(&self) -> Vec<String> {
        self.index.keys()
    }

    pub(super) fn changed_on<'a>(&'a self, page: &'a str) -> impl Iterator<Item = &'a str> {
        self.changes.iter().flat_map(|group| &group.items).filter(move |row| pages::page_of(&row.id) == page).filter_map(|row| pages::field_of(&row.id))
    }

    pub(super) fn found(&mut self, query: &str, known: &Known) -> Vec<NavSection> {
        self.index.search(query, known, self.lang)
    }

    fn find(&mut self, known: &Known, typed: bool, cx: &mut Context<FreshSettings>) {
        if typed {
            self.after_read = None;
        }
        let is_idle = self.query.trim().is_empty();
        let mut groups = if is_idle { self.index.common() } else { self.index.search(&self.query, known, self.lang) };
        if pages::asks_to_reset(&self.query) {
            let (_, _, word, icon) = Panel::ALL[Panel::Changed as usize];
            groups.insert(0, NavSection::new([NavItem::new(TO_CHANGED, word.shared(self.lang))]).titled(word.shared(self.lang)).icon(icon));
        }
        let words = self.query.to_lowercase().split_whitespace().map(str::to_owned).collect();
        self.found.update(cx, |results, cx| {
            results.is_idle = is_idle;
            results.words = words;
            results.replace(groups, typed, cx);
        });
        cx.notify();
    }

    pub(super) fn speak(&mut self, known: &Known, window: &mut Window, cx: &mut Context<FreshSettings>) -> bool {
        let lang = Theme::of(cx).lang;
        let is_new = self.lang != lang;
        if is_new {
            self.lang = lang;
            self.search.update(cx, |search, cx| search.respec(looks(Word::Search, lang), window, cx));
            self.look_again(known, cx);
        }
        is_new
    }

    pub(super) fn point(&mut self, page: &str, top: &SharedString, cx: &mut App) {
        if !pages::is_notices(page) {
            self.after_read = None;
        }
        let top = SharedString::from(pages::top_of(top).to_owned());
        self.menu.update(cx, |menu, cx| menu.point(&top, cx));
        self.changed.update(cx, |list, cx| {
            if pages::page_of(list.picked()) != page {
                list.clear(cx);
            }
        });
        self.found.update(cx, |results, cx| {
            if !results.picked.is_empty() && pages::page_of(&results.picked) != page {
                results.picked = SharedString::default();
                cx.notify();
            }
        });
    }

    pub(super) fn enter(&self, window: &mut Window, cx: &mut App) {
        match self.panel {
            Panel::Menu => self.menu.update(cx, |menu, cx| menu.focus(window, cx)),
            Panel::Changed => self.changed.update(cx, |list, cx| list.focus(window, cx)),
            Panel::Search => self.search.update(cx, |search, cx| search.focus(window, cx)),
        }
    }

    pub(super) fn is_in_list(&self, window: &Window, cx: &App) -> bool {
        match self.panel {
            Panel::Menu => self.menu.read(cx).is_focused(window),
            Panel::Changed => self.changed.read(cx).is_focused(window) || self.restore_focus.is_focused(window),
            Panel::Search => self.found.read(cx).focus.is_focused(window),
        }
    }

    pub(super) fn capsule(&self, on_right: bool, cx: &Context<FreshSettings>) -> Capsule {
        let this = cx.entity().downgrade();
        let mut made = Capsule::new(("panels", usize::from(on_right)), Word::SidebarShows.shared(self.lang));
        for (_, id, word, icon) in Panel::ALL {
            made = made.option(id, word.shared(self.lang), icon);
        }
        made.picked(self.panel.id()).on_pick(move |id, window, cx| {
            let _ = this.update(cx, |this, cx| {
                if let Some(panel) = Panel::find(&id) {
                    this.show(panel, window, cx);
                }
            });
        })
    }

    pub(super) fn wide() -> f32 {
        Capsule::wide(3)
    }

    pub(super) fn rail(&self, facts: &Facts, sides: &Entity<Sides>, cx: &App) -> impl Fn(bool, &mut Window, &mut App) -> AnyElement + use<> {
        let mut groups = pages::menu(self.lang, &self.layout, facts);
        for row in groups.iter_mut().flat_map(|group| &mut group.items) {
            row.mark = marks::of(&self.marks, &row.id);
        }
        let about = pages::about(self.lang, &self.layout).mark(marks::of(&self.marks, pages::ABOUT_ID));
        let (menu, sides, back) = (self.menu.clone(), sides.clone(), self.back.clone());
        let picked = menu.read(cx).picked().clone();
        move |on_right, _, cx| {
            let (menu, open) = (menu.clone(), sides.clone());
            let rail = NavRail::new(("rail-pages", usize::from(on_right)), picked.clone())
                .foot(about.clone())
                .foot_action(super::about::quit_button(back.clone(), cx))
                .on_pick(move |id, _, cx| menu.update(cx, |menu, cx| menu.pick(&id, cx)))
                .on_group(move |_, cx| open.update(cx, Sides::toggle));
            groups.iter().cloned().fold(rail, NavRail::section).into_any_element()
        }
    }

    pub(super) fn sidebar(&mut self, facts: &Facts, window: &Window, cx: &App) -> impl Fn(bool, &mut Window, &mut App) -> AnyElement + use<> {
        let (panel, lang) = (self.panel, self.lang);
        let dress = self.arrive.dress(window, cx);
        let revision = self.restore.revision;
        let typing = self.restore.typing();
        let pressed = self.restore.pressed.clone();
        let mut note = None;
        let separate = panel == Panel::Changed && self.has_page_only;
        let nav = match panel {
            Panel::Menu => {
                let mut groups = pages::menu(lang, &self.layout, facts);
                for row in groups.iter_mut().flat_map(|group| &mut group.items) {
                    row.mark = marks::of(&self.marks, &row.id);
                }
                Some((groups, self.menu.clone()))
            }
            Panel::Changed => {
                let mut groups = self.changes.clone();
                for row in groups.iter_mut().flat_map(|group| &mut group.items) {
                    if self.index.changed_target(&row.id) != pages::field_of(&row.id)
                        && let Some((title, hint)) = row.label.split_once('\n')
                    {
                        note = Some(format!("{title} · {hint}"));
                        row.label = title.to_owned().into();
                    }
                    if let Some(reason) = self.restore.blocked(&row.id) {
                        row.label = format!("{} · {}", reason.text(lang), row.label).into();
                        continue;
                    }
                    if !self.restore.busy() && !gestures::in_sidebar(&row.id) && self.index.can_restore(&row.id)
                        && (!docks::in_sidebar(&row.id) || self.docks.contains_key(&row.id))
                    {
                        let mut name = format!("{} · {}", Word::RestoreOne.text(lang), row.label);
                        if let Some(plugin) = pages::plugin_of(pages::page_of(&row.id)) {
                            name = format!("{plugin} · {name}");
                        }
                        if let Some(turn) = self.index.turn(&row.id) {
                            name = format!("{name}\n{turn}");
                        }
                        row.act = Some(("rotate-ccw", name.into()));
                    }
                }
                Some((groups, self.changed.clone()))
            }
            Panel::Search => None,
        };
        let nothing = match panel {
            Panel::Search if !self.query.trim().is_empty() && self.found.read(cx).groups.is_empty() =>
                Some((EmptyKind::NoMatch, Word::SearchNothing, Word::SearchHint)),
            Panel::Changed if self.changes.is_empty() && self.restore.has_issues() =>
                Some((EmptyKind::Nothing, Word::SidebarReview, Word::SidebarOnPage)),
            Panel::Changed if self.changes.is_empty() =>
                Some((EmptyKind::Nothing, Word::ChangedNothing, Word::ChangedHint)),
            _ => None,
        };
        let search = (panel == Panel::Search).then(|| self.search.clone());
        let results = self.found.clone();
        let about = pages::about(lang, &self.layout).mark(marks::of(&self.marks, pages::ABOUT_ID));
        let tail = self.changed_tail(window, cx);
        let restore_focus = self.restore_focus.clone();
        let reserve_undo = separate && self.undo_keys.is_empty();
        let docks = self.docks.clone();
        let back = self.back.clone();
        move |on_right, window, cx| {
            let down = results.clone();
            let search = search.clone().map(|search| {
                div()
                    .flex_none()
                    .px(unit(8.0))
                    .pb(unit(8.0))
                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "down" && editor_focus(window, cx) != EditorFocus::Composing {
                            down.update(cx, |results, cx| {
                                if results.first(cx) {
                                    cx.stop_propagation();
                                    window.focus(&results.focus, cx);
                                }
                            });
                        }
                    })
                    .child(div().flex().items_center().gap(unit(4.0)).child(div().flex_1().min_w_0().child(search)))
            });
            let below = match (nothing, &nav) {
                (Some((kind, title, hint)), _) => div()
                    .px(unit(8.0))
                    .child(Empty::new("nothing", kind, title.shared(lang)).hint(hint.shared(lang)))
                    .into_any_element(),
                (None, None) => results.clone().into_any_element(),
                (None, Some((sections, state))) => {
                    if separate {
                        restore_scope::return_to_list(&restore_focus, state, window, cx);
                    }
                    let mut list = SideNav::new((panel.id(), usize::from(on_right)), state);
                    for section in sections {
                        if panel == Panel::Changed && let Some(row) = section.items.first() {
                            let page = pages::page_of(&row.id);
                            let key = pages::plugin_of(page).map_or_else(|| format!("settings:{page}"), str::to_owned);
                            list = list.keyed_section(key, section.clone());
                        } else {
                            list = list.section(section.clone());
                        }
                    }
                    if panel == Panel::Changed {
                        let back = back.clone();
                        let docks = docks.clone();
                        let pressed = pressed.clone();
                        list = list.on_act(move |id, window, cx| {
                            let before = pressed.take().unwrap_or(revision);
                            if pages::Index::on_page_only(&id) { return; }
                            let _ = back.update(cx, |this, cx| {
                                if let Some(row) = docks.get(&id) {
                                    this.restore_dock(row.clone(), window, cx);
                                } else {
                                    this.restore(before, vec![id], window, cx);
                                }
                            });
                        });
                    }
                    if panel == Panel::Menu {
                        list = list.foot(about.clone()).foot_action(super::about::quit_button(back.clone(), cx));
                    }
                    list.into_any_element()
                }
            };
            dress(div())
                .size_full()
                .flex()
                .flex_col()
                .children(search)
                .children(separate.then(|| restore_scope::notice(lang)))
                .when(separate, |area| area.track_focus(&restore_focus))
                .when(reserve_undo, |area| area.key_context("Typing").on_key_down(restore_scope::stop_undo))
                .when(panel == Panel::Changed, |area| {
                    let pressed = pressed.clone();
                    area.capture_any_mouse_down(move |event, window, cx| {
                        if event.button == MouseButton::Left {
                            pressed.set(Some(revision));
                            let focus = editor_focus(window, cx);
                            if typing && !matches!(focus, EditorFocus::Floor | EditorFocus::Control)
                                || separate && restore_scope::editing(focus, window)
                            {
                                window.prevent_default();
                            }
                        }
                    })
                })
                .child(div().flex_1().min_h_0().w_full().child(below))
                .children(tail.as_ref().map(|tail| tail(cx)))
                .children(note.clone().map(|note| {
                    div().flex_none().px(unit(16.0)).py(unit(8.0))
                        .child(Text::plain("prerequisite", note).size(Size::S).paint(Tone::Dim))
                }))
                .into_any_element()
        }
    }
}

impl FreshSettings {
    fn follow(&mut self, panel: Panel, id: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if !self.panels.selected(panel, id, cx) {
            return;
        }
        if id == TO_CHANGED {
            self.show(Panel::Changed, window, cx);
            return;
        }
        if panel == Panel::Changed && pages::Index::on_page_only(id) && !self.can_visit_setting(window, cx) {
            return;
        }
        if !window.last_input_was_keyboard() {
            self.land(window, cx);
        }
        let page = pages::page_of(id);
        let page = if matches!(panel, Panel::Menu) && page == pages::HOME { pages::ENTRY } else { page };
        let entering = self.at != page;
        self.go(page.to_owned().into(), window, cx);
        if page == pages::HOME && let Some(key) = pages::field_of(id) {
            self.show_stage(key.ends_with(pages::TABS), window, cx);
        }
        let waiting = self.panels.after_read.take().is_some();
        if self.loaded && pages::is_notices(page) && pages::field_of(id).is_some() && (entering || waiting) {
            self.panels.after_read = Some(Jump {
                id: id.clone(), panel, request: self.reading.get(), changes: self.changes,
            });
        }
        self.point_field(panel, id, cx);
    }

    fn point_field(&self, panel: Panel, id: &str, cx: &mut Context<Self>) {
        let field = match panel {
            Panel::Search => self.panels.index.target(id),
            Panel::Changed => self.panels.index.changed_target(id),
            Panel::Menu => None,
        };
        if self.loaded && let Some(key) = field && let Some(field) = self.rows.iter().find(|row| *row == key) {
            let scroll = self.scroll.clone();
            self.form.update(cx, |form, cx| form.point(field.clone(), Some(scroll), cx));
        }
    }

    fn wipe_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panels.search.update(cx, |search, cx| {
            search.set_text("", window, cx);
            search.focus(window, cx);
        });
        self.panels.query = SharedString::default();
        self.panels.find(&self.known, true, cx);
    }

    pub(super) fn leave_search(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let is_here = self.panels.panel == Panel::Search
            && (self.panels.search.read(cx).is_focused(window, cx) || self.panels.found.read(cx).focus.is_focused(window));
        if is_here {
            if self.panels.query.is_empty() {
                self.show(Panel::Menu, window, cx);
                self.panels.menu.update(cx, |menu, cx| menu.focus(window, cx));
            } else {
                self.wipe_search(window, cx);
            }
        }
        is_here
    }

    pub(super) fn show(&mut self, panel: Panel, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.panels.panel;
        if before != panel {
            self.panels.after_read = None;
            self.panels.restore.leave();
            self.cannot_undo(super::undo::UndoOf::Restore);
            self.panels.panel = panel;
            let from = if panel as usize > before as usize { 1.0 } else { -1.0 };
            self.panels.arrive.start(from, cx);
            self.reload(cx);
        }
        if panel == Panel::Search {
            self.panels.search.update(cx, |search, cx| search.focus(window, cx));
        } else if panel == Panel::Changed && self.panels.has_page_only && !restore_scope::editing(editor_focus(window, cx), window) {
            self.panels.enter(window, cx);
        }
        cx.notify();
    }
}

fn lit(title: &str, words: &[String]) -> Vec<Span> {
    let low = title.to_ascii_lowercase();
    let mut marks = vec![false; title.len()];
    for word in words.iter().filter(|word| !word.is_empty()) {
        for (at, _) in low.match_indices(word.as_str()) {
            marks[at..at + word.len()].fill(true);
        }
    }
    let mut spans: Vec<Span> = Vec::new();
    let mut from = 0;
    while from < title.len() {
        let on = marks[from];
        let to = marks[from..].iter().position(|mark| *mark != on).map_or(title.len(), |more| from + more);
        let span = Span::new(title[from..to].to_owned());
        spans.push(if on { Span { tone: Some(Tone::Accent), ..span.bold() } } else { span });
        from = to;
    }
    spans
}

const TO_CHANGED: &str = "@changed";
const OPEN_GROUPS: usize = 8;
const MANY: usize = 10;

fn alone(group: &NavSection) -> Option<NavItem> {
    let [item] = group.items.as_slice() else { return None };
    let label = match item.label.split_once('\n') {
        Some(_) if pages::field_of(&item.id).is_none() => item.label.clone(),
        _ if pages::field_of(&item.id).is_none() => group.title.clone(),
        Some((title, more)) => format!("{title}\n{} · {more}", group.title).into(),
        None => format!("{}\n{}", item.label, group.title).into(),
    };
    Some(NavItem { icon: group.icon.clone(), label, ..item.clone() })
}

struct Results {
    is_idle: bool,
    words: Vec<String>,
    groups: Vec<NavSection>,
    folded: HashSet<usize>,
    picked: SharedString,
    focus: FocusHandle,
    scroll: ScrollHandle,
}

impl EventEmitter<NavPicked> for Results {}

impl Results {
    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            is_idle: true,
            words: Vec::new(),
            groups: Vec::new(),
            folded: HashSet::new(),
            picked: SharedString::default(),
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
            scroll: ScrollHandle::new(),
        }
    }

    fn replace(&mut self, mut groups: Vec<NavSection>, typed: bool, cx: &mut Context<Self>) {
        for group in groups.iter_mut().filter(|group| group.items.len() > 1) {
            group.items.retain(|item| pages::field_of(&item.id).is_some());
        }
        fn page(group: &NavSection) -> Option<&str> {
            group.items.first().map(|item| pages::page_of(&item.id))
        }
        if typed || !self.groups.iter().map(page).eq(groups.iter().map(page)) {
            self.folded = (OPEN_GROUPS..groups.len()).collect();
        }
        self.groups = groups;
        if typed || !self.groups.iter().flat_map(|group| &group.items).any(|row| row.id == self.picked) {
            self.picked = SharedString::default();
            self.scroll.scroll_to_item(0);
        }
        cx.notify();
    }

    fn visible(&self) -> impl Iterator<Item = (usize, &SharedString)> {
        self.groups.iter().enumerate().flat_map(|(at, group)| {
            let is_alone = group.items.len() == 1;
            let items = if self.folded.contains(&at) && !is_alone { &[][..] } else { &group.items[..] };
            (!is_alone).then_some(None).into_iter().chain(items.iter().map(|row| Some(&row.id)))
        }).enumerate().filter_map(|(at, id)| id.map(|id| (at, id)))
    }

    fn pick(&mut self, id: SharedString, cx: &mut Context<Self>) {
        self.picked = id.clone();
        cx.emit(NavPicked(id));
        cx.notify();
    }

    fn first(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((at, id)) = self.visible().next().map(|(at, id)| (at, id.clone())) else { return false };
        self.scroll.scroll_to_item(at.saturating_sub(1));
        self.pick(id, cx);
        true
    }

    fn navigate(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let rows: Vec<_> = self.visible().collect();
        let current = rows.iter().position(|(_, id)| **id == self.picked);
        let last = rows.len().saturating_sub(1);
        let next = match event.keystroke.key.as_str() {
            "home" => 0,
            "end" => last,
            "up" => current.unwrap_or(0).saturating_sub(1),
            "down" => current.map_or(0, |at| (at + 1).min(last)),
            "enter" => current.unwrap_or(0),
            _ => return,
        };
        if let Some(&(at, id)) = rows.get(next) {
            if event.keystroke.key != "enter" {
                cx.stop_propagation();
            }
            self.scroll.scroll_to_item(at);
            self.pick(id.clone(), cx);
        }
    }

    fn row(&self, item: &NavItem, theme: &Theme, window: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let picked = self.picked == item.id;
        let colors = theme.colors;
        let edge = if self.focus.is_focused(window) { colors.focus } else { colors.edge_on };
        let id = item.id.clone();
        let (title, detail) = item.label.split_once('\n').unwrap_or((&item.label, ""));
        div()
            .id(id.clone())
            .role(Role::ListBoxOption)
            .aria_label(item.label.clone())
            .aria_selected(picked)
            .flex_none()
            .when(item.icon.is_none(), |row| row.ml(unit(24.0)))
            .pl(theme.space(Size::M))
            .pr(theme.space(Size::S))
            .py(theme.space(Size::S))
            .rounded(theme.radius(Radius::Medium))
            .border_1()
            .border_color(transparent_black())
            .cursor_pointer()
            .when(picked, |row| row.bg(colors.hover).border_color(edge))
            .when(!picked, |row| row.hover(move |style| style.bg(colors.hover).border_color(colors.edge_over)))
            .on_click(cx.listener(move |this, _, window, cx| {
                window.focus(&this.focus, cx);
                this.pick(id.clone(), cx);
            }))
            .child(div().flex().items_center().gap(theme.space(Size::M))
                .children(item.icon.clone().map(|icon| Icon::new(icon).size(Size::M).paint(Tone::Dim)))
                .child(div().flex_1().min_w_0().child(Text::new("title", lit(title, &self.words)).paint(if picked || item.icon.is_some() { Tone::Plain } else { Tone::Dim }))))
            .when(!detail.is_empty(), |row| row.child(div().when(item.icon.is_some(), |line| line.pl(theme.icon_size(Size::M) + theme.space(Size::M)))
                .child(Text::plain("detail", detail.to_owned()).size(Size::S).paint(Tone::Dim))))
    }
}

impl Render for Results {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let mut list = div()
            .id("search-results")
            .role(Role::ListBox)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::navigate))
            .size_full()
            .flex().flex_col()
            .px(unit(8.0)).pb(unit(8.0))
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        let total: usize = self.groups.iter().map(|group| group.items.len()).sum();
        let caption = if self.is_idle {
            Some(Word::SearchCommon.shared(theme.lang))
        } else {
            (total > MANY).then(|| Word::SearchTotal.text(theme.lang).replace("{}", &total.to_string()).into())
        };
        if let Some(caption) = caption {
            list = list.child(div().flex_none().px(theme.space(Size::M)).py(theme.space(Size::S)).child(Text::plain("caption", caption).size(Size::S).paint(Tone::Dim)));
        }
        for (at, group) in self.groups.iter().enumerate() {
            if let Some(item) = alone(group) {
                list = list.child(self.row(&item, &theme, window, cx));
                continue;
            }
            let folded = self.folded.contains(&at);
            let page = group.items.first().map(|item| SharedString::from(pages::page_of(&item.id).to_owned()));
            let fold = Button::icon_only("fold", if folded { "chevron-right" } else { "chevron-down" }, format!("{} · {}", Word::FoldGroup.text(theme.lang), group.title))
                .style(ButtonStyle::Ghost).size(Size::S).expanded(!folded)
                .on_press({
                    let this = cx.weak_entity();
                    move |_, cx| {
                        let _ = this.update(cx, |this, cx| {
                            if !this.folded.remove(&at) {
                                this.folded.insert(at);
                            }
                            cx.notify();
                        });
                    }
                });
            let heading = div()
                .id(("group", at))
                .tab_index(0)
                .focus_visible(move |style| style.bg(colors.hover))
                .role(Role::Button)
                .aria_label(group.title.clone())
                .flex_none()
                .flex().items_center().gap(theme.space(Size::M))
                .when(at > 0, |row| row.mt(theme.space(Size::M)))
                .px(theme.space(Size::M)).py(theme.space(Size::S))
                .rounded(theme.radius(Radius::Medium))
                .cursor_pointer()
                .hover(move |style| style.bg(colors.hover))
                .on_click(cx.listener(move |this, _, window, cx| {
                    window.focus(&this.focus, cx);
                    if let Some(page) = &page {
                        this.pick(page.clone(), cx);
                    }
                }))
                .children(group.icon.clone().map(|icon| Icon::new(icon).size(Size::M).paint(Tone::Dim)))
                .child(div().flex_1().min_w_0().child(Text::plain("page", group.title.clone())))
                .children(folded.then(|| Text::plain("count", group.items.len().to_string()).size(Size::S).paint(Tone::Dim)))
                .child(fold);
            list = list.child(heading);
            if !folded {
                list = list.children(group.items.iter().map(|item| self.row(item, &theme, window, cx)));
            }
        }
        list
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_typed_is_lit_in_a_title_and_nothing_else() {
        let parts = |title: &str, words: &[&str]| {
            let words: Vec<_> = words.iter().map(|word| (*word).to_owned()).collect();
            lit(title, &words).into_iter().map(|span| (span.text.to_string(), span.bold)).collect::<Vec<_>>()
        };
        assert_eq!(parts("剪贴板历史", &["贴板"]), [("剪".into(), false), ("贴板".into(), true), ("历史".into(), false)]);
        assert_eq!(parts("Clipboard history", &["clip", "hist"]), [("Clip".into(), true), ("board ".into(), false), ("hist".into(), true), ("ory".into(), false)]);
        assert_eq!(parts("计时器", &["jsq"]), [("计时器".into(), false)]);
        assert!(parts("", &["a"]).is_empty());
    }
}
