#[cfg(test)]
mod probe;
mod abilities;
mod about;
mod appearance;
mod backup;
mod before;
mod body;
mod capture;
mod carry;
mod changes;
mod command_keys;
mod demo;
mod general;
mod ground;
mod home;
mod inside;
mod keys;
mod kept;
mod known;
mod layout;
mod market;
mod marks;
mod motion;
mod notices;
mod open_apps;
mod place;
mod pages;
mod panels;
mod places;
mod detail;
mod plugin_about;
mod plugin_beside;
mod plugin_trail;
mod plugin_edit;
mod plugins;
mod route;
mod save_issues;
mod shortcuts;
mod size;
mod themes;
mod topics;
mod trail;
mod toolbar;
mod turning;
mod trouble;
mod undo;
mod update_dialog;
mod update_words;
mod ways;
#[cfg(test)]
mod tests;

pub use about::quit_prompt;
pub use layout::SettingsLayout;
pub use place::SettingsPlace;
pub use update_dialog::{UpdateDialog, open_update_dialog};

use std::{
    cell::Cell,
    collections::HashMap,
    rc::Rc,
    sync::Arc,
};

use app_kernel::Preferences;
use app_shell_ui::Island;
use app_kit::{
    table::{Table, TableSpec},
    Arrive, DragOut, Ground, Lang, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    context_menu::MenuButton,
    crumbs::Crumbs,
    form::{Form, FormSpec},
    input::{EditorFocus, editor_focus},
    side_shell::{SideShell, Sides, SidesChanged},
    stage,
    stack::{Fill, Stack},
    strip::{Strip, StripButton},
    text::Text,
    unit,
};
use futures::{FutureExt, future::Shared};
use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext, Context, Entity, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, NavigationDirection, ParentElement, Render, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Subscription, Task, TitlebarOptions, Window, WindowBounds,
    WindowHandle, WindowOptions, div, point, px, size,
};
use serde::{Deserialize, Serialize};

use self::{home::Stage, known::Known, panels::{Panel, Panels}, plugins::Shelf, size::{Heading, LEAST, Sizes}};
use crate::{CloseWindow, MinimizeWindow, Source, Target, Word, ZoomWindow, writes::Writes};

const GROUND: &str = "settings-ground";
const SIDEBAR: &str = "settings-sidebar";
const SIZES: &str = "settings-size";

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
struct Side {
    open: bool,
    on_right: bool,
}

impl Default for Side {
    fn default() -> Self {
        Self {
            open: true,
            on_right: false,
        }
    }
}

pub struct OpenFresh {
    pub source: Arc<dyn Source>,
    pub kept: Preferences,
    pub island: Option<Entity<Island>>,
}

pub struct FreshSettings {
    source: Arc<dyn Source>,
    kept: Preferences,
    known: Known,
    general: general::General,
    issues: Option<save_issues::Review>,
    appearance: appearance::Page,
    notices: notices::Page,
    topics: topics::Topics,
    market: market::Market,
    helping: trouble::Helping,
    safe: backup::Safe,
    carry: carry::Carry,
    reading: Cell<u64>,
    loaded: bool,
    panels: Panels,
    at: SharedString,
    origin: Option<&'static str>,
    trail: trail::Trail,
    undos: Vec<undo::UndoOf>,
    undo_stamp: u64,
    arrive: Arrive,
    filled: Arrive,
    turn: Arrive,
    turning: Option<SharedString>,
    turn_wait: Option<Task<()>>,
    stage: Stage,
    curves_open: bool,
    shelf: Shelf,
    places: places::Places,
    shortcuts: shortcuts::Shortcuts,
    form: Entity<Form>,
    plugin_form: changes::PluginForm,
    actions: changes::Actions,
    command_keys: command_keys::State,
    beside: plugin_beside::Beside,
    rows: Vec<SharedString>,
    bare: bool,
    scroll: ScrollHandle,
    pending_scroll: Option<(f32, f32)>,
    wanted: Option<SharedString>,
    later: Option<Target>,
    touched: Entity<Table>,
    worn: themes::History,
    dresses: Vec<themes::Worn>,
    original_radius: f64,
    comparing: bool,
    tried: Option<themes::Dress>,
    open_apps: open_apps::OpenApps,
    busy: HashMap<String, bool>,
    problem: Option<changes::Problem>,
    changes: u64,
    plugin_edit: plugin_edit::State,
    asking: Task<()>,
    writes: Arc<Writes>,
    writing: Shared<Task<()>>,
    flushed_secrets: bool,
    flushing: Option<Shared<Task<()>>>,
    on_flush: Option<Box<dyn FnOnce(Shared<Task<()>>, &mut App)>>,
    ground: Ground,
    sides: Entity<Sides>,
    is_drawer_out: bool,
    options: bool,
    asking_quit: bool,
    sizes: Sizes,
    heading: Option<Heading>,
    glider: Option<app_shell_native::Glider>,
    window: AnyWindowHandle,
    _heard: Vec<Subscription>,
}

