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
mod family;
mod frame;
mod general;
mod granted;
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
mod navigate;
mod notices;
mod open_apps;
mod place;
mod page_card;
mod pages;
mod panels;
mod places;
mod reading;
mod recent;
mod detail;
mod developer;
mod plugin_about;
mod plugin_beside;
mod plugin_trail;
mod plugin_edit;
mod plugins;
mod route;
mod save_issues;
mod shortcuts;
mod size;
mod spelling;
mod themes;
mod topics;
mod trail;
mod toolbar;
mod turning;
mod trouble;
mod try_update;
mod undo;
mod update_dialog;
mod update_words;
mod ways;
mod width;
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
    Arrive, Ground, Theme, form::{Form, FormSpec}, side_shell::{Sides, SidesChanged}, strip::Strip,
    table::{Table, TableSpec},
};
use futures::{FutureExt, future::Shared};
use gpui::{
    AnyWindowHandle, App, AppContext, Context, Entity, ScrollHandle, SharedString,
    Subscription, Task, TitlebarOptions, Window, WindowBounds, WindowHandle, WindowOptions, point, px, size,
};
use serde::{Deserialize, Serialize};

use self::{
    home::Stage, known::Known, panels::Panels, plugins::Shelf, size::{Heading, LEAST, Sizes}, spelling::Spelling,
    width::ListWidth,
};
use crate::{Source, Word, search::text::Spells, writes::Writes};

type FlushCallback = Box<dyn FnOnce(Shared<Task<()>>, &mut App)>;
type PendingScroll = (f32, (usize, f32), (usize, f32));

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
    node: toolbar::NodePanel,
    page: page_card::PagePanel,
    helping: trouble::Helping,
    safe: backup::Safe,
    workshop: developer::Workshop,
    carry: carry::Carry,
    reading: Cell<u64>,
    reads: reading::Reads,
    loaded: bool,
    panels: Panels,
    at: SharedString,
    origin: Option<&'static str>,
    trail: trail::Trail,
    hidden: bool,
    undos: undo::History,
    undo_stamp: u64,
    arrive: plugin_about::PageArrival,
    uninstalls: plugin_about::Uninstalls,
    filled: Arrive,
    turn: Arrive,
    turning: Option<SharedString>,
    turn_wait: Option<Task<()>>,
    stage: Stage,
    curves_open: bool,
    shelf: Shelf,
    list_width: ListWidth,
    spelling: Spelling,
    places: Option<places::Places>,
    shortcuts: shortcuts::Shortcuts,
    form: Entity<Form>,
    form_focus: gpui::FocusHandle,
    locate_focus: Option<route::FocusIntent>,
    locate_pointer: Rc<Cell<u64>>,
    plugin_form: changes::PluginForm,
    actions: changes::Actions,
    command_keys: command_keys::State,
    beside: plugin_beside::Beside,
    rows: Vec<SharedString>,
    bare: bool,
    scroll: ScrollHandle,
    pending_scroll: Option<PendingScroll>,
    wanted: Option<SharedString>,
    pointed_card: Option<(SharedString, Task<()>)>,
    later: Option<route::Later>,
    touched: Entity<Table>,
    worn: themes::History,
    dresses: Vec<themes::Worn>,
    tried: Option<themes::Dress>,
    open_apps: open_apps::OpenApps,
    busy: HashMap<String, bool>,
    problem: Option<changes::Problem>,
    changes: u64,
    plugin_edit: plugin_edit::State,
    writes: Arc<Writes>,
    writing: Shared<Task<()>>,
    flushed_secrets: bool,
    flushing: Option<Shared<Task<()>>>,
    on_flush: Option<FlushCallback>,
    ground: Ground,
    sides: Entity<Sides>,
    options: bool,
    asking_quit: bool,
    sizes: Sizes,
    heading: Option<Heading>,
    glider: Option<app_shell_native::Glider>,
    #[cfg(target_os = "macos")]
    resting: Option<Task<()>>,
    window: AnyWindowHandle,
    _heard: Vec<Subscription>,
}

