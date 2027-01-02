mod adjust;
#[cfg(test)]
mod adjust_button;
mod drop_files;
pub(super) mod glance;
mod menu_source;
#[cfg(test)]
mod motion_tests;
mod reveal;
mod save;

use std::{
    collections::BTreeSet,
    path::PathBuf,
    rc::{Rc, Weak},
    sync::{self, Arc},
};

use app_kernel::{Kernel, Plugin, Preferences, Status, SwitchSnapshot, Why};
use app_kit::icon::IconSource;
use app_shell_core::board::{layout::Layout, old::OldBoard, size::WidgetSize};
use app_shell_settings::widget_target::Place as WidgetPlace;
use app_shell_ui::{
    HeaderEntry, Island, PageEntry, RetryOffer, Standing,
    board::{Absent, Board, BoardDeed, BoardHost, Piece, WidgetKind, welcome::{Action, Inventory, Welcome}},
    restoration::Subscription,
};
use fuyu_api::{Point, PointEntry};
use futures::channel::mpsc::UnboundedSender;
use gpui::{AnyElement, App, AppContext, Context, Entity, EntityId, IntoElement, ParentElement, Pixels, SharedString, Size, Styled, Window, div};
use serde_json::Value;

pub(super) use save::Report;

use super::{
    bridge::{At, Bridge, Msg},
    faces::Place,
    onboarding::{self, Steps},
    pages::{pictured, standing_for},
};

pub(super) const HOME: &str = "fuyu#home";
pub(super) const ADJUST: &str = "fuyu#adjust";
const PART: &str = "layout";

const USUAL: [(&str, WidgetSize); 29] = {
    use WidgetSize::{L, M, S, W};
    [
        ("today", L),
        ("system-status", S),
        ("battery", S),
        ("countdown", S),
        ("network", S),
        ("pomodoro", S),
        ("streak", S),
        ("year-progress", S),
        ("water", S),
        ("music", M),
        ("next-meeting", M),
        ("lyrics", W),
        ("todos", M),
        ("focus-stats", S),
        ("unread", S),
        ("month-calendar", L),
        ("note", M),
        ("habits", M),
        ("world-clock", S),
        ("session-count", M),
        ("sun", S),
        ("translate", M),
        ("clipboard-recent", M),
        ("shelf", S),
        ("screenshot-recent", S),
        ("launcher", S),
        ("levels", S),
        ("stopwatch", S),
        ("timer", S),
    ]
};

pub(super) type OldLayout = Box<dyn FnOnce() -> Option<String> + Send>;
pub(super) type Subscribe = Box<dyn Fn(sync::Weak<()>) -> Option<Subscription>>;

pub struct Kept {
    layout: Option<Layout>,
    glance: Option<Layout>,
    old: Option<String>,
    done: BTreeSet<String>,
    store: Preferences,
}

pub(super) struct Home {
    pub(super) board: Entity<Board>,
    _owner: Arc<()>,
    save: save::State,
    old: Option<String>,
    chosen: bool,
    pub(super) seen: bool,
    may_open_welcome: bool,
    pub(super) steps: Option<Steps>,
}

struct Shelf {
    bridge: Weak<Bridge>,
    board: EntityId,
    owner: sync::Weak<()>,
    cards: drop_files::Cards,
}

impl Shelf {
    fn new(bridge: Weak<Bridge>, board: EntityId, owner: &Arc<()>) -> Self {
        Self { bridge, board, owner: Arc::downgrade(owner), cards: Default::default() }
    }
}

impl BoardHost for Shelf {
    fn restoration(&self, board: EntityId) -> Option<Subscription> {
        if board != self.board || self.owner.strong_count() == 0 {
            return None;
        }
        let bridge = self.bridge.upgrade()?;
        let subscribe = bridge.restoration.get()?;
        subscribe(self.owner.clone())
    }

    fn widget(&self, piece: &Piece, window: &mut Window, cx: &mut App) -> AnyElement {
        let inside = self.bridge.upgrade().and_then(|bridge| {
            let picture = bridge.faces.borrow().previews.contains(&window.window_handle().window_id());
            if picture && bridge.board().is_none_or(|board| board.entity_id() != window.current_view()) {
                Some(bridge.widget_picture(piece, window, cx).unwrap_or_else(super::preview::missing))
            } else {
                if !picture && window.current_view() == self.board {
                    self.cards.paint(&bridge, piece, window, cx);
                }
                bridge.face_of(&piece.id).map(IntoElement::into_any_element)
            }
        });
        div().size_full().overflow_hidden().children(inside).into_any_element()
    }