impl FreshSettings {
    #[cfg(test)]
    pub(crate) fn new(opened: OpenFresh, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::make(opened, false, window, cx)
    }

    pub fn new_offscreen(opened: OpenFresh, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let stage = Stage::new(opened.island.as_ref(), true, window, cx);
        let sizes = Sizes::load(&opened.kept);
        Self::with_stage(opened, false, stage, sizes, window, cx)
    }

    fn make(opened: OpenFresh, hidden: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let stage = Stage::new(opened.island.as_ref(), hidden, window, cx);
        let sizes = Sizes::load(&opened.kept);
        Self::with_stage(opened, hidden, stage, sizes, window, cx)
    }

    fn with_stage(opened: OpenFresh, hidden: bool, stage: Stage, mut sizes: Sizes, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let OpenFresh { source, kept, .. } = opened;
        let ground = kept.get::<String>(GROUND).ok().flatten();
        let side = kept.get::<Side>(SIDEBAR).ok().flatten().unwrap_or_default();
        sizes.opened(window, cx);
        let sides = cx.new(|cx| Sides::new(side.open, side.on_right, cx));
        let slid = cx.observe_in(&sides, window, |this, sides, window, cx| {
            let is_out = sides.read(cx).is_drawer_open();
            if std::mem::replace(&mut this.is_drawer_out, is_out) == is_out {
                return;
            }
            if is_out {
                this.panels.enter(window, cx);
            } else if window.last_input_was_keyboard() {
                sides.update(cx, |sides, cx| sides.focus(window, cx));
            } else {
                window.blur(cx);
            }
        });
        let moved = cx.subscribe(&sides, |this, _, now: &SidesChanged, cx| {
            let side = Side {
                open: now.open,
                on_right: now.on_right,
            };
            this.keep(SIDEBAR, side, cx);
        });
        let form = cx.new(|cx| Form::new(FormSpec::default(), cx).sounding(crate::search::hits::sounds_like));
        let plugin_edit = plugin_edit::State::new(&form, window, cx);
        let mut heard = vec![
            moved,
            slid,
            cx.observe_window_bounds(window, |this, window, cx| this.sized(window, cx)),
        ];
        if !hidden {
            heard.push(cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.stop_replay();
                    this.stop_shortcut_listen(window, cx);
                    this.end_act(window, cx);
                    this.stage.drop_pull(cx);
                    this.turn_stage(window, cx);
                    return;
                }
                if this.loaded
                    && (pages::is_tab(&this.at) || matches!(this.at.as_ref(), crate::pages::GENERAL | crate::pages::NOTICES | crate::pages::PERMISSIONS | pages::SOURCES | crate::pages::LAYOUT))
                {
                    this.reload(cx);
                }
            }));
            heard.push(cx.on_release(|this, cx| {
                this.issues = None;
                let pending = this.stage.let_go(cx);
                let task = this.drain_with(pending, cx);
                if let Some(report) = this.on_flush.take() {
                    report(task, cx);
                }
            }));
            heard.push(cx.on_app_quit(|this, cx| {
                let task = this.drain_close(cx);
                async move { task.await }
            }));
        }
        let mut made = Self {
            source,
            known: Known::default(),
            general: general::General::default(),
            issues: None,
            appearance: appearance::Page::new(hidden),
            notices: notices::Page::default(),
            topics: topics::Topics::default(),
            market: market::Market::new(Theme::of(cx).lang, window, cx),
            helping: trouble::Helping::default(),
            safe: backup::Safe::default(),
            carry: carry::Carry::default(),
            reading: Cell::new(0),
            loaded: false,
            panels: Panels::new(window, cx),
            at: pages::ENTRY.into(),
            origin: None,
            trail: trail::Trail::default(),
            undos: Vec::new(),
            undo_stamp: 0,
            arrive: Arrive::default(),
            filled: Arrive::default(),
            turn: Arrive::default(),
            turning: None,
            turn_wait: None,
            stage,
            curves_open: false,
            shelf: Shelf::new(Theme::of(cx).lang, window, cx),
            places: places::Places::new(Theme::of(cx).lang, window, cx),
            shortcuts: shortcuts::Shortcuts::new(Theme::of(cx).lang, window, cx),
            plugin_form: changes::PluginForm::new(&form, None, window, cx),
            actions: changes::Actions::default(),
            beside: plugin_beside::Beside::new(window, cx),
            command_keys: command_keys::State::default(),
            form,
            rows: Vec::new(),
            bare: true,
            scroll: ScrollHandle::new(),
            pending_scroll: None,
            wanted: None,
            later: None,
            touched: cx.new(|cx| Table::new(TableSpec { sort: plugin_trail::sorted_first(), ..TableSpec::default() }, cx)),
            worn: themes::History::default(),
            dresses: Vec::new(),
            original_radius: 0.0,
            comparing: false,
            tried: None,
            open_apps: open_apps::OpenApps::default(),
            busy: HashMap::new(),
            problem: None,
            changes: 0,
            plugin_edit,
            asking: Task::ready(()),
            writes: Arc::default(),
            writing: Task::ready(()).shared(),
            flushed_secrets: false,
            flushing: None,
            on_flush: None,
            window: window.window_handle(),
            ground: ground
                .and_then(|id| Ground::find(&id))
                .unwrap_or_default(),
            kept,
            sides,
            is_drawer_out: false,
            options: false,
            asking_quit: false,
            sizes,
            heading: None,
            glider: None,
            _heard: heard,
        };
        if !hidden {
            made.observe_saves(window, cx);
            made.observe_restoration(window, cx);
        }
        made.shelf.sort = made.kept.get(plugins::SORTED).ok().flatten().unwrap_or_default();
        made.market.sort = made.kept.get(market::SORTED).ok().flatten().unwrap_or_default();
        made.shelf.view = made.kept.get(plugins::views::PLUGIN_VIEW).ok().flatten().unwrap_or_default();
        made.shelf.group = made.kept.get(plugins::views::PLUGIN_GROUP).ok().flatten().unwrap_or_default();
        made.market.view = made.kept.get(plugins::views::MARKET_VIEW).ok().flatten().unwrap_or_default();
        made.market.group = made.kept.get(plugins::views::MARKET_GROUP).ok().flatten().unwrap_or_default();
        made.stage.tour_off = made.kept.get(demo::TOUR_OFF).ok().flatten().unwrap_or_default();
        made.stage.load_layouts(&made.kept);
        made.turn_stage(window, cx);
        made.tour(window, cx);
        made.reload(cx);
        made
    }

    pub fn reload(&self, cx: &Context<Self>) {
        self.read(cx).detach();
    }

    fn read(&self, cx: &Context<Self>) -> Task<()> {
        let (source, asked, window) = (Arc::clone(&self.source), self.changes, self.window);
        let kept = self.kept.clone();
        let writing = self.writing.clone();
        let request = self.reading.get() + 1;
        self.reading.set(request);
        self.appearance.begin_read();
        self.worn.begin_read();
        cx.spawn(async move |this, cx| {
            writing.await;
            let (known, bar_error, bar_layouts) = cx.background_spawn(async move {
                (Known::read(&*source).checked(&kept), source.island().1.is_some(), home::load_layouts(&kept))
            }).await;
            let _ = window.update(cx, |_, window, cx| {
                this.update(cx, |this, cx| {
                    if request != this.reading.get() {
                        return;
                    }
                    if this.changes != asked {
                        this.reload(cx);
                        return;
                    }
                    this.stage.set_layouts(bar_layouts);
                    if this.stage.original.is_none() {
                        this.stage.original = Some(known.look.shown.clone());
                        this.original_radius = known.island.corner_radius;
                    }
                    this.general.reloaded(&known);
                    if let Some(review) = &mut this.issues {
                        review.read(&known);
                    }
                    this.appearance.reloaded(&known.look);
                    this.notices.reloaded(&known.notices);
                    this.plugin_edit.reloaded(request, &this.known, &known);
                    this.actions.reloaded(&known.facts);
                    let before = std::mem::replace(&mut this.known, known);
                    this.known.same_draft(&before);
                    if !std::mem::replace(&mut this.loaded, true) {
                        this.filled.start(0.0, cx);
                    }
                    this.plugin_form.reloaded(cx);
                    this.leave_gone_plugin(window, cx);
                    this.home_reloaded(bar_error, window, cx);
                    this.themes_reloaded(cx);
                    if this.stage.touring().is_some() && this.quiet_preview(cx) {
                        this.end_act(window, cx);
                    }
                    this.tour(window, cx);
                    this.prepare_appearance(window, cx);
                    this.fill(window, cx);
                    this.fill_trail(cx);
                    this.panels.look_again(&this.known, cx);
                    this.restore_scroll(cx);
                    this.arrive_at_target(window, cx);
                    this.read_permissions(request, window, cx);
                })
            });
        })
    }

    fn parent(&self) -> Option<&'static str> {
        self.origin.or_else(|| pages::above(&self.at))
    }

    pub fn go(&mut self, to: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.later = None;
        let (from, origin) = (self.parent(), self.origin);
        let before = from.map_or_else(|| self.at.clone(), SharedString::from);
        let parent = if self.at == to { from } else { pages::above(&to) };
        let after = parent.map_or_else(|| to.clone(), SharedString::from);
        let stays = pages::is_tab(&self.at) && pages::is_tab(&to);
        if self.at != to {
            self.options = false;
            self.close_review(cx);
            if self.at == pages::HOME {
                self.leave_home(window, cx);
            }
            let depth = |page: &str, top: &str| f32::from(u8::from(!pages::is_tab(page) && page != top));
            let deeper = depth(&to, &after) - depth(&self.at, &before);
            self.send_typed(window, cx);
            self.stage.opacity = None;
            self.stage.dimmed = false;
            self.stage.compare = false;
            if !pages::is_look(&to) {
                self.stage.backdrop = 0;
            }
            self.appearance.leave();
            self.worn.leave(&mut self.known.theme);
            self.show_tried(None, cx);
            self.end_act(window, cx);

            self.leave_topic(stays);
            self.stage.drop_pull(cx);
            self.pending_scroll = None;
            self.wanted = None;
            self.origin = parent.filter(|&page| self.at == page);
            self.turned(&to, cx);
            let goes_in = pages::above(&to) == Some(self.at.as_ref());
            let offset = self.trail.hold(&self.at, &to, self.scroll.offset().y, goes_in);
            let is_deep = [&self.at, &to].into_iter().any(|page| pages::is_deep(page));
            let left = std::mem::replace(&mut self.at, to);
            self.enter_shortcuts(&self.at.clone(), &left, window, cx);
            if !stays || is_deep {
                self.trail.left((left, origin));
            }
            if !stays {
                self.worn.clear();
                self.left_page();
            }
            self.restoration_page(cx);
            self.look_at_apps(window, cx);
            self.problem = None;
            if !stays {
                self.arrive.start(deeper, cx);
            }
            self.stage.stays = stays;
            self.scroll = ScrollHandle::new();
            if let Some(offset) = offset {
                self.scroll.set_offset(point(px(0.0), offset));
            }
            if self.at == pages::HOME {
                self.sync_home(window, cx);
            }
            self.fill(window, cx);
            self.fill_trail(cx);
            self.watch_topic(window, cx);
            if self.loaded && (pages::is_notices(&self.at) || pages::is_look(&self.at)) {
                self.reload(cx);
            }
            self.tour(window, cx);
            cx.notify();
        }
        if before != after {
            self.shelf.reset(window, cx);
        }
        self.panels.point(&self.at, &after, cx);
    }

    pub(super) fn enter(&mut self, to: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.shelf.peeking = false;
        self.market.peeking = false;
        if pages::plugin_of(&self.at).is_some() && self.parent() == Some(crate::pages::LAYOUT) && to == crate::pages::LAYOUT {
            self.places.back(window, cx);
        } else if let Some(plugin) = pages::plugin_of(&self.at).filter(|_| self.parent() == Some(to.as_ref())) {
            self.shelf.return_to(plugin, window, cx);
        } else {
            window.blur(cx);
        }
        self.go(to, window, cx);
    }

    fn look_for(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sides.update(cx, |sides, cx| {
            if !sides.is_open() {
                sides.toggle(cx);
            }
        });
        self.show(Panel::Search, window, cx);
    }

    fn search_button(&self, on_right: bool, lang: Lang, cx: &Context<Self>) -> StripButton {
        let this = cx.entity().downgrade();
        StripButton::icon(("look-for", usize::from(on_right)), Word::Search.shared(lang), "search").tip(format!("{} {}", Word::Search.text(lang), keys::drawn(keys::FIND))).on_press(move |window, cx| {
            let _ = this.update(cx, |this, cx| this.look_for(window, cx));
        })
    }

    pub(super) fn land(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sides.update(cx, |sides, cx| sides.close_drawer(cx)) {
            self.is_drawer_out = false;
            window.blur(cx);
        }
    }

    fn up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(above) = self.parent().filter(|_| pages::has_above(&self.at)) {
            self.enter(above.into(), window, cx);
            cx.stop_propagation();
        }
    }

    fn back_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (key, held) = (event.keystroke.key.as_str(), event.keystroke.modifiers);
        if key == "escape" && !held.modified() && editor_focus(window, cx) != EditorFocus::Composing && self.sides.update(cx, |sides, cx| sides.close_drawer(cx)) {
            cx.stop_propagation();
            return;
        }
        if key == "escape" && !held.modified() && editor_focus(window, cx) != EditorFocus::Composing && self.leave_search(window, cx) {
            cx.stop_propagation();
            return;
        }
        if matches!(key, "enter" | "space") && !held.modified() && !event.is_held && self.is_drawer_out && self.panels.is_in_list(window, cx) {
            self.land(window, cx);
            cx.stop_propagation();
            return;
        }
        let command = if cfg!(target_os = "macos") { held.platform } else { held.control };
        if command && held.number_of_modifiers() == 1 && key.eq_ignore_ascii_case("z")
            && !event.is_held && !window.default_prevented() && !cx.has_active_drag() && !DragOut::is_on(cx)
            && !self.asking_quit && !self.options && !self.sides.read(cx).is_drawer_open()
            && pages::is_tab(&self.at) && self.tab_undoable()
            && matches!(editor_focus(window, cx), EditorFocus::Floor | EditorFocus::Control)
        {
            self.undo_tab(window, cx);
            cx.stop_propagation();
            return;
        }
        if self.window_key(event, window, cx) {
            cx.stop_propagation();
            return;
        }
        let back = held.number_of_modifiers() == 1 && (key == "[" && held.platform || key == "left" && held.alt);
        let ahead = held.number_of_modifiers() == 1 && (key == "]" && held.platform || key == "right" && held.alt);
        let escape = key == "escape" && !held.modified();
        if !(back || ahead || escape) || event.is_held || window.default_prevented() || cx.has_active_drag() || DragOut::is_on(cx) {
            return;
        }
        let focus = editor_focus(window, cx);
        if focus == EditorFocus::Composing || escape && !matches!(focus, EditorFocus::Floor | EditorFocus::Control) {
            return;
        }
        if escape {
            self.up(window, cx);
        } else {
            self.step(back, window, cx);
        }
    }

    pub const fn ground(&self) -> Ground {
        self.ground
    }

    pub fn wear(&mut self, ground: Ground, cx: &mut Context<Self>) {
        if self.ground == ground {
            return;
        }
        self.ground = ground;
        self.keep(GROUND, ground.id(), cx);
        cx.notify();
    }

    fn keep(
        &mut self,
        part: &'static str,
        value: impl Serialize + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let kept = self.kept.clone();
        let write = move |_: &dyn Source| kept.set(part, &value).map(|()| None).map_err(|error| error.to_string());
        self.send(Box::new(write), cx);
    }

    fn page(&mut self, theme: &Rc<Theme>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let cards = &self.known.facts.cards;
        match self.at.as_ref() {
            page if pages::is_tab(page) => return self.home(theme, window, cx),
            pages::PLUGIN_LIST => return self.plugin_list(lang, window, cx),
            crate::pages::MARKET if self.loaded && self.market.splits(self.shelf.width) => return self.market_split(theme, cx),
            _ => {}
        }
        let Some(plugin) = pages::plugin_of(&self.at) else {
            return self.body(theme, cx);
        };
        let card = cards.iter().find(|card| card.plugin == plugin);
        let settings = if self.bare && self.loaded {
            self.beside.is_bare().then(|| Text::plain("none", Word::NoPluginSettings.shared(lang)).paint(Tone::Dim).into_any_element())
        } else {
            Some(Form::in_scroll(&self.form, &self.scroll).into_any_element())
        };
        let latest = self.topic_feedback(theme, cx);
        let bottom = if latest.is_some() { theme.space(Size::S) } else { unit(SideShell::INSET) };
        let page = div()
            .id("page")
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(
                div().px(unit(SideShell::INSET)).pt(unit(body::TOP)).pb(bottom).child(div()
                    .w_full()
                    .max_w(unit(body::FORM_WIDTH))
                    .mx_auto()
                    .flex()
                    .flex_col()
                    .gap(unit(14.0))
                    .children(card.map(|card| Stack::new("head").fill(Fill::Card).padded(Size::L).child(self.plugin_head(card, lang, cx))))
                    .children(card.and_then(|card| self.plugin_news(card, theme, cx)))
                    .children(card.and_then(|card| Self::plugin_off(card, theme)).filter(|_| !self.bare))
                    .children(settings)
                    .children(self.plugin_beside())
                    .children(card.map(|card| self.plugin_about(card, theme, cx)))),
            );
        let page = div().size_full().flex().flex_col().child(page).children(latest.map(body::docked));
        let beside_list = self.parent() == Some(pages::PLUGIN_LIST);
        let shown = match beside_list.then(|| self.plugin_side(lang, window, cx)).flatten() {
            Some(side) => div().size_full().flex().child(side).child(div().flex_1().min_w_0().h_full().child(page)).into_any_element(),
            None => page.into_any_element(),
        };
        if beside_list {
            let measure = div()
                .absolute()
                .inset_0()
                .px(unit(SideShell::INSET))
                .child(div().relative().size_full().max_w(unit(body::FORM_WIDTH)).mx_auto().child(self.shelf.measure(cx)));
            div().relative().size_full().child(measure).child(shown).into_any_element()
        } else {
            shown
        }
    }
}