pub fn worn_ground(kept: &Preferences) -> Ground {
    kept.get::<String>(GROUND).ok().flatten().and_then(|id| Ground::find(&id)).unwrap_or_default()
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
        keys::bind(cx);
        let OpenFresh { source, kept, .. } = opened;
        let ground = worn_ground(&kept);
        let side = kept.get::<Side>(SIDEBAR).ok().flatten().unwrap_or_default();
        sizes.opened(window, cx);
        let sides = cx.new(|cx| Sides::new(side.open, side.on_right, cx));
        let was_drawer_out = Rc::new(Cell::new(false));
        let slid = cx.observe_in(&sides, window, move |this, sides, window, cx| {
            let is_out = sides.read(cx).is_drawer_open();
            if was_drawer_out.replace(is_out) == is_out {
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
        let form = cx.new(|cx| Form::new(FormSpec::default(), cx).sounding(crate::search::text::sounds_like));
        let plugin_edit = plugin_edit::State::new(&form, window, cx);
        let mut heard = vec![
            moved,
            slid,
            cx.observe_window_bounds(window, |this, window, cx| this.sized(window, cx)),
            cx.observe_self(Self::forget_replaced_uninstalls),
        ];
        if !hidden {
            heard.push(cx.observe_window_activation(window, |this, window, cx| {
                this.uninstalls.activation(window.is_window_active(), cx);
                if !window.is_window_active() {
                    this.stop_replay();
                    this.stop_shortcut_listen(window, cx);
                    this.end_act(window, cx);
                    this.stage.drop_pull(cx);
                    this.turn_stage(window, cx);
                    return;
                }
                if this.loaded && this.options {
                    this.read_page_files(cx);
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
            heard.push(cx.on_app_quit(|this, cx| this.drain_close(cx)));
        }
        let spells = Spells::default();
        let mut made = Self {
            source,
            known: Known::opening(),
            general: general::General::default(),
            issues: None,
            appearance: appearance::Page::new(hidden, cx),
            notices: notices::Page::default(),
            topics: topics::Topics::default(),
            market: market::Market::new(&kept, Theme::of(cx).lang, window, cx),
            node: toolbar::NodePanel::default(),
            page: page_card::PagePanel::default(),
            helping: trouble::Helping::default(),
            safe: backup::Safe::default(),
            workshop: developer::Workshop::default(),
            carry: carry::Carry::default(),
            reading: Cell::new(0),
            reads: reading::Reads::default(),
            loaded: false,
            panels: Panels::new(spells.clone(), window, cx),
            at: pages::ENTRY.into(),
            origin: None,
            trail: trail::Trail::default(),
            hidden,
            undos: undo::History::default(),
            undo_stamp: 0,
            arrive: plugin_about::PageArrival::default(),
            uninstalls: plugin_about::Uninstalls::default(),
            filled: Arrive::default(),
            turn: Arrive::default(),
            turning: None,
            turn_wait: None,
            stage,
            curves_open: false,
            shelf: Shelf::new(&kept, Theme::of(cx).lang, window, cx),
            list_width: ListWidth::default(),
            spelling: Spelling::new(spells),
            places: None,
            shortcuts: shortcuts::Shortcuts::new(Theme::of(cx).lang, window, cx),
            plugin_form: changes::PluginForm::new(&form, None, window, cx),
            actions: changes::Actions::default(),
            beside: plugin_beside::Beside::new(window, cx),
            command_keys: command_keys::State::default(),
            form,
            form_focus: cx.focus_handle(),
            locate_focus: None,
            locate_pointer: Rc::default(),
            rows: Vec::new(),
            bare: true,
            scroll: ScrollHandle::new(),
            pending_scroll: None,
            wanted: None,
            pointed_card: None,
            later: None,
            touched: cx.new(|cx| Table::new(TableSpec { sort: plugin_trail::sorted_first(), ..TableSpec::default() }, cx)),
            worn: themes::History::default(),
            dresses: Vec::new(),
            tried: None,
            open_apps: open_apps::OpenApps::default(),
            busy: HashMap::new(),
            problem: None,
            changes: 0,
            plugin_edit,
            writes: Arc::default(),
            writing: Task::ready(()).shared(),
            flushed_secrets: false,
            flushing: None,
            on_flush: None,
            window: window.window_handle(),
            ground,
            kept,
            sides,
            options: false,
            asking_quit: false,
            sizes,
            heading: None,
            glider: None,
            #[cfg(target_os = "macos")]
            resting: None,
            _heard: heard,
        };
        if !hidden {
            made.observe_saves(window, cx);
            made.observe_restoration(window, cx);
        }
        made.stage.tour_off = made.kept.get(demo::TOUR_OFF).ok().flatten().unwrap_or_default();
        made.stage.load_layouts(&made.kept);
        made.turn_stage(window, cx);
        made.tour(window, cx);
        made.reload(cx);
        made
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
            appears_transparent: true,
            traffic_light_position: Some(point(px(x), px(y))),
        }),
        app_owns_titlebar_drag: true,
        window_min_size: Some(size(px(LEAST.0), px(LEAST.1))),
        ..WindowOptions::default()
    }
}