    fn face_drawn(&self, piece: &Piece, _: &App) -> bool {
        self.bridge.upgrade().is_some_and(|bridge| bridge.face_drawn(&piece.id))
    }

    fn widget_retry(&self, kind: &WidgetKind, _: &App) -> RetryOffer {
        self.bridge
            .upgrade()
            .filter(|bridge| bridge.board().is_some_and(|board| board.entity_id() == self.board))
            .map_or(RetryOffer::Unavailable, |bridge| bridge.retry_offer(&kind.plugin))
    }

    fn files_dropped(&self, piece: &Piece, paths: Vec<PathBuf>, cx: &mut App) {
        if !paths.is_empty() && let Some(bridge) = self.bridge.upgrade()
            && self.accepts(&bridge, piece, cx)
        {
            bridge.card_dropped(&piece.id, paths);
        }
    }

    fn step(&self, key: &SharedString, window: &mut Window, cx: &mut App) -> AnyElement {
        match self.bridge.upgrade() {
            Some(bridge) => bridge.step_view(key, window, cx),
            None => div().into_any_element(),
        }
    }

    fn told(&self, deed: BoardDeed, cx: &mut App) {
        if let Some(bridge) = self.bridge.upgrade()
            && bridge.board().is_some_and(|board| board.entity_id() == self.board)
        {
            if let BoardDeed::Showing(pieces) = &deed {
                self.cards.showing(&bridge, pieces, cx);
            }
            bridge.board_told(deed, cx);
        }
    }
}

pub(super) fn keep(file: PathBuf, old: OldLayout, inbox: UnboundedSender<Msg>, cx: &mut App) {
    cx.background_spawn(async move {
        let (store, trouble) = Preferences::open(file);
        if trouble.is_some() {
            log::warn!("plugins: the home board could not be read in full");
        }
        let layout = store.get::<Layout>(PART).inspect_err(|_| log::warn!("plugins: invalid home layout")).ok().flatten();
        let glance = store.get::<Layout>(glance::PART).inspect_err(|_| log::warn!("plugins: invalid glance layout")).ok().flatten();
        let old = if layout.is_none() { old() } else { None };
        let done = store.get(onboarding::PART).inspect_err(|_| log::warn!("plugins: invalid finished setup steps")).ok().flatten().unwrap_or_default();
        if inbox.unbounded_send(Msg::Kept(Box::new(Kept { layout, glance, old, done, store }))).is_err() {
            log::debug!("plugins: the home host closed while loading");
        }
    })
    .detach();
}

fn owned(old: &str) -> Option<(String, String)> {
    app_migrate::widgets::owner(old).map(|(plugin, widget)| (plugin.to_owned(), widget.to_owned()))
}

fn first_layout(old: Option<&str>, kinds: &[WidgetKind]) -> Layout {
    let carried = old.and_then(|text| serde_json::from_str::<OldBoard>(text).ok()).and_then(|board| board.layout(owned));
    carried.unwrap_or_else(|| {
        let wanted = USUAL.iter().filter_map(|(old, size)| app_migrate::widgets::owner(old).map(|(plugin, widget)| (plugin, widget, *size)));
        Layout::filled(wanted, |plugin, widget| {
            let kind = kinds.iter().find(|kind| kind.plugin == plugin && kind.widget == widget)?;
            Some(kind.offered().to_vec())
        })
    })
}

fn sizes(point: &PointEntry) -> Vec<WidgetSize> {
    let named = point.extra.get("sizes").and_then(Value::as_array).into_iter().flatten();
    named.filter_map(Value::as_str).filter_map(WidgetSize::named).collect()
}

fn inventory(plugins: &[Plugin]) -> Inventory {
    if plugins.is_empty() {
        Inventory::None
    } else if plugins.iter().all(|one| matches!(one.status, Status::Off { why: None | Some(Why::User | Why::Paused) })) {
        Inventory::Disabled
    } else if plugins.iter().all(|one| matches!(one.status, Status::Off { .. } | Status::Broken { .. })) {
        Inventory::Broken
    } else {
        Inventory::Active
    }
}

