use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::{Rc, Weak},
    sync::Arc,
};

use app_kernel::{Kernel, News};
use app_render::{Event, Page};
use app_shell_core::{pages::layout::PageLayout, tray::Deed as TrayDeed};
use app_shell_ui::{Deed, HeaderEntry, Host, Island, PageEntry, board::Piece, tray::TrayCard};
use app_system_base::blob::Blobs;
use fuyu_api::{Closed, DeliveryState, Point, Surface, UserAct};
use fuyu_view::{Action, Node, Rows};
use futures::{
    StreamExt,
    channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded},
};
use gpui::{AnyElement, AnyWindowHandle, App, AppContext, Entity, InteractiveElement, IntoElement, ParentElement, Pixels, SharedString, Size, StatefulInteractiveElement, Styled, Window, WindowHandle, div};

use super::{
    assets, convert, desktop::Desk, faces::Faces, home,
    pictures,
    popups::{Held, Places},
    takes::Takes,
    wings::Wings,
};

type Keeping = (PathBuf, home::OldLayout);
type OpenSettings = Box<dyn Fn(&str)>;
type OnTrayDeed = Box<dyn Fn(TrayDeed, &mut App)>;
type OnTrayMenu = Box<dyn Fn(&mut App)>;

pub enum Msg {
    Ready(Arc<Kernel>),
    News(News),
    Told { at: At, event: Event },
    Seen { key: SharedString, seen: bool },
    Headers { keys: Vec<SharedString> },
    TrayCards { plugins: Vec<SharedString> },
    Drawn { at: At, tree: Box<Node>, escaped: u64 },
    Rows { at: At, list: String, from: u32, rows: Option<Rows> },
    Built { plugin: Arc<str>, failure: Option<String> },
    Stores { blobs: Blobs, data: PathBuf },
    Kept(Box<home::Kept>),
    Widget { piece: Piece, tree: Box<Node> },
    Editing(bool),
    ToastOpened { plugin: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct At {
    pub plugin: Arc<str>,
    pub surface: Surface,
}

impl At {
    pub fn new(plugin: &str, point: Point, id: &str) -> Self {
        Self { plugin: plugin.into(), surface: Surface::new(point, id) }
    }

    pub fn name(&self) -> String {
        format!("{}#{}", self.plugin, self.surface.id)
    }

    pub fn of(point: Point, key: &str) -> Option<Self> {
        let (plugin, id) = key.split_once('#')?;
        Some(Self::new(plugin, point, id))
    }
}

#[derive(Clone)]
pub struct Teller(UnboundedSender<Msg>);

impl Teller {
    #[cfg_attr(test, allow(dead_code))]
    pub fn stores(&self, blobs: Blobs, data: PathBuf) {
        drop(self.0.unbounded_send(Msg::Stores { blobs, data }));
    }

    pub fn ready(&self, kernel: Arc<Kernel>) {
        drop(self.0.unbounded_send(Msg::Ready(kernel)));
    }

    pub fn news(&self, news: News) {
        drop(self.0.unbounded_send(Msg::News(news)));
    }

    pub fn built(&self, plugin: &str, failure: Option<String>) {
        drop(self.0.unbounded_send(Msg::Built { plugin: plugin.into(), failure }));
    }
}

pub struct Bridge {
    pub(super) kernel: RefCell<Option<Arc<Kernel>>>,
    pub(super) inbox: UnboundedSender<Msg>,
    messages: RefCell<Option<UnboundedReceiver<Msg>>>,
    pub(super) views: RefCell<HashMap<At, Entity<Page>>>,
    pub(super) failures: RefCell<HashMap<Arc<str>, Entity<Page>>>,
    pub(super) shown: RefCell<HashSet<At>>,
    read: RefCell<HashSet<At>>,
    pub(super) drawn: RefCell<HashMap<At, u64>>,
    presses: RefCell<HashMap<(Point, SharedString), Action>>,
    pub(super) room: Cell<(u32, u32)>,
    pub(super) popups: RefCell<HashMap<At, Held>>,
    pub(super) places: Places,
    pub(super) data: RefCell<Option<PathBuf>>,
    pub(super) chinese: Cell<bool>,
    pub(super) held: RefCell<HashSet<At>>,
    pub(super) widest: RefCell<HashMap<SharedString, String>>,
    lined: RefCell<Option<At>>,
    pub(super) hovered: RefCell<Vec<At>>,
    pub(super) takes: RefCell<HashMap<At, Takes>>,
    pub(super) dropped: RefCell<HashMap<At, Vec<PathBuf>>>,
    pub(super) escapes: RefCell<HashMap<At, Action>>,
    pub(super) escaped: RefCell<HashMap<At, u64>>,
    pub(super) home: RefCell<Option<home::Home>>,
    pub(super) faces: RefCell<Faces>,
    pub(super) desktop: RefCell<Option<Desk>>,
    keeping: RefCell<Option<Keeping>>,
    pub(super) settings: RefCell<Option<OpenSettings>>,
    pub(super) wanted: RefCell<Option<Box<dyn Fn()>>>,
    pub(super) tray_card: RefCell<Option<Entity<TrayCard>>>,
    pub(super) tray_window: Cell<Option<AnyWindowHandle>>,
    pub(super) tray_layout: RefCell<PageLayout>,
    pub(super) tray_deed: RefCell<Option<OnTrayDeed>>,
    pub(super) tray_menu: RefCell<Option<OnTrayMenu>>,
    pub(super) wings: Wings,
    pub(super) me: Weak<Bridge>,
}

impl Bridge {
    pub fn new(chinese: bool) -> (Rc<Self>, Teller) {
        let (inbox, messages) = unbounded();
        let bridge = Rc::new_cyclic(|me| Self {
            kernel: RefCell::default(),
            inbox: inbox.clone(),
            messages: RefCell::new(Some(messages)),
            views: RefCell::default(),
            failures: RefCell::default(),
            read: RefCell::default(),
            shown: RefCell::default(),
            drawn: RefCell::default(),
            presses: RefCell::default(),
            room: Cell::new((640, 360)),
            popups: RefCell::default(),
            places: Places::default(),
            data: RefCell::default(),
            chinese: Cell::new(chinese),
            held: RefCell::default(),
            widest: RefCell::default(),
            lined: RefCell::default(),
            hovered: RefCell::default(),
            takes: RefCell::default(),
            dropped: RefCell::default(),
            escapes: RefCell::default(),
            escaped: RefCell::default(),
            home: RefCell::default(),
            faces: RefCell::default(),
            desktop: RefCell::default(),
            keeping: RefCell::default(),
            settings: RefCell::default(),
            wanted: RefCell::default(),
            tray_card: RefCell::default(),
            tray_window: Cell::default(),
            tray_layout: RefCell::default(),
            tray_deed: RefCell::default(),
            tray_menu: RefCell::default(),
            wings: Wings::default(),
            me: me.clone(),
        });
        (bridge, Teller(inbox))
    }

    pub fn keeps_board(&self, file: PathBuf, old: impl FnOnce() -> Option<String> + Send + 'static) {
        *self.keeping.borrow_mut() = Some((file, Box::new(old)));
    }

    pub fn on_settings(&self, open: impl Fn(&str) + 'static) {
        *self.settings.borrow_mut() = Some(Box::new(open));
    }

    pub fn on_wanted(&self, show: impl Fn() + 'static) {
        *self.wanted.borrow_mut() = Some(Box::new(show));
    }

    pub fn feed(self: &Rc<Self>, island: WindowHandle<Island>, cx: &mut App) {
        let Some(mut messages) = self.messages.borrow_mut().take() else { return };
        pictures::serve(cx);
        if let Some((file, old)) = self.keeping.borrow_mut().take() {
            home::keep(file, old, self.inbox.clone(), cx);
        }
        let bridge = self.clone();
        cx.spawn(async move |cx| {
            while let Some(msg) = messages.next().await {
                if island.update(cx, |island, window, cx| bridge.take(msg, island, window, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn kernel(&self) -> Option<Arc<Kernel>> {
        self.kernel.borrow().clone()
    }

    pub fn speak(&self, chinese: bool) {
        self.chinese.set(chinese);
        drop(self.inbox.unbounded_send(Msg::News(News::Plugins)));
    }

    pub(super) fn locale(&self) -> &'static str {
        if self.chinese.get() { "zh-CN" } else { "en-US" }
    }

    pub(super) fn view(&self, kernel: &Arc<Kernel>, at: &At, cx: &mut App) -> Entity<Page> {
        if let Some(view) = self.element(at) {
            return view;
        }
        let view = self.page_for(kernel, at, self.tallest_list(at), cx);
        if at.surface.point == Point::Banner && !self.read.borrow().contains(at) {
            view.update(cx, |page, cx| page.set_read(false, cx));
        }
        self.views.borrow_mut().insert(at.clone(), view.clone());
        view
    }

    pub(super) fn page_for(&self, kernel: &Arc<Kernel>, at: &At, tallest: Option<f32>, cx: &mut App) -> Entity<Page> {
        let (inbox, told) = (self.inbox.clone(), at.clone());
        let (assets, pictures) = (assets::following(kernel, at.plugin.clone()), pictures::given(assets::pictures(kernel, at.plugin.clone(), self.data.borrow().clone())));
        let keeper = pictures::keeper(at.plugin.clone());
        cx.new(|_| {
            let page = Page::new(move |event| drop(inbox.unbounded_send(Msg::Told { at: told.clone(), event }))).svgs(assets).pictures(pictures).keeps(keeper);
            if let Some(tallest) = tallest { page.list_height(tallest) } else { page }
        })
    }

    fn mark_read(&self, at: At, read: bool, cx: &mut App) {
        if let Some(view) = self.element(&at) {
            view.update(cx, |page, cx| page.set_read(read, cx));
        }
        if read {
            self.read.borrow_mut().insert(at);
        } else {
            self.read.borrow_mut().remove(&at);
        }
    }

    pub(super) fn element(&self, at: &At) -> Option<Entity<Page>> {
        self.views.borrow().get(at).cloned()
    }

    pub(super) fn act(&self, at: &At, action: Action, seal: String) {
        if let Some(kernel) = self.kernel()
            && !action.is_empty()
        {
            kernel.press(&at.plugin, at.surface.clone(), UserAct { action, ..UserAct::default() }, seal);
        }
    }

    pub(super) fn pressable(&self, point: Point, found: Vec<(SharedString, Action)>) {
        let mut presses = self.presses.borrow_mut();
        presses.retain(|(of, _), _| *of != point);
        presses.extend(found.into_iter().map(|(key, action)| ((point, key), action)));
    }

    pub(super) fn pressed(&self, point: Point, key: &SharedString) {
        let action = self.presses.borrow().get(&(point, key.clone())).cloned();
        if let (Some(action), Some(at)) = (action, At::of(point, key)) {
            self.act(&at, action, String::new());
        }
    }
}

impl Host for Bridge {
    fn utc_offset_minutes(&self) -> i32 {
        jiff::ZonedDateTime::now().offset().seconds() / 60
    }

    fn page(&self, page: &PageEntry, size: Size<Pixels>, _: &mut Window, cx: &mut App) -> AnyElement {
        if page.key == home::HOME {
            return self.home_page(size, cx);
        }
        self.room.set((f32::from(size.width).max(0.0) as u32, f32::from(size.height).max(0.0) as u32));
        let at = At::of(Point::IslandPage, &page.key);
        let failure = at.as_ref().and_then(|at| self.failures.borrow().get(&at.plugin).cloned());
        let inside = at.and_then(|at| self.element(&at));
        let toasts = inside.as_ref().and_then(|view| view.read(cx).toasts());
        let body = div()
            .id(SharedString::from(format!("plugin-page {}", page.key)))
            .size_full()
            .overflow_y_scroll()
            .children(failure)
            .children(inside);
        div().relative().w(size.width).h(size.height).child(body).children(toasts).into_any_element()
    }

    fn banner(&self, plugin: &str, id: &str, _: &mut Window, _: &mut App) -> AnyElement {
        let inside = self.element(&At::new(plugin, Point::Banner, id));
        div().w_full().children(inside).into_any_element()
    }

    fn banner_read(&self, plugin: &str, id: &str, read: bool, cx: &mut App) {
        self.mark_read(At::new(plugin, Point::Banner, id), read, cx);
    }

    fn header(&self, entry: &HeaderEntry, _: &mut Window, _: &mut App) -> AnyElement {
        if entry.key == home::ADJUST {
            return self.adjust_button();
        }
        self.header_view(entry)
    }

    fn headers_seen(&self, keys: &[SharedString], _: &mut App) {
        drop(self.inbox.unbounded_send(Msg::Headers { keys: keys.to_vec() }));
    }

    fn line_seen(&self, key: Option<&SharedString>, _: &mut App) {
        let Some(kernel) = self.kernel() else { return };
        let now = key.and_then(|key| At::of(Point::Line, key));
        let before = self.lined.replace(now.clone());
        if before == now {
            return;
        }
        if let Some(at) = before {
            kernel.visible(&at.plugin, at.surface, false);
        }
        if let Some(at) = now {
            kernel.visible(&at.plugin, at.surface, true);
        }
    }

    fn line_pressed(&self, key: &SharedString, _: &mut App) {
        self.pressed(Point::Line, key);
    }

    fn line_over(&self, key: &SharedString, revision: u64, _: &mut App) {
        let (Some(kernel), Some(at)) = (self.kernel(), At::of(Point::Line, key)) else { return };
        let there = kernel.placed(Point::Line);
        if there.iter().any(|placed| placed.plugin == at.plugin && placed.surface == at.surface && placed.revision == revision) {
            kernel.closed(&at.plugin, at.surface, Closed::Expired);
        }
    }

    fn takes_files(&self, page: &SharedString, _: &App) -> bool {
        self.page_takes(page)
    }

    fn opens_beside(&self, page: &str, by_user: bool, cx: &mut App) -> bool {
        self.opens_in_a_wing(page, by_user, cx)
    }

    fn escape(&self, page: &SharedString, _: &mut App) -> bool {
        At::of(Point::IslandPage, page).is_some_and(|at| self.takes_escape(&at))
    }

    fn files_dropped(&self, page: &SharedString, paths: Vec<PathBuf>, _: &mut App) {
        self.files_for(page, paths);
    }

    fn told(&self, deed: Deed, cx: &mut App) {
        match deed {
            Deed::PageSeen { key, seen } => drop(self.inbox.unbounded_send(Msg::Seen { key, seen })),
            Deed::TrailPressed { key } => self.pressed(Point::Collapsed, &key),
            Deed::HoverSeen { keys } => self.hovers_seen(&keys),
            Deed::HoverPressed { key, action } => self.hover_pressed(&key, action),
            Deed::BannerPressed { plugin, id, action } => {
                let at = At::new(&plugin, Point::Banner, &id);
                let revision = self.drawn.borrow().get(&at).copied();
                if let (Some(kernel), Some(revision)) = (self.kernel(), revision)
                    && kernel.take_banner_action(&plugin, &id, revision)
                {
                    let (action, seal) = convert::unpacked(action);
                    self.act(&at, action, seal);
                }
            }
            Deed::Retry { plugin } => self.retry(plugin.to_string(), cx),
            Deed::BannerClosed { plugin, id, why } => {
                self.mark_read(At::new(&plugin, Point::Banner, &id), false, cx);
                let at = At::new(&plugin, Point::Banner, &id);
                let revision = self.drawn.borrow_mut().remove(&at);
                if let (Some(kernel), Some(revision)) = (self.kernel(), revision) {
                    kernel.finish_banner(&plugin, &id, revision, convert::closed(why));
                }
            }
            Deed::ToastOpened { plugin, .. } => drop(self.inbox.unbounded_send(Msg::ToastOpened { plugin })),
            Deed::BannerShown { plugin, id } => {
                if let Some(revision) = self.banner_revision(&plugin, &id)
                    && let Some(kernel) = self.kernel()
                {
                    kernel.banner_delivery(&plugin, &id, revision, DeliveryState::Shown);
                }
            }
            Deed::LastPage { .. } | Deed::Toast(_) => {}
        }
    }
}
