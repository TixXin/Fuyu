mod bar_restore;
mod looking;
#[path = "panels"]
mod changed {
    pub(super) mod general_restore;
    pub(super) mod look_restore;
    mod plugin_restore;
    mod restore_scope;

    use super::{Before, FreshSettings, Known, Panel, Word, docks, gestures, pages};
    use general_restore::List as Panels;
}
use changed::{general_restore, look_restore};
mod restore_set;
#[path = "panels/restore_set/scope.rs"]
mod restore_set_scope;
mod results;

use std::{cell::RefCell, rc::Rc};

use app_kit::{
    Lang, Size, Theme, Tone,
    capsule::Capsule,
    empty::{Empty, EmptyKind},
    icon::Icon,
    input::{EditorFocus, Input, InputSent, InputSpec, SendWhen, draw, editor_focus},
    side_nav::{NavItem, NavPicked, NavRail, NavSection, NavState, SideNav},
    side_shell::Sides,
    text::Text,
    unit,
};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Subscription, WeakEntity, Window, div, prelude::FluentBuilder,
};

pub(super) use self::looking::Found;
use self::results::{Results, TO_CHANGED};
use super::{FreshSettings, before::Before, known::Known, marks, pages, topics::{docks, gestures}};
use crate::{Facts, Word, search::text::Spells};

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
    list: general_restore::List,
    restore_set: restore_set::State,
    bar: bar_restore::State,
    look: look_restore::State,
    pub(super) layout: super::SettingsLayout,
    menu: Entity<NavState>,
    pub(super) search: Entity<Input>,
    pub(super) query: SharedString,
    found: Entity<Results>,
    has_restoration: bool,
    has_page_only: bool,
    docks: docks::Rows,
    marks: marks::Marks,
    pages: RefCell<Option<Pages>>,
    after_read: Option<Jump>,
    looking: looking::Looking,
    spells: Spells,
    pub(super) back: WeakEntity<FreshSettings>,
    arrive: app_kit::Arrive,
    _heard: [Subscription; 5],
}