impl Bridge {
    pub(crate) fn on_restoration(&self, subscribe: impl Fn(sync::Weak<()>) -> Option<Subscription> + 'static) {
        self.restoration.get_or_init(|| Box::new(subscribe));
    }

    fn new_home(&self, window: &mut Window, cx: &mut App) -> Home {
        let owner = Arc::new(());
        let board = cx.new(|cx| {
            let host = Rc::new(Shelf::new(self.me.clone(), cx.entity_id(), &owner));
            let mut board = Board::new(host, Layout::default(), window, cx);
            board.set_shown(false, cx);
            board
        });
        let save = save::State::new(board.entity_id(), PART);
        Home { board, _owner: owner, save, old: None, chosen: false, seen: false, may_open_welcome: false, steps: None }
    }

    #[cfg_attr(test, allow(dead_code))]
    pub fn begin_home(&self, send: impl Fn(Action) + 'static, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        let mut home = self.new_home(window, cx);
        island.bind_home_motion(&home.board, cx);
        home.board.update(cx, |board, _| board.on_welcome(send));
        home.may_open_welcome = true;
        *self.home.borrow_mut() = Some(home);
        island.set_pages(vec![self.home_entry()], cx);
    }

    #[cfg_attr(test, allow(dead_code))]
    pub fn welcome(&self, welcome: Welcome, cx: &mut App) {
        if let Some(board) = self.board() {
            board.update(cx, |board, cx| board.welcome(welcome, cx));
        }
        self.sync_step(cx);
    }

    #[cfg_attr(test, allow(dead_code))]
    pub fn open_home(&self, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        self.take_welcome_open();
        island.open_at(Some(HOME), app_shell_core::open::session::OpenedBy::Click, window, cx);
    }

    pub(super) fn kept(&self, kept: Kept, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        let Kept { layout, glance, old, done, store } = kept;
        self.begin_glance(glance, store.clone(), island.glance_room(), window, cx);
        let mut home = self.home.take().unwrap_or_else(|| self.new_home(window, cx));
        island.bind_home_motion(&home.board, cx);
        if !home.chosen && (!home.save.ready() || !home.board.read(cx).is_editing()) {
            home.chosen = layout.is_some();
            home.old = old;
            home.board.update(cx, |board, cx| board.set_layout(layout.unwrap_or_default(), cx));
        }
        home.steps = Some(Steps { done, store: store.clone() });
        home.save.start(store, self, cx);
        *self.home.borrow_mut() = Some(home);
        self.book(island, cx);
    }

    pub(super) fn board(&self) -> Option<Entity<Board>> {
        self.home.borrow().as_ref().map(|home| home.board.clone())
    }

    fn kinds(&self, plugins: &[(Plugin, SwitchSnapshot)]) -> Vec<WidgetKind> {
        let locale = self.locale();
        let mut kinds = Vec::new();
        for (plugin, target) in plugins {
            let (Some(standing), Some(manifest)) = (standing_for(&plugin.status, target), &plugin.manifest) else { continue };
            let assets = self.svgs.of(plugin);
            let replaced = matches!(plugin.status, Status::Updating | Status::Starting);
            for point in manifest.points.iter().filter(|point| point.kind == Point::Widget) {
                let at = At::new(&plugin.id, Point::Widget, &point.id);
                let drawn = replaced && self.has_widget(&at);
                kinds.push(WidgetKind {
                    plugin: plugin.id.to_string().into(),
                    widget: point.id.clone().into(),
                    title: point.title.get(locale).to_owned().into(),
                    maker: manifest.title.get(locale).to_owned().into(),
                    icon: pictured(&assets, point.icon.as_deref().unwrap_or(&manifest.icon)),
                    sizes: sizes(point),
                    standing: if drawn { Standing::Ready } else { standing },
                    settings: point.extra.get("settings").and_then(Value::as_bool).unwrap_or(false),
                });
            }
        }
        kinds
    }

