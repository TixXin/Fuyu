use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
};

use app_kernel::{Kernel, News};
use app_render::{Event, Page};
use app_shell_settings::{PAGE, SettingsPage};
use app_shell_ui::{Deed, HeaderEntry, Host, Island, PageEntry};
use app_system_base::blob::Blobs;
use fuyu_api::{Point, Surface, UserAct};
use fuyu_view::{Action, Node, Rows};
use futures::{
    StreamExt,
    channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded},
};
use gpui::{AnyElement, App, AppContext, Entity, InteractiveElement, IntoElement, ParentElement, Pixels, SharedString, Size, StatefulInteractiveElement, Styled, Window, WindowHandle, div};

use super::{assets, convert, pictures, popups::Held};

pub enum Msg {
    Ready(Arc<Kernel>),
    News(News),
    Told { at: At, event: Event },
    Seen { key: SharedString, seen: bool },
    Headers { keys: Vec<SharedString> },
    Drawn { at: At, tree: Box<Node> },
    Rows { at: At, list: String, rows: Rows },
    Built { plugin: Arc<str>, failure: Option<String> },
    Stores { blobs: Blobs, data: PathBuf },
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

    pub fn of_page(key: &str) -> Option<Self> {
        let (plugin, id) = key.split_once('#')?;
        Some(Self::new(plugin, Point::IslandPage, id))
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
    pub(super) presses: RefCell<HashMap<SharedString, (At, Action)>>,
    pub(super) room: Cell<(u32, u32)>,
    pub(super) popups: RefCell<HashMap<At, Held>>,
    pub(super) settings: RefCell<Option<Entity<SettingsPage>>>,
    pub(super) data: RefCell<Option<PathBuf>>,
    pub(super) chinese: bool,
    pub(super) held: RefCell<HashSet<At>>,
}

impl Bridge {
    pub fn new(chinese: bool) -> (Rc<Self>, Teller) {
        let (inbox, messages) = unbounded();
        let bridge = Self {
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
            settings: RefCell::default(),
            data: RefCell::default(),
            chinese,
            held: RefCell::default(),
        };
        (Rc::new(bridge), Teller(inbox))
    }

    pub fn feed(self: &Rc<Self>, island: WindowHandle<Island>, cx: &mut App) {
        let Some(mut messages) = self.messages.borrow_mut().take() else { return };
        pictures::serve(cx);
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

    pub(super) fn view(&self, kernel: &Arc<Kernel>, at: &At, cx: &mut App) -> Entity<Page> {
        if let Some(view) = self.element(at) {
            return view;
        }
        let (inbox, told) = (self.inbox.clone(), at.clone());
        let (assets, pictures) = (assets::following(kernel, at.plugin.clone()), pictures::given(assets::pictures(kernel, at.plugin.clone(), self.data.borrow().clone())));
        let tallest = self.tallest_list(at);
        let view = cx.new(|_| {
            let page = Page::new(move |event| drop(inbox.unbounded_send(Msg::Told { at: told.clone(), event }))).svgs(assets).pictures(pictures);
            if let Some(tallest) = tallest { page.list_height(tallest) } else { page }
        });
        if at.surface.point == Point::Banner && !self.read.borrow().contains(at) {
            view.update(cx, |page, cx| page.set_read(false, cx));
        }
        self.views.borrow_mut().insert(at.clone(), view.clone());
        view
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

    fn act(&self, at: &At, action: Action, seal: String) {
        if let Some(kernel) = self.kernel()
            && !action.is_empty()
        {
            kernel.press(&at.plugin, at.surface.clone(), UserAct { action, ..UserAct::default() }, seal);
        }
    }
}

impl Host for Bridge {
    fn page(&self, page: &PageEntry, size: Size<Pixels>, _: &mut Window, cx: &mut App) -> AnyElement {
        self.room.set((f32::from(size.width).max(0.0) as u32, f32::from(size.height).max(0.0) as u32));
        let settings = self.settings.borrow().clone().filter(|_| page.key == PAGE);
        let at = At::of_page(&page.key);
        let failure = at.as_ref().and_then(|at| self.failures.borrow().get(&at.plugin).cloned());
        let inside = at.and_then(|at| self.element(&at));
        let toasts = inside.as_ref().and_then(|view| view.read(cx).toasts());
        let body = div()
            .id(SharedString::from(format!("plugin-page {}", page.key)))
            .size_full()
            .overflow_y_scroll()
            .children(settings)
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
        self.header_view(entry)
    }

    fn headers_seen(&self, keys: &[SharedString], _: &mut App) {
        drop(self.inbox.unbounded_send(Msg::Headers { keys: keys.to_vec() }));
    }

    fn told(&self, deed: Deed, cx: &mut App) {
        match deed {
            Deed::PageSeen { key, seen } => drop(self.inbox.unbounded_send(Msg::Seen { key, seen })),
            Deed::TrailPressed { key } => {
                let pressed = self.presses.borrow().get(&key).cloned();
                if let Some((at, action)) = pressed {
                    self.act(&at, action, String::new());
                }
            }
            Deed::BannerPressed { plugin, id, action } => {
                let (action, seal) = convert::unpacked(action);
                self.act(&At::new(&plugin, Point::Banner, &id), action, seal);
            }
            Deed::Retry { plugin } => self.retry(plugin.to_string(), cx),
            Deed::BannerClosed { plugin, id, why } => {
                self.mark_read(At::new(&plugin, Point::Banner, &id), false, cx);
                if let Some(kernel) = self.kernel() {
                    kernel.closed(&plugin, Surface::new(Point::Banner, &id), convert::closed(why));
                }
            }
            Deed::BannerShown { .. } | Deed::LastPage { .. } => {}
        }
    }
}