struct Pages {
    lang: Lang,
    ids: Vec<&'static str>,
    groups: Rc<Vec<NavSection>>,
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
    pub(super) fn new(spells: Spells, window: &mut Window, cx: &mut Context<FreshSettings>) -> Self {
        let lang = Theme::of(cx).lang;
        let menu = cx.new(|cx| NavState::new(pages::HOME, cx));
        let found = cx.new(Results::new);
        let changed = cx.new(|cx| NavState::new("", cx));
        let search = cx.new(|cx| Input::new(looks(Word::Search, lang), window, cx));
        let heard = [
            cx.observe_self(|view, cx| {
                view.review_sidebar_look();
                view.review_sidebar_bar(cx);
            }),
            cx.subscribe_in(&menu, window, |this, _, NavPicked(page): &NavPicked, window, cx| {
                if !window.last_input_was_keyboard() {
                    this.land(window, cx);
                }
                let target = this.menu_target(page.clone());
                this.go(target, window, cx);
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
                    this.panels.find(true, cx);
                }
                if matches!(sent, InputSent::Entered(_)) && this.panels.found.update(cx, |results, cx| results.first(cx))
                    && !this.accept_restoration(window, cx)
                {
                    this.land(window, cx);
                }
            }),
        ];
        Self {
            list: general_restore::List::new(changed, lang, cx),
            restore_set: restore_set::State::default(),
            bar: bar_restore::State::default(),
            look: look_restore::State::default(),
            layout: super::SettingsLayout::default(),
            menu,
            search,
            query: SharedString::default(),
            found,
            has_restoration: false,
            has_page_only: false,
            docks: docks::Rows::default(),
            marks: Vec::new(),
            pages: RefCell::default(),
            after_read: None,
            looking: looking::Looking::default(),
            spells,
            back: cx.weak_entity(),
            arrive: app_kit::Arrive::default(),
            _heard: heard,
        }
    }

    fn jump(&mut self, cx: &mut Context<FreshSettings>) {
        let Some(jump) = self.after_read.take() else { return };
        let this = cx.entity().downgrade();
        cx.defer(move |cx| {
            let Ok(win) = this.read_with(cx, |this, _| this.window) else { return };
            let _ = win.update(cx, |_, window, cx| {
                let _ = this.update(cx, |this, cx| {
                    if pages::is_notices(&this.at) && this.reading.get() == jump.request && this.changes == jump.changes
                        && this.panels.selected(jump.panel, &jump.id, cx)
                    {
                        this.point_field(jump.panel, &jump.id, window, cx);
                    }
                });
            });
        });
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

    pub(super) fn found(&mut self, query: &str) -> Vec<NavSection> {
        self.list.index.search_in(query, self.has_restoration)
    }

    pub(super) fn find(&mut self, typed: bool, cx: &mut Context<FreshSettings>) {
        if typed {
            self.after_read = None;
        }
        let is_idle = self.query.trim().is_empty();
        let mut groups = if is_idle { self.list.index.common() } else { self.found(&self.query.clone()) };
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

    pub(super) fn speak(&mut self, window: &mut Window, cx: &mut Context<FreshSettings>) -> bool {
        let lang = Theme::of(cx).lang;
        let is_new = self.lang != lang;
        if is_new {
            self.lang = lang;
            self.search.update(cx, |search, cx| search.respec(looks(Word::Search, lang), window, cx));
            self.look_again(cx);
        }
        is_new
    }

    pub(super) fn point(&mut self, page: &str, top: &SharedString, cx: &mut App) {
        self.bar.visit(page);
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

    pub(in crate::fresh) fn search_focused(&self, window: &Window, cx: &App) -> bool {
        self.search.read(cx).is_focused(window, cx)
    }

    pub(in crate::fresh) fn any_busy(&self) -> bool {
        self.list.busy() || self.look.pending() || self.bar.busy()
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

    pub(super) fn arrange(&mut self, layout: super::SettingsLayout) {
        self.layout = layout;
        self.pages.take();
    }

    fn menu_groups(&self, facts: &Facts) -> Rc<Vec<NavSection>> {
        let ids: Vec<_> = pages::visible(&self.layout.menu, facts).chain(pages::visible(&self.layout.more, facts)).map(|page| page.0).collect();
        let mut kept = self.pages.borrow_mut();
        if let Some(kept) = kept.as_ref().filter(|kept| kept.lang == self.lang && kept.ids == ids) {
            return Rc::clone(&kept.groups);
        }
        let mut groups = pages::menu(self.lang, &self.layout, facts);
        for row in groups.iter_mut().flat_map(|group| &mut group.items) {
            row.mark = marks::of(&self.marks, &row.id);
        }
        let groups = Rc::new(groups);
        *kept = Some(Pages { lang: self.lang, ids, groups: Rc::clone(&groups) });
        groups
    }

    pub(super) fn rail(&self, facts: &Facts, sides: &Entity<Sides>, cx: &App) -> impl Fn(bool, &mut Window, &mut App) -> AnyElement + use<> {
        let groups = self.menu_groups(facts);
        let about = pages::about(self.lang, &self.layout).mark(marks::of(&self.marks, pages::ABOUT_ID));
        let (menu, sides, back) = (self.menu.clone(), sides.clone(), self.back.clone());
        let picked = menu.read(cx).picked().clone();
        move |on_right, _, cx| {
            let (menu, open, focus_menu) = (menu.clone(), sides.clone(), menu.clone());
            let rail = NavRail::new(("rail-pages", usize::from(on_right)), picked.clone())
                .foot(about.clone())
                .foot_action(super::about::quit_button(back.clone(), cx))
                .on_pick(move |id, _, cx| menu.update(cx, |menu, cx| menu.pick(&id, cx)))
                .on_group(move |window, cx| {
                    let was_open = open.read(cx).is_open();
                    open.update(cx, Sides::toggle);
                    if !was_open {
                        focus_menu.update(cx, |menu, cx| menu.focus(window, cx));
                    }
                });
            groups.iter().cloned().fold(rail, NavRail::section).into_any_element()
        }
    }

    pub(super) fn sidebar(&mut self, facts: &Facts, window: &Window, cx: &App) -> impl Fn(bool, &mut Window, &mut App) -> AnyElement + use<> {
        let (panel, lang) = (self.panel, self.lang);
        let dress = self.arrive.dress(window, cx);
        let (revision, typing, pressed) = self.list.bind();
        let bar = self.bar.prepare(panel, revision);
        self.list.index.sidebar_bar = Some(bar.ready);
        let repeated = self.list.repeated.clone();
        let mut note = None;
        let separate = panel == Panel::Changed && self.has_page_only;
        let nav = match panel {
            Panel::Menu => {
                Some((self.menu_groups(facts), self.menu.clone()))
            }
            Panel::Changed => {
                let picked = self.changed.read(cx).picked().clone();
                let mut groups = self.changes.clone();
                look_restore::shorten(&mut groups);
                for row in groups.iter_mut().flat_map(|group| &mut group.items) {
                    if row.id == bar_restore::ID {
                        bar.describe(row, lang);
                        continue;
                    }
                    if self.index.changed_target(&row.id) != pages::field_of(&row.id)
                        && let Some((title, hint)) = row.label.split_once('\n')
                    {
                        if row.id == picked || note.is_none() && look_restore::field(&row.id) {
                            note = Some(format!("{title} · {hint}"));
                        }
                        row.label = if look_restore::field(&row.id) {
                            format!("{} · {title}", Word::LookLocked.text(lang)).into()
                        } else {
                            title.to_owned().into()
                        };
                    }
                    if let Some(reason) = self.list.blocked(&row.id) {
                        row.label = format!("{} · {}", reason.text(lang), row.label).into();
                        continue;
                    }
                    if !bar.busy && !self.look.pending() && !self.list.busy() && !gestures::in_sidebar(&row.id) && self.index.can_restore(&row.id)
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
                Some((Rc::new(groups), self.changed.clone()))
            }
            Panel::Search => None,
        };
        let nothing = match panel {
            Panel::Search if !self.query.trim().is_empty() && self.found.read(cx).groups.is_empty() =>
                Some((EmptyKind::NoMatch, Word::SearchNothing, Word::SearchHint)),
            Panel::Changed if self.changes.is_empty() && (self.bar.has_issue() || self.list.has_issues() || self.look.has_issues()) =>
                Some((EmptyKind::Nothing, Word::SidebarReview, Word::SidebarOnPage)),
            Panel::Changed if self.changes.is_empty() =>
                Some((EmptyKind::Nothing, Word::ChangedNothing, Word::ChangedHint)),
            _ => None,
        };
        let search = (panel == Panel::Search).then(|| self.search.clone());
        let results = self.found.clone();
        let about = pages::about(lang, &self.layout).mark(marks::of(&self.marks, pages::ABOUT_ID));
        let tail = self.bar_footer(&bar, window, cx);
        let restore_focus = self.restore_focus.clone();
        let reserve_undo = separate && self.undo_keys.is_empty() && !self.look.has_shortcut() && !self.bar.has_shortcut();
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
                                if !event.keystroke.modifiers.modified() && results.first(cx) {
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
                (None, None) => {
                    let back = back.clone();
                    div().size_full().child(results.clone()).on_key_down(move |event: &KeyDownEvent, window, cx| {
                        if matches!(app_kit::plain_key(event), Some("enter" | "space")) && !event.is_held {
                            let _ = back.update(cx, |this, cx| {
                                if this.accept_restoration(window, cx) {
                                    cx.stop_propagation();
                                }
                            });
                        }
                    }).into_any_element()
                }
                (None, Some((sections, state))) => {
                    if separate {
                        general_restore::return_to_list(&restore_focus, state, window, cx);
                    }
                    let mut list = SideNav::new((panel.id(), usize::from(on_right)), state);
                    for section in sections.iter() {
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
                        let repeated = repeated.clone();
                        let bar = bar.clone();
                        list = list.on_act(move |id, window, cx| {
                            let from_keyboard = window.last_input_was_keyboard();
                            let before = pressed.take().unwrap_or(revision);
                            if repeated.take() && !from_keyboard && (id == bar_restore::ID || general_restore::target(&id).is_some() || look_restore::field(&id)) {
                                return;
                            }
                            if pages::Index::on_page_only(&id) { return; }
                            let _ = back.update(cx, |this, cx| {
                                if id == bar_restore::ID {
                                    this.ask_bar(&bar, before, on_right, window, cx);
                                } else if !this.panels.bar.busy() {
                                    if from_keyboard {
                                        this.panels.changed.update(cx, |list, cx| list.focus(window, cx));
                                    }
                                    if let Some(row) = docks.get(&id) {
                                        this.restore_dock(row.clone(), window, cx);
                                    } else {
                                        this.restore_rows(before, vec![id], window, cx);
                                    }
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
                .children(separate.then(|| general_restore::notice(lang)))
                .when(separate, |area| area.track_focus(&restore_focus))
                .when(reserve_undo, |area| area.key_context("Typing").on_key_down(general_restore::stop_undo))
                .when(panel == Panel::Changed, |area| {
                    let pressed = pressed.clone();
                    let repeated = repeated.clone();
                    area.capture_any_mouse_down(move |event, window, cx| {
                        if event.button == MouseButton::Left {
                            repeated.set(event.click_count > 1);
                            pressed.set(Some(revision));
                            let focus = editor_focus(window, cx);
                            if typing && !matches!(focus, EditorFocus::Floor | EditorFocus::Control)
                                || separate && general_restore::editing(focus, window)
                                || focus == EditorFocus::Composing
                            {
                                window.prevent_default();
                            }
                        }
                    })
                })
                .child(div().flex_1().min_h_0().w_full().child(below))
                .children(note.clone().map(|note| {
                    div().id("prerequisite-hint").role(gpui::Role::Status).aria_label(note.clone())
                        .flex_none().px(unit(16.0)).py(unit(8.0))
                        .child(Text::plain("prerequisite", note).size(Size::S).paint(Tone::Dim))
                }))
                .children(tail.as_ref().map(|tail| tail(on_right, window, cx)))
                .into_any_element()
        }
    }
}

impl FreshSettings {
    pub(super) fn menu_target(&self, page: SharedString) -> SharedString {
        if page == pages::HOME {
            if pages::is_tab(&self.at) { self.at.clone() } else { pages::ENTRY.into() }
        } else {
            page
        }
    }

    pub(super) fn restoration_changed(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.panels.has_restoration == visible {
            return;
        }
        self.panels.has_restoration = visible;
        if !visible && self.is_card_pointed(pages::Index::RESTORATION) {
            self.pointed_card = None;
        }
        if self.panels.query.trim().is_empty() {
            return;
        }
        let results = self.panels.found.read(cx);
        let lost = self.panels.panel == Panel::Search && results.picked == pages::Index::RESTORATION;
        self.panels.find(false, cx);
        if lost && self.panels.found.read(cx).groups.is_empty() {
            let win = self.window;
            let focus = self.panels.found.read(cx).focus.clone();
            let search = self.panels.search.clone();
            cx.defer(move |cx| {
                let _ = win.update(cx, |_, window, cx| {
                    if focus.is_focused(window) {
                        search.update(cx, |input, cx| input.focus(window, cx));
                    }
                });
            });
        }
    }

    fn accept_restoration(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let id = &self.panels.found.read(cx).picked;
        if id != pages::Index::RESTORATION || !self.panels.selected(Panel::Search, id, cx) {
            return false;
        }
        self.point_restoration(window, cx);
        true
    }

    #[cfg(test)]
    pub(super) fn follow_search_for_test(&mut self, id: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.panels.panel = Panel::Search;
        self.panels.found.update(cx, |list, cx| {
            list.replace(vec![NavSection::new([NavItem::new(id.clone(), "Run act")])], true, cx);
            list.first(cx);
        });
        self.follow(Panel::Search, &id, window, cx);
    }

    fn follow(&mut self, panel: Panel, id: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if !self.panels.selected(panel, id, cx) {
            return;
        }
        if panel == Panel::Search && id == pages::Index::RESTORATION {
            if !window.last_input_was_keyboard() {
                self.point_restoration(window, cx);
            }
            return;
        }
        if id == TO_CHANGED {
            self.show(Panel::Changed, window, cx);
            return;
        }
        if panel == Panel::Changed && (id == bar_restore::ID || pages::Index::on_page_only(id)) && !self.may_visit(window, cx) {
            return;
        }
        if !window.last_input_was_keyboard() {
            self.land(window, cx);
        }
        let mut page = if panel == Panel::Changed && look_restore::field(id) {
            self.panels.index.changed_target(id).and_then(pages::moved).unwrap_or_else(|| pages::page_of(id)).to_owned()
        } else {
            pages::page_of(id).to_owned()
        };
        if panel == Panel::Search
            && let Some(target_plugin) = pages::plugin_of(&page)
            && let Some(field) = self.panels.index.target(id).or_else(|| pages::field_of(id))
        {
            let redirected = crate::search::redirect(field, &self.known.now(Theme::of(cx).lang));
            let fallback = redirected.as_deref()
                .and_then(crate::spec::parts)
                .map(|(owner, _)| owner)
                .filter(|owner| *owner != target_plugin && self.known.facts.has_plugin(owner))
                .or_else(|| {
                    if self.known.facts.has_plugin(target_plugin) {
                        None
                    } else {
                        crate::spec::parts(field).map(|(owner, _)| owner)
                    }
                })
                .filter(|owner| self.known.facts.has_plugin(owner));
            if let Some(owner) = fallback {
                page = pages::plugin_page(owner);
            }
        }
        let entering = self.at.as_ref() != page.as_str();
        self.go(page.clone().into(), window, cx);
        if let Some(good) = pages::good_of(id) {
            self.show_good(good.to_owned(), window, cx);
            return;
        }
        if page == pages::HOME && let Some(key) = pages::field_of(id) {
            self.show_stage(key.ends_with(pages::TABS), window, cx);
            if id == bar_restore::ID {
                return;
            }
        }
        let waiting = self.panels.after_read.take().is_some();
        if self.loaded && pages::is_notices(&page) && pages::field_of(id).is_some() && (entering || waiting) {
            self.panels.after_read = Some(Jump {
                id: id.clone(), panel, request: self.reading.get(), changes: self.changes,
            });
        }
        self.point_field(panel, id, window, cx);
    }

    fn point_field(&mut self, panel: Panel, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let field = match panel {
            Panel::Search => self.panels.index.target(id),
            Panel::Changed => self.panels.index.changed_target(id),
            Panel::Menu => None,
        };
        if self.loaded && let Some(key) = field {
            self.wanted = Some(key.to_owned().into());
            self.point_wanted(window, cx);
        }
    }

    fn wipe_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panels.search.update(cx, |search, cx| {
            search.set_text("", window, cx);
            search.focus(window, cx);
        });
        self.panels.query = SharedString::default();
        self.panels.find(true, cx);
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
            self.panels.restore_set.leave();
            self.panels.bar.leave();
            self.panels.list.leave();
            self.panels.look.clear();
            self.cannot_undo(super::undo::UndoOf::Restore);
            self.panels.panel = panel;
            let from = if panel as usize > before as usize { 1.0 } else { -1.0 };
            self.panels.arrive.start(from, cx);
        }
        if panel == Panel::Search {
            self.panels.search.update(cx, |search, cx| search.focus(window, cx));
        } else if panel == Panel::Changed && self.panels.has_page_only && !general_restore::editing(editor_focus(window, cx), window) {
            self.panels.enter(window, cx);
        }
        cx.notify();
    }
}