    fn absent(&self, plugins: &[(Plugin, SwitchSnapshot)]) -> Absent {
        let locale = self.locale();
        let mut names = std::collections::BTreeMap::new();
        for (plugin, _) in plugins.iter().filter(|(plugin, target)| standing_for(&plugin.status, target).is_none()) {
            let Some(manifest) = &plugin.manifest else { continue };
            for point in manifest.points.iter().filter(|point| point.kind == Point::Widget) {
                names.insert((plugin.id.to_string(), point.id.clone()), point.title.get(locale).to_owned().into());
            }
        }
        Absent { names, unnamed: if self.chinese.get() { "组件" } else { "Widget" }.into() }
    }

    #[cfg(test)]
    pub(super) fn furnish(&self, kernel: &Arc<Kernel>, plugins: &[Plugin], pages: &mut Vec<PageEntry>, headers: &mut Vec<HeaderEntry>, cx: &mut App) {
        let switches = kernel.plugins_with_switches();
        let paired: Vec<_> = plugins
            .iter()
            .filter_map(|plugin| {
                let (_, target) = switches.iter().find(|(one, _)| one.id == plugin.id)?;
                Some((plugin.clone(), target.clone()))
            })
            .collect();
        self.retries.borrow_mut().sync(&paired, self.locale());
        self.furnish_with(kernel, &paired, plugins, pages, headers, cx);
    }

    pub(super) fn furnish_with(&self, kernel: &Arc<Kernel>, paired: &[(Plugin, SwitchSnapshot)], plugins: &[Plugin], pages: &mut Vec<PageEntry>, headers: &mut Vec<HeaderEntry>, cx: &mut App) {
        let kinds = self.kinds(paired);
        self.note_hidden_widgets(plugins);
        self.furnish_desktop(&kinds, cx);
        self.resume_desktop(plugins, cx);
        let found = self.home.borrow().as_ref().map(|home| (home.board.clone(), home.chosen, home.old.clone(), home.save.ready()));
        let Some((board, chosen, old, ready)) = found else { return };
        pages.push(self.home_entry());
        pages.extend(self.glance_entry());
        self.furnish_glance(&kinds, cx);
        if !ready {
            return;
        }
        let first = (!chosen).then(|| first_layout(old.as_deref(), &kinds));
        let check = menu_source::check(&self.me, board.entity_id(), kernel, plugins);
        board.update(cx, |board, cx| {
            board.inventory(inventory(plugins), chosen, cx);
            board.set_absent(self.absent(paired), cx);
            board.set_kinds_checked(kinds, check, cx);
            if let Some(first) = first.filter(|_| !board.is_editing()) {
                board.set_layout(first, cx);
            }
        });
        headers.push(HeaderEntry { key: ADJUST.into(), plugin: SharedString::default(), pages: vec![HOME.into()] });
        self.sync_step_of(plugins, cx);
    }

    pub(super) fn home_entry(&self) -> PageEntry {
        PageEntry {
            key: HOME.into(),
            plugin: SharedString::default(),
            title: if self.chinese.get() { "首页" } else { "Home" }.into(),
            icon: IconSource::Name("house".into()),
            rank: Some(i32::MIN),
            height: None,
            takes_files: false,
            standing: Standing::Ready,
        }
    }

    pub(super) fn home_page(&self, size: Size<Pixels>, cx: &mut App) -> AnyElement {
        let board = self.board();
        if let Some(board) = &board {
            board.update(cx, |board, cx| board.set_room(size.map(f32::from), cx));
        }
        div().w(size.width).h(size.height).children(board).into_any_element()
    }

    pub(super) fn home_seen(&self, seen: bool, cx: &mut App) {
        if let Some(home) = self.home.borrow_mut().as_mut() {
            if seen && !home.seen {
                home.save.retry(&self.inbox, cx);
            }
            home.seen = seen;
        }
        if let Some(board) = self.board() {
            board.update(cx, |board, cx| board.set_shown(seen, cx));
        }
        self.sync_step(cx);
    }

    pub(super) fn adjust_button(&self, window: &Window, cx: &App) -> AnyElement {
        let preview = super::preview::in_settings(window)
            || self.faces.borrow().previews.contains(&window.window_handle().window_id());
        Board::adjust_button("fuyu-adjust", self.board().as_ref(), preview, adjust::press(self), cx)
    }

