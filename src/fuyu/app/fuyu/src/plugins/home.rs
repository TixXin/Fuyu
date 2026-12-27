mod save;

use std::{
    path::PathBuf,
    rc::{Rc, Weak},
};

use app_kernel::{Kernel, Plugin, Preferences, Status, Why};
use app_kit::{button::Button, icon::IconSource};
use app_shell_core::board::{layout::Layout, old::OldBoard, size::WidgetSize};
use app_shell_settings::widget_target::Place as WidgetPlace;
use app_shell_ui::{
    HeaderEntry, Island, PageEntry, Standing,
    board::{Board, BoardDeed, BoardHost, Piece, WidgetKind, welcome::{Action, Inventory, Welcome}},
};
use fuyu_api::{Point, PointEntry};
use futures::channel::mpsc::UnboundedSender;
use gpui::{AnyElement, App, AppContext, Context, Entity, EntityId, IntoElement, ParentElement, Pixels, SharedString, Size, Styled, Window, div};
use serde_json::Value;

pub(super) use save::Report;

use super::{
    bridge::{At, Bridge, Msg},
    faces::Place,
    pages::{pictured, standing},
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

pub struct Kept {
    layout: Option<Layout>,
    old: Option<String>,
    store: Preferences,
}

pub(super) struct Home {
    board: Entity<Board>,
    save: save::State,
    old: Option<String>,
    chosen: bool,
    seen: bool,
}

impl Home {
    fn new(board: Entity<Board>) -> Self {
        let save = save::State::new(board.entity_id());
        Self { board, save, old: None, chosen: false, seen: false }
    }
}

struct Shelf(Weak<Bridge>, EntityId);

impl BoardHost for Shelf {
    fn widget(&self, piece: &Piece, window: &mut Window, cx: &mut App) -> AnyElement {
        let inside = self.0.upgrade().and_then(|bridge| {
            let picture = bridge.faces.borrow().previews.contains(&window.window_handle().window_id());
            if picture && bridge.board().is_none_or(|board| board.entity_id() != window.current_view()) {
                Some(bridge.widget_picture(piece, window, cx).unwrap_or_else(super::preview::missing))
            } else {
                bridge.face_of(&piece.id).map(IntoElement::into_any_element)
            }
        });
        div().size_full().overflow_hidden().children(inside).into_any_element()
    }

    fn told(&self, deed: BoardDeed, cx: &mut App) {
        if let Some(bridge) = self.0.upgrade()
            && bridge.board().is_some_and(|board| board.entity_id() == self.1)
        {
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
        let old = if layout.is_none() { old() } else { None };
        if inbox.unbounded_send(Msg::Kept(Box::new(Kept { layout, old, store }))).is_err() {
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
    fn new_board(&self, window: &mut Window, cx: &mut App) -> Entity<Board> {
        cx.new(|cx| {
            let host = Rc::new(Shelf(self.me.clone(), cx.entity_id()));
            let mut board = Board::new(host, Layout::default(), window, cx);
            board.set_shown(false, cx);
            board
        })
    }

    #[cfg_attr(test, allow(dead_code))]
    pub fn begin_home(&self, send: impl Fn(Action) + 'static, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        let board = self.new_board(window, cx);
        board.update(cx, |board, _| board.on_welcome(send));
        *self.home.borrow_mut() = Some(Home::new(board));
        island.set_pages(vec![self.home_entry()], cx);
    }

    #[cfg_attr(test, allow(dead_code))]
    pub fn welcome(&self, welcome: Welcome, cx: &mut App) {
        if let Some(board) = self.board() {
            board.update(cx, |board, cx| board.welcome(welcome, cx));
        }
    }

    #[cfg_attr(test, allow(dead_code))]
    pub fn open_home(&self, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        island.open_at(Some(HOME), app_shell_core::open::session::OpenedBy::Click, window, cx);
    }

    pub(super) fn kept(&self, kept: Kept, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        let Kept { layout, old, store } = kept;
        let mut home = self.home.take().unwrap_or_else(|| Home::new(self.new_board(window, cx)));
        if !home.chosen {
            home.chosen = layout.is_some();
            home.old = old;
            home.board.update(cx, |board, cx| board.set_layout(layout.unwrap_or_default(), cx));
        }
        home.save.start(store, self, cx);
        *self.home.borrow_mut() = Some(home);
        self.book(island, cx);
    }

    pub(super) fn board(&self) -> Option<Entity<Board>> {
        self.home.borrow().as_ref().map(|home| home.board.clone())
    }

    fn kinds(&self, _kernel: &Kernel, plugins: &[Plugin]) -> Vec<WidgetKind> {
        let locale = self.locale();
        let mut kinds = Vec::new();
        for plugin in plugins {
            let (Some(standing), Some(manifest)) = (standing(&plugin.status), &plugin.manifest) else { continue };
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

    pub(super) fn furnish(&self, kernel: &Kernel, plugins: &[Plugin], pages: &mut Vec<PageEntry>, headers: &mut Vec<HeaderEntry>, cx: &mut App) {
        let kinds = self.kinds(kernel, plugins);
        self.furnish_desktop(&kinds, cx);
        let found = self.home.borrow().as_ref().map(|home| (home.board.clone(), home.chosen, home.old.clone(), home.save.ready()));
        let Some((board, chosen, old, ready)) = found else { return };
        pages.push(self.home_entry());
        if !ready {
            return;
        }
        let first = (!chosen).then(|| first_layout(old.as_deref(), &kinds));
        board.update(cx, |board, cx| {
            board.inventory(inventory(plugins), chosen, cx);
            board.set_kinds(kinds, cx);
            if let Some(first) = first.filter(|_| !board.is_editing()) {
                board.set_layout(first, cx);
            }
        });
        headers.push(HeaderEntry { key: ADJUST.into(), plugin: SharedString::default(), pages: vec![HOME.into()] });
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
    }

    pub(super) fn adjust_button(&self) -> AnyElement {
        let board = self.board();
        let name = if self.chinese.get() { "调整布局" } else { "Edit layout" };
        let button = Button::icon_only("fuyu-adjust", IconSource::Name("layout-grid".into()), name).on_press(move |_, cx| {
            if let Some(board) = &board {
                board.update(cx, |board, cx| board.edit(true, cx));
            }
        });
        div().child(button).into_any_element()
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
            }
            BoardDeed::Showing(pieces) => self.showing(Place::Home, pieces, cx),
            BoardDeed::Editing(editing) => drop(self.inbox.unbounded_send(Msg::Editing(editing))),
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
}