impl Render for FreshSettings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        self.prepare_restoration(theme.lang, window, cx);
        if self.panels.speak(&self.known, window, cx) {
            window.set_window_title(Word::Settings.text(theme.lang));
            self.shelf.speak(theme.lang, window, cx);
            self.places.speak(theme.lang, window, cx);
            self.shortcuts.speak(theme.lang, window, cx);
            self.market.speak(theme.lang, window, cx);
            self.translate_home(window, cx);
            self.fill(window, cx);
            self.fill_trail(cx);
        }
        let capsules = [false, true].map(|on_right| self.panels.capsule(on_right, cx));
        self.panels.undo_keys = self.undo_keys(undo::UndoOf::Restore, cx);
        let sidebar = self.panels.sidebar(window, cx);
        let rail = self.panels.rail(&self.sides, cx);
        let this = cx.entity().downgrade();
        let mut trail = pages::trail(&self.at, &self.known.facts.cards, theme.lang, &self.panels.layout);
        if let Some(origin) = self.origin.filter(|origin| !pages::is_tab(origin)) && let Some(parent) = trail.get_mut(1) && parent.0 != origin {
            *parent = (origin.into(), pages::title(origin, &self.known.facts.cards, theme.lang, &self.panels.layout));
        }
        let trail = trail.into_iter().fold(Crumbs::new("trail", Word::Whereabouts.shared(theme.lang)), |made, (id, label)| made.crumb(id, label));
        let trail = trail.on_pick(move |id, window, cx| {
            let id = if id == pages::HOME { pages::ENTRY.into() } else { id };
            let _ = this.update(cx, |this, cx| this.enter(id, window, cx));
        });
        let (close, lang) = (cx.entity().downgrade(), theme.lang);
        let problem = self.problem.as_ref().map(|problem| {
            let words = Stack::new("words").gap(Size::Xs)
                .child(Text::plain("problem", problem.what.clone()).paint(if problem.is_note { Tone::Plain } else { Tone::Danger }).bold(true))
                .child(Text::plain("why", problem.why.clone()).size(Size::S).paint(Tone::Dim).lines(3).selectable(true));
            let said = format!("{}. {}", problem.what, problem.why);
            let dismiss = Button::icon_only("dismiss", "x", Word::BarClose.shared(lang)).size(Size::S).style(ButtonStyle::Ghost).on_press(move |_, cx| {
                let _ = close.update(cx, |this, cx| {
                    this.problem = None;
                    cx.notify();
                });
            });
            div().id("problem").role(if problem.is_note { Role::Status } else { Role::Alert }).aria_label(said).flex_none().w_full().px(unit(SideShell::INSET)).pt(theme.space(Size::L))
                .flex().items_center().gap(theme.space(Size::S)).child(div().flex_1().min_w_0().child(words)).child(dismiss)
        }).or_else(|| self.plugin_feedback(lang, cx).map(|message| {
            let words = message.size(Size::S).paint(Tone::Danger).lines(3);
            div().id("plugin-feedback").flex_none().px(unit(SideShell::INSET)).pt(theme.space(Size::L)).child(words)
        }));
        let sheet = Rc::new(theme.on_sheet(self.ground));
        let is_tab = pages::is_tab(&self.at);
        if self.comparing != self.stage.compare {
            self.comparing = self.stage.compare;
            self.preview_corner(cx);
        }
        let theme_feedback = if is_tab && self.loaded { self.theme_feedback(&sheet, cx) } else { None };
        let mut content = self.page(&sheet, window, cx);
        if !is_tab {
            content = self.filled.dress(window, cx)(div()).size_full().child(content).into_any_element();
        }
        let page = self.arrive.dress(window, cx)(div()).flex_1().min_h_0().w_full().child(content);
        let (read, picked, lang) = (cx.entity().downgrade(), cx.entity().downgrade(), theme.lang);
        let next = picked.clone();
        let menu = move |window: &mut Window, cx: &mut App| {
            let made = read.update(cx, |this, cx| this.size_menu(lang, window, cx));
            made.unwrap_or_default()
        };
        let sizes = MenuButton::new("size", menu)
            .in_the_strip()
            .icon("two-corners")
            .name(Word::SizeName.shared(lang))
            .tip(self.size_tip(lang, window))
            .on_press(move |window, cx| {
                let _ = next.update(cx, |this, cx| this.next_size(window, cx));
            })
            .on_pick(move |id, window, cx| {
                let _ = picked.update(cx, |this, cx| this.size_picked(&id, window, cx));
            });
        let ground = self.ground_button(lang, cx);
        let review = self.review_entry(&sheet, cx);
        let shell = SideShell::new(&self.sides, self.ground)
            .appearance(self.panels.layout.style)
            .keys(keys::drawn(keys::SIDE))
            .strip(Strip::new().right(sizes).right(ground))
            .tabs(Panels::wide(), capsules)
            .trail(div().flex().items_center().min_w_0().children(self.steps(theme.lang, cx)).child(trail))
            .when_shut([false, true].map(|on_right| self.search_button(on_right, lang, cx)))
            .sidebar(Word::Pages.shared(theme.lang), sidebar)
            .rail(rail)
            .sheet(div().size_full().flex().flex_col().children(review).children(problem).children(theme_feedback).child(page).child(self.quit_dialog(lang, cx)));
        div()
            .id("fresh-settings")
            .size_full()
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Back), cx.listener(|this, _, window, cx| this.step(true, window, cx)))
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Forward), cx.listener(|this, _, window, cx| this.step(false, window, cx)))
            .on_key_down(cx.listener(Self::back_key))
            .on_action(|_: &CloseWindow, window, _| window.remove_window())
            .on_action(|_: &MinimizeWindow, window, _| window.minimize_window())
            .on_action(|_: &ZoomWindow, window, _| window.zoom_window())
            .child(stage(theme, shell))
    }
}

pub fn open_fresh(
    opened: OpenFresh,
    cx: &mut App,
) -> Task<gpui::Result<WindowHandle<FreshSettings>>> {
    let sizes = Sizes::load(&opened.kept);
    let (bounds, display_id) = sizes.first(cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        display_id,
        ..window_options(cx)
    };
    cx.open_window(options, move |window, cx| {
        cx.new(|cx| {
            let stage = Stage::new(opened.island.as_ref(), false, window, cx);
            FreshSettings::with_stage(opened, false, stage, sizes, window, cx)
        })
    })
}

fn window_options(cx: &App) -> WindowOptions {
    let (x, y) = Strip::LIGHTS_AT;
    WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(Word::Settings.shared(Theme::of(cx).lang)),
            appears_transparent: cfg!(target_os = "macos"),
            traffic_light_position: Some(point(px(x), px(y))),
        }),
        app_owns_titlebar_drag: true,
        window_min_size: Some(size(px(LEAST.0), px(LEAST.1))),
        ..WindowOptions::default()
    }
}