    pub(super) fn board_told(&self, deed: BoardDeed, cx: &mut App) {
        match deed {
            BoardDeed::Changed(layout) => {
                self.retain_previews(&layout);
                self.keep_faces(Place::Home, |id| layout.item(id).is_some());
                if let Some(home) = self.home.borrow_mut().as_mut() {
                    home.chosen = true;
                    home.save.change(layout, &self.inbox, cx);
                }
                self.check_card_pages(cx);
            }
            BoardDeed::Showing(pieces) => self.showing(Place::Home, pieces, cx),
            BoardDeed::Editing(editing) => {
                drop(self.inbox.unbounded_send(Msg::Editing(editing)));
                self.sync_step(cx);
            }
            BoardDeed::StepDone { key } => self.step_done(&key, cx),
            BoardDeed::Retry { plugin } => self.retry(plugin.to_string(), cx),
            BoardDeed::Settings { id } => self.widget_settings(WidgetPlace::Home, &id, cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offered() -> Vec<WidgetKind> {
        let kind = |(plugin, widget): (String, String)| WidgetKind {
            plugin: plugin.into(),
            widget: widget.into(),
            title: SharedString::default(),
            maker: SharedString::default(),
            icon: IconSource::Name("house".into()),
            sizes: Vec::new(),
            standing: Standing::Ready,
            settings: false,
        };
        ["launcher", "levels"].into_iter().filter_map(owned).map(kind).collect()
    }

    fn widgets(old: Option<&str>) -> Vec<String> {
        first_layout(old, &offered()).items.into_iter().map(|item| item.widget).collect()
    }

    #[test]
    fn the_usual_widgets_are_for_a_user_without_an_old_board_and_not_for_one_who_emptied_it() {
        assert_eq!(widgets(None), ["quick", "levels"]);
        assert_eq!(widgets(Some("not json")), ["quick", "levels"]);
        assert_eq!(widgets(Some(r#"{"version":1,"panels":[]}"#)), ["quick", "levels"]);
        assert!(widgets(Some(r#"{"version":1,"panels":[{"id":"fuyu","items":[]}]}"#)).is_empty());
        let carried = r#"{"version":1,"panels":[{"id":"fuyu","items":[{"widget":"levels","size":"s"},{"widget":"battery","size":"m"}]}]}"#;
        assert_eq!(widgets(Some(carried)), ["levels"]);
    }

    struct Preview(Entity<Board>, Option<EntityId>);

    impl gpui::Render for Preview {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let picture = Board::picture_of(&self.0, gpui::size(300.0, 160.0), window, cx);
            self.1 = Some(picture.entity_id());
            picture
        }
    }

    #[gpui::test]
    fn only_the_owning_board_can_subscribe_even_when_a_picture_keeps_its_host(cx: &mut gpui::TestAppContext) {
        use app_shell_ui::restoration::{Notice, State};
        use futures::{StreamExt, stream};

        cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
        let (bridge, _) = Bridge::new(true);
        let host = bridge.clone();
        let island = cx.add_window(move |_, _| {
            Island::new(host, Default::default(), Default::default(), app_shell_ui::Room { width: 1000.0, height: 700.0 })
        });
        bridge.on_restoration(|_| Some(Subscription {
            initial: Notice { state: State::Starting, confirm: None, skip: None },
            changes: stream::empty().boxed(),
        }));
        let rebuild = |cx: &mut gpui::TestAppContext| {
            island.update(cx, |island, window, cx| bridge.begin_home(|_| {}, island, window, cx)).unwrap();
            let here = bridge.home.borrow();
            let home = here.as_ref().unwrap();
            let shelf = Shelf::new(bridge.me.clone(), home.board.entity_id(), &home._owner);
            (home.board.clone(), shelf)
        };
        let (real, old) = rebuild(cx);
        let shown = real.clone();
        let preview = cx.add_window(move |_, _| Preview(shown, None));
        cx.run_until_parked();
        let picture = preview.update(cx, |preview, _, _| preview.1.unwrap()).unwrap();
        assert!(old.restoration(real.entity_id()).is_some());
        assert!(old.restoration(picture).is_none());
        let (new, shelf) = rebuild(cx);
        assert!(old.restoration(real.entity_id()).is_none());
        assert!(old.restoration(new.entity_id()).is_none());
        assert!(shelf.restoration(real.entity_id()).is_none());
        assert!(shelf.restoration(new.entity_id()).is_some());
    }
}
