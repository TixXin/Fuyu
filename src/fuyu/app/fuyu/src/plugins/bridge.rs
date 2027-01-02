use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::{Rc, Weak},
    sync::{Arc, OnceLock},
};

use app_kernel::{Kernel, News};
use app_render::{Event, Page};
use app_shell_core::arbiter::banner::Closed as BannerClosed;
use app_shell_core::{pages::layout::PageLayout, tray::Deed as TrayDeed};
use app_shell_settings::widget_target::Selection;
use app_shell_ui::{AnswerCard, AnswerReceipt, AnswerReply, AnswerRequest};
use app_shell_ui::{CenterEntry, Deed, HeaderEntry, Host, IslandRoute, PageEntry, RetryOffer, TrailReply, TrailSubmission, TrailTarget, tray::TrayCard};
use app_system_base::blob::Blobs;
use fuyu_api::{Closed, DeliveryState, Point, Surface, UserAct};
use fuyu_contracts_island::WindowHost;
use fuyu_view::{Action, Node, Rows};
use futures::{StreamExt, channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded}};
use gpui::{AnyElement, AnyWindowHandle, App, AppContext, Entity, EntityId, IntoElement, ParentElement, Pixels, SharedString, Size, Styled, Window, div};

use super::{
    assets, convert, desktop::Desk, faces::Faces, home, live::Bindings, pictures,
    placed::{LinePress, Presses}, popups::{Held, Places},
    refresh::{Load, Refresh, Request}, takes::Takes, wings::Wings,
};

pub(super) mod answer;
mod body;
pub(super) mod page_act;
mod trail;
pub(super) mod waiting_rows;

type Keeping = (PathBuf, home::OldLayout);
type OpenSettings = Box<dyn Fn(super::widget_target::Pick)>;
type OnTrayDeed = Box<dyn Fn(TrayDeed, &mut App)>;
type OnTrayMenu = Box<dyn Fn(&mut App)>;

pub(super) enum Msg {
    Ready(Arc<Kernel>),
    News(News),
    Told { at: At, source: EntityId, version: u64, event: Event },
    PageAct(page_act::Input),
    Slider(super::live::drive::Event),
    Pressed { at: At, source: EntityId, origin: Option<page_act::Origin>, event: Event },
    BannerBody(body::Input),
    BannerRows { at: At, list: String, through: u64 },
    Seen { key: SharedString, seen: bool },
    Headers { keys: Vec<SharedString> },
    Center { key: Option<SharedString> },
    TrayCards,
    Drawn { at: At, serial: u64, request: Box<Request>, tree: Result<Box<Node>, super::failed::Issue> },
    Recovery(super::recovery::Reply),
    RetryFailed(super::asked::RetryNotice),
    RetryView(At),
    Rows { load: Arc<Load>, rows: Option<Rows> },
    Built { plugin: Arc<str>, failure: Option<String> },
    Stores { blobs: Blobs, data: PathBuf },
    Kept(Box<home::Kept>),
    HomeSaveResult(home::Report),
    GlancePages(usize),
    GlanceEdited(bool),
    ArrangeGlance,
    Level(super::live::Level),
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
pub struct Teller {
    inbox: UnboundedSender<Msg>,
    banner_clock: waiting_rows::Clock,
    pub windows: Arc<OnceLock<Arc<dyn WindowHost>>>,
}

impl Teller {
    #[cfg_attr(test, allow(dead_code))]
    pub fn stores(&self, blobs: Blobs, data: PathBuf) {
        drop(self.inbox.unbounded_send(Msg::Stores { blobs, data }));
    }

    pub fn ready(&self, kernel: Arc<Kernel>) {
        drop(self.inbox.unbounded_send(Msg::Ready(kernel)));
    }

    pub fn news(&self, news: News) {
        drop(self.inbox.unbounded_send(self.banner_clock.message(news)));
    }

    pub fn built(&self, plugin: &str, failure: Option<String>) {
        drop(self.inbox.unbounded_send(Msg::Built { plugin: plugin.into(), failure }));
    }
}

pub struct Bridge {
    pub(super) kernel: RefCell<Option<Arc<Kernel>>>,
    pub(super) inbox: UnboundedSender<Msg>,
    messages: RefCell<Option<UnboundedReceiver<Msg>>>,
    windows: Arc<OnceLock<Arc<dyn WindowHost>>>,
    pub(super) views: RefCell<HashMap<At, Entity<Page>>>,
    pub(super) trees: RefCell<HashSet<At>>,
    pub(super) failed: RefCell<HashSet<At>>,
    pub(super) failures: RefCell<HashMap<Arc<str>, Entity<Page>>>,
    pub(super) replacing: RefCell<HashSet<String>>,
    pub(super) shown: RefCell<HashSet<At>>,
    read: RefCell<HashSet<At>>,
    pub(super) banner_visible: RefCell<Option<At>>,
    banner_clock: waiting_rows::Clock,
    pub(super) drawn: RefCell<HashMap<At, super::inspect::DrawnBanner>>,
    pub(super) bodies: RefCell<HashMap<At, Arc<body::Installed>>>,
    pub(super) pending_banners: RefCell<HashMap<At, u64>>,
    pub(super) presses: RefCell<Presses>,
    rejected_page: RefCell<Option<SharedString>>,
    pub(super) rooms: RefCell<HashMap<At, (u32, u32)>>,
    pub(super) refresh: RefCell<Refresh>,
    pub(super) retries: RefCell<super::asked::Retries>,
    pub(super) recovery: super::recovery::Recovery,
    pub(super) svgs: assets::Svgs,
    pub(super) pictures: pictures::Registry,
    pub(super) bindings: RefCell<Bindings>,
    pub(super) owners: RefCell<HashMap<At, AnyWindowHandle>>,
    pub(super) popups: RefCell<HashMap<At, Held>>,
    pub(super) edge_reveals: Rc<app_shell_core::popup::EdgeReveals>,
    pub(super) places: Places,
    pub(super) data: RefCell<Option<PathBuf>>,
    pub(super) chinese: Cell<bool>,
    plain: RefCell<std::collections::BTreeSet<String>>,
    pub(super) paged: RefCell<std::collections::BTreeSet<String>>,
    pub(super) held: RefCell<HashSet<At>>,
    pub(super) widest: RefCell<HashMap<SharedString, String>>,
    lined: RefCell<Option<At>>,
    pub(super) hovered: RefCell<super::hovers::Hovers>,
    pub(super) takes: RefCell<HashMap<At, Takes>>,
    pub(super) dropped: RefCell<HashMap<At, Vec<PathBuf>>>,
    pub(super) escapes: RefCell<super::escape::Escapes>,
    pub(super) escaped: RefCell<HashMap<At, u64>>,
    pub(super) home: RefCell<Option<home::Home>>,
    pub(super) glance: RefCell<Option<home::glance::Glance>>,
    pub(super) restoration: std::cell::OnceCell<home::Subscribe>,
    pub(super) faces: RefCell<Faces>,
    pub(super) desktop: RefCell<Option<Desk>>,
    keeping: RefCell<Option<Keeping>>,
    pub(super) settings: RefCell<Option<OpenSettings>>,
    pub(super) settings_views: super::settings_view::Views,
    pub(super) wanted: RefCell<Option<Box<dyn Fn()>>>,
    pub(super) tray_card: RefCell<Option<Entity<TrayCard>>>,
    pub(super) tray_window: Cell<Option<AnyWindowHandle>>,
    pub(super) tray_contents: RefCell<super::tray_cards::Contents>,
    pub(super) tray_layout: RefCell<PageLayout>,
    pub(super) tray_deed: RefCell<Option<OnTrayDeed>>,
    pub(super) tray_menu: RefCell<Option<OnTrayMenu>>,
    pub(super) wings: Wings,
    pub(super) me: Weak<Bridge>,
}

impl Bridge {
    pub fn new(chinese: bool) -> (Rc<Self>, Teller) {
        let (inbox, messages) = unbounded();
        let teller = Teller { inbox: inbox.clone(), windows: Arc::default(), banner_clock: Default::default() };
        let bridge = Rc::new_cyclic(|me| Self {
            kernel: RefCell::default(),
            inbox,
            messages: RefCell::new(Some(messages)),
            windows: Arc::clone(&teller.windows),
            views: RefCell::default(),
            trees: RefCell::default(),
            failed: RefCell::default(),
            failures: RefCell::default(),
            replacing: RefCell::default(),
            read: RefCell::default(),
            banner_visible: RefCell::default(),
            banner_clock: teller.banner_clock.clone(),
            shown: RefCell::default(),
            drawn: RefCell::default(),
            bodies: RefCell::default(),
            pending_banners: RefCell::default(),
            presses: RefCell::default(),
            rejected_page: RefCell::default(),
            rooms: RefCell::default(),
            refresh: RefCell::default(),
            retries: RefCell::default(),
            recovery: super::recovery::Recovery::default(),
            svgs: assets::Svgs::default(),
            pictures: pictures::Registry::default(),
            bindings: RefCell::default(),
            owners: RefCell::default(),
            popups: RefCell::default(),
            edge_reveals: Rc::default(),
            places: Places::default(),
            data: RefCell::default(),
            chinese: Cell::new(chinese),
            plain: RefCell::default(),
            paged: RefCell::default(),
            held: RefCell::default(),
            widest: RefCell::default(),
            lined: RefCell::default(),
            hovered: RefCell::default(),
            takes: RefCell::default(),
            dropped: RefCell::default(),
            escapes: RefCell::default(),
            escaped: RefCell::default(),
            home: RefCell::default(),
            glance: RefCell::default(),
            restoration: Default::default(),
            faces: RefCell::default(),
            desktop: RefCell::default(),
            keeping: RefCell::default(),
            settings: RefCell::default(),
            settings_views: super::settings_view::Views::new(),
            wanted: RefCell::default(),
            tray_card: RefCell::default(),
            tray_window: Cell::default(),
            tray_contents: RefCell::default(),
            tray_layout: RefCell::default(),
            tray_deed: RefCell::default(),
            tray_menu: RefCell::default(),
            wings: Wings::default(),
            me: me.clone(),
        });
        (bridge, teller)
    }

    pub fn keeps_board(&self, file: PathBuf, old: impl FnOnce() -> Option<String> + Send + 'static) {
        *self.keeping.borrow_mut() = Some((file, Box::new(old)));
    }

    #[allow(dead_code)]
    pub(crate) fn on_widget_settings(&self, open: impl Fn(Selection) + 'static) {
        self.on_widget_request(move |pick| open(pick.selection));
    }

    pub(crate) fn on_widget_request(&self, open: impl Fn(super::widget_target::Pick) + 'static) {
        *self.settings.borrow_mut() = Some(Box::new(open));
    }

    pub fn on_wanted(&self, show: impl Fn() + 'static) {
        *self.wanted.borrow_mut() = Some(Box::new(show));
    }

    pub fn feed(self: &Rc<Self>, island: impl Into<IslandRoute>, cx: &mut App) {
        self.feed_route(Some(island.into()), cx);
    }

    pub fn feed_settings(self: &Rc<Self>, cx: &mut App) {
        self.feed_route(None, cx);
    }

    fn feed_route(self: &Rc<Self>, route: Option<IslandRoute>, cx: &mut App) {
        let Some(mut messages) = self.messages.borrow_mut().take() else { return };
        self.watch_hover_shutdown(cx);
        if route.is_some() && self.places.connected.get() {
            self.windows.get_or_init(|| self.window_host(cx));
        }
        self.pictures.serve(cx);
        if route.is_some() { self.watch_previews(cx); }
        if route.is_some() && let Some((file, old)) = self.keeping.borrow_mut().take() {
            home::keep(file, old, self.inbox.clone(), cx);
        }
        let bridge = self.clone();
        cx.spawn(async move |cx| {
            while let Some(msg) = messages.next().await {
                let Some(msg) = bridge.route_settings(msg, cx) else { continue };
                let refresh_hovers = bridge.observe_hovers(&msg);
                let Some(route) = &route else {
                    cx.update(|cx| bridge.undelivered(msg, cx));
                    continue;
                };
                let mut pending = Some(msg);
                let mut deliver = |island: &mut app_shell_ui::Island, window: &mut Window, cx: &mut gpui::Context<app_shell_ui::Island>| {
                    if let Some(msg) = pending.take() {
                        bridge.invalidate_previews(&msg, cx);
                        if refresh_hovers { bridge.read_all(Point::Hover, Self::hovers, cx); }
                        if let Msg::News(news) = &msg {
                            bridge.refresh_trails(news, cx);
                        }
                        bridge.take(msg, island, window, cx);
                    }
                };
                if route.handle().update(cx, &mut deliver).is_err()
                    && route.relay().update(cx, deliver).is_err()
                {
                    if let Some(msg) = pending { cx.update(|cx| bridge.undelivered(msg, cx)); }
                    log::warn!("the plugin UI is unavailable");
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

    pub fn set_plain(&self, plain: std::collections::BTreeSet<String>, cx: &mut App) {
        if *self.plain.borrow() == plain {
            return;
        }
        self.plain.replace(plain);
        let views: Vec<_> = self.views.borrow().iter().map(|(at, view)| (self.is_plain(&at.plugin), view.clone())).collect();
        for (plain, view) in views {
            view.update(cx, |page, cx| page.set_plain(plain, cx));
        }
        self.redraw_all_widgets(cx);
        drop(self.inbox.unbounded_send(Msg::News(News::Plugins)));
    }

    pub(super) fn is_plain(&self, plugin: &str) -> bool {
        self.plain.borrow().contains(plugin)
    }

    pub(super) fn locale(&self) -> &'static str {
        if self.chinese.get() { "zh-CN" } else { "en-US" }
    }

    pub(super) fn view(&self, kernel: &Arc<Kernel>, at: &At, cx: &mut App) -> Entity<Page> {
        if let Some(view) = self.element(at) {
            if at.surface.point == Point::Window && let Some(tallest) = self.tallest_list(at) {
                view.update(cx, |page, _| page.set_list_height(tallest));
            }
            return view;
        }
        let view = self.page_for(kernel, at, self.tallest_list(at), cx);
        if at.surface.point == Point::Banner && !self.read.borrow().contains(at) {
            view.update(cx, |page, cx| page.set_read(false, cx));
        }
        self.trees.borrow_mut().remove(at);
        self.views.borrow_mut().insert(at.clone(), view.clone());
        view
    }

    pub(super) fn page_for(&self, kernel: &Arc<Kernel>, at: &At, tallest: Option<f32>, cx: &mut App) -> Entity<Page> {
        let (inbox, told) = (self.inbox.clone(), at.clone());
        let (assets, pictures) = (self.svgs.following(kernel, at.plugin.clone()), self.pictures.given(at.clone(), assets::pictures(kernel, at.plugin.clone(), self.data.borrow().clone())));
        let keeper = pictures::keeper(at.plugin.clone());
        let host = self.me.clone();
        let is_plain = self.is_plain(&at.plugin);
        let is_shared = matches!(at.surface.point, Point::Banner | Point::Tray | Point::Header | Point::Center);
        cx.new(|cx| {
            let source = cx.entity_id();
            let page = Page::new(move |event| {
                let Some(bridge) = host.upgrade() else { return };
                if told.surface.point == Point::Settings {
                    return bridge.tell_settings(&told, source, event);
                }
                if told.surface.point == Point::Banner && matches!(event, Event::Act(_) | Event::Press { .. }) {
                    return bridge.tell_body(&told, source, event);
                }
                if super::live::drive::handles(&told, &event) {
                    return bridge.tell_slider(&told, source, event);
                }
                if page_act::handles(&told, &event) {
                    return bridge.tell_page_action(&told, source, event);
                }
                if page_act::guarded(&told, &event) {
                    let origin = bridge.press_origin(&told, source);
                    drop(inbox.unbounded_send(Msg::Pressed { at: told.clone(), source, origin, event }));
                    return;
                }
                let version = match &event {
                    Event::Rows { list, .. } => {
                        let Some(version) = bridge.refresh.borrow().row_version(&told, source, list) else { return };
                        version
                    }
                    _ => 0,
                };
                drop(inbox.unbounded_send(Msg::Told { at: told.clone(), source, version, event }));
            }).svgs(assets).pictures(pictures).keeps(keeper).edgeless(at.surface.point == Point::IslandPage).shared_place(is_shared).calm(is_shared || at.surface.point == Point::Widget).plain(is_plain);
            if let Some(tallest) = tallest { page.list_height(tallest) } else { page }
        })
    }

    pub(super) fn release_banner(&self, at: &At, cx: &mut App) {
        let pending = self.pending_banners.borrow().get(at).copied();
        if pending.is_some() && pending != self.kernel().and_then(|kernel| kernel.banner_revision(&at.plugin, &at.surface.id)) {
            self.pending_banners.borrow_mut().remove(at);
        }
        self.release_drawn_banner(at, cx);
    }

    fn release_drawn_banner(&self, at: &At, cx: &mut App) {
        self.failed.borrow_mut().remove(at);
        self.mark_read(at.clone(), false, cx);
        self.drawn.borrow_mut().remove(at);
        self.bodies.borrow_mut().remove(at);
        self.views.borrow_mut().remove(at);
        self.refresh.borrow_mut().cancel(at);
        self.pictures.forget(at, cx);
        self.unbind(at, cx);
        if self.banner_visible.borrow().as_ref() == Some(at) {
            self.banner_visible.take();
        }
    }

    fn mark_read(&self, at: At, read: bool, cx: &mut App) {
        if read && !self.drawn.borrow().contains_key(&at) {
            return;
        }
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
        if at.surface.point == Point::Settings { return self.settings_views.page(at); }
        self.views.borrow().get(at).cloned()
    }

    fn page_body(&self, at: Option<&At>, size: Size<Pixels>, cx: &App) -> AnyElement {
        let failure = at.and_then(|at| self.failures.borrow().get(&at.plugin).cloned());
        let inside = at.and_then(|at| self.element(at));
        let missing = at.filter(|_| inside.is_none()).map(|at| self.missing_page(at));
        let toasts = inside.as_ref().and_then(|view| view.read(cx).toasts());
        div().relative().w(size.width).min_h(size.height).children(failure).children(missing).children(inside).children(toasts).into_any_element()
    }

    pub(super) fn has_page_body(&self, at: &At) -> bool {
        !self.failed.borrow().contains(at)
            && !self.failures.borrow().contains_key(&at.plugin)
            && !self.replacing.borrow().contains(&*at.plugin)
            && self.views.borrow().contains_key(at)
            && self.trees.borrow().contains(at)
    }

    fn holds_body(&self, at: &At, cx: &App) -> bool {
        self.has_page_body(at) && self.element(at).is_some_and(|view| view.read(cx).has_tree())
    }

    pub(super) fn act(&self, at: &At, action: Action, seal: String) {
        if let Some(kernel) = self.kernel()
            && !action.is_empty()
        {
            kernel.press(&at.plugin, at.surface.clone(), UserAct::new(action), seal);
        }
    }

    fn dispatch_bar(&self, at: At, action: Action) {
        if !self.retry_failed(&at, &action) {
            self.act(&at, action, String::new());
        }
    }

    pub(super) fn sync_line(&self) {
        let Some(kernel) = self.kernel() else { return };
        let now = self.presses.borrow_mut().visible_line(&kernel);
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
}

impl Host for Bridge {
    fn glance_page(&self, page: usize, _: Size<f32>, _: &mut Window, cx: &mut App) -> AnyElement {
        self.glance_view(page, cx)
    }

    fn glance_seen(&self, page: Option<usize>, cx: &mut App) {
        self.glance_shown(page, cx);
    }

    fn glance_fits(&self, room: Size<f32>, cx: &mut App) {
        self.glance_resized(room, cx);
    }

    fn arrange_glance(&self, _: &mut App) {
        Self::arrange_glance(self);
    }

    fn utc_offset_minutes(&self) -> i32 {
        jiff::ZonedDateTime::now().offset().seconds() / 60
    }

    fn page(&self, page: &PageEntry, size: Size<Pixels>, window: &mut Window, cx: &mut App) -> AnyElement {
        if page.key == home::HOME {
            return self.home_page(size, cx);
        }
        if page.key == home::glance::GLANCE {
            return self.glance_editor(size, cx);
        }
        let at = At::of(Point::IslandPage, &page.key);
        if let Some(at) = &at {
            self.bind_window(at, window.window_handle(), cx);
            if self.wings.window_of(at).is_none() {
                self.measured(at, (f32::from(size.width) as u32, f32::from(size.height) as u32), cx);
            }
        }
        self.fit_page(at.as_ref(), size.height, cx);
        self.page_body(at.as_ref(), size, cx)
    }

    fn page_with_body(&self, page: &PageEntry, size: Size<Pixels>, window: &mut Window, cx: &mut App) -> (AnyElement, bool) {
        let element = Host::page(self, page, size, window, cx);
        let filled = page.key == home::HOME || page.key == home::glance::GLANCE
            || At::of(Point::IslandPage, &page.key).is_some_and(|at| self.holds_body(&at, cx));
        (element, filled)
    }

    fn page_has_body(&self, page: &PageEntry) -> bool {
        page.standing == app_shell_ui::Standing::Ready
            && (page.key == home::HOME
                || page.key == home::glance::GLANCE
                || At::of(Point::IslandPage, &page.key).is_some_and(|at| self.has_page_body(&at)))
    }

    fn page_foot(&self, page: &PageEntry, window: &mut Window, cx: &mut App) -> Option<AnyElement> { self.lifted_foot(page, window, cx) }

    fn page_picture(&self, page: &PageEntry, size: Size<Pixels>, window: &mut Window, cx: &mut App) -> AnyElement {
        self.preview(page, size, window, cx)
    }

    fn page_retry(&self, page: &PageEntry, _: &App) -> RetryOffer {
        self.retry_offer(&page.plugin)
    }

    fn banner(&self, plugin: &str, id: &str, _: &mut Window, _: &mut App) -> AnyElement {
        let inside = self.element(&At::new(plugin, Point::Banner, id));
        div().w_full().children(inside).into_any_element()
    }

    fn plugin_banner(&self, plugin: &str) -> bool {
        !plugin.is_empty() && plugin != crate::ring::FUYU
    }

    fn inspect_banner(&self, banner: &app_shell_core::arbiter::banner::Banner, action: &str, _: &mut App) -> bool {
        self.inspect(banner, action)
    }

    fn submit_answer(&self, request: &AnswerRequest, cx: &mut App) -> AnswerReply {
        self.submit_request(request, cx)
    }

    fn answer_status(&self, request: &AnswerRequest, _: &mut App) -> AnswerReceipt {
        request.receipt(self.request_status(request))
    }

    fn request_closed(&self, card: &AnswerCard, why: BannerClosed, cx: &mut App) {
        self.close_request(card, why, cx);
    }

    fn banner_seen(&self, visible: Option<(&str, &str)>, cx: &mut App) {
        self.show_banner(visible, cx);
    }

    fn banner_read(&self, plugin: &str, id: &str, read: bool, cx: &mut App) {
        self.mark_read(At::new(plugin, Point::Banner, id), read, cx);
    }

    fn header(&self, entry: &HeaderEntry, window: &mut Window, cx: &mut App) -> AnyElement {
        if entry.key == home::ADJUST {
            return self.adjust_button(window, cx);
        }
        if super::preview::in_settings(window) {
            let inside = self.preview_content(Point::Header, &entry.key, &entry.plugin, window, cx);
            return div().children(inside).into_any_element();
        }
        self.header_view(entry)
    }

    fn headers_seen(&self, keys: &[SharedString], _: &mut App) {
        drop(self.inbox.unbounded_send(Msg::Headers { keys: keys.to_vec() }));
    }

    fn center(&self, entry: &CenterEntry, _: &mut Window, _: &mut App) -> Option<AnyElement> {
        let at = At::of(Point::Center, &entry.key)?;
        if self.failed.borrow().contains(&at) {
            return None;
        }
        self.element(&at).map(IntoElement::into_any_element)
    }

    fn center_seen(&self, key: Option<&SharedString>, _: &mut App) {
        drop(self.inbox.unbounded_send(Msg::Center { key: key.cloned() }));
    }

    fn line_seen(&self, key: Option<&SharedString>, _: &mut App) {
        self.presses.borrow_mut().seen = key.cloned();
        self.sync_line();
    }

    fn line_pressed(&self, key: &SharedString, cx: &mut App) {
        self.rejected_page.take();
        match self.line_press(key) {
            LinePress::Dispatch(at, action) => self.dispatch_bar(at, action),
            LinePress::BlockPage(page) => {
                self.rejected_page.replace(Some(page));
                let me = self.me.clone();
                cx.defer(move |_| {
                    if let Some(bridge) = me.upgrade() {
                        bridge.rejected_page.take();
                    }
                });
            }
            LinePress::Ignore => {}
        }
    }

    fn try_trail(&self, target: &TrailTarget, cx: &mut App) -> TrailReply {
        use std::ops::ControlFlow::{Break, Continue};
        match self.submit_trail(target, cx) {
            Break(reply) => reply,
            Continue(Err(_)) => TrailReply::Rejected,
            Continue(Ok(_)) => TrailReply::Accepted,
        }
    }

    fn submit_trail(&self, target: &TrailTarget, cx: &mut App) -> TrailSubmission {
        Bridge::submit_trail(self, target, cx)
    }

    fn line_over(&self, key: &SharedString, revision: u64, _: &mut App) {
        if let Some(kernel) = self.kernel()
            && let Some(at) = self.presses.borrow_mut().expired_line(&kernel, key, revision)
        {
            kernel.close_line(&at.plugin, at.surface, revision, Closed::Expired);
        }
    }

    fn takes_files(&self, page: &SharedString, _: &App) -> bool {
        self.page_takes(page)
    }

    fn opens_beside(&self, page: &str, by_user: bool, cx: &mut App) -> bool {
        if by_user && self.rejected_page.take().as_deref() == Some(page) {
            return true;
        }
        self.opens_in_a_wing(page, by_user, cx)
    }

    fn escape(&self, page: &SharedString, cx: &mut App) -> bool {
        self.stops_editing(page, cx) || self.capture_page_escape(page).is_some_and(|press| press())
    }

    fn files_dropped(&self, page: &SharedString, paths: Vec<PathBuf>, _: &mut App) {
        if page.as_ref() == home::HOME {
            return;
        }
        self.files_for(page, paths);
    }

    fn told(&self, deed: Deed, cx: &mut App) {
        match deed {
            Deed::PageSeen { key, seen } => self.page_seen(key, seen),
            Deed::TrailPressed { .. } => {}
            Deed::HoverSeen { keys } => self.hovers_seen(&keys),
            Deed::HoverPressed { key, action } => self.hover_pressed(&key, action, cx),
            Deed::BannerPressed { plugin, id, action } => {
                let at = At::new(&plugin, Point::Banner, &id);
                let revision = self.legacy_press_revision(&at);
                if let (Some(kernel), Some(revision)) = (self.kernel(), revision) {
                    use app_kernel::AnswerOutcome;
                    let (action, seal) = convert::unpacked(action);
                    let ticket = kernel.press_banner(&plugin, &id, revision, action, seal);
                    if matches!(ticket.outcome(), AnswerOutcome::Unknown | AnswerOutcome::Queued) {
                        self.forget_inspection(&at);
                    }
                    cx.background_executor().spawn(async move {
                        let outcome = ticket.wait().await;
                        if outcome != AnswerOutcome::Queued {
                            log::warn!("plugins: banner reply for {plugin} revision {revision}: {outcome:?}");
                        }
                    }).detach();
                }
            }
            Deed::Retry { plugin } => self.retry(plugin.to_string(), cx),
            Deed::BannerClosed { plugin, id, why } => {
                let at = At::new(&plugin, Point::Banner, &id);
                if !self.accepts_legacy_close(&at, why) {
                    return;
                }
                let revision = self.drawn_revision(&at);
                if let (Some(kernel), Some(revision)) = (self.kernel(), revision) {
                    kernel.finish_banner(&plugin, &id, revision, convert::closed(why));
                }
                self.release_banner(&at, cx);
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

#[cfg(test)]
#[path = "placed/tests.rs"]
mod bar_tests;

#[cfg(test)]
mod answer_tests {
    use super::*;

    #[gpui::test]
    fn only_the_corrected_request_can_answer_after_an_invalid_replacement(cx: &mut gpui::TestAppContext) {
        use app_shell_ui::{Island, Room};
        use fuyu_api::{Inbound, Outbound, raw};
        use fuyu_view::{Banner, Button, Level, button};
        use crate::offer::fake;

        const PLUGIN: &str = "@one/review";
        const KEY: &str = "Ctrl+Alt+N";
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async {
            let world = fake::World::new();
            world.fakes.script("review", || fake::plain(&[], |message, out| {
                if let Inbound::Command { id, input, .. } = message {
                    if let Some(card) = input {
                        out.said.push(Outbound::Put { surface: Surface::new(Point::Banner, "ask"), content: raw(card).unwrap() });
                    }
                    out.done(*id, serde_json::Value::Null);
                }
                Ok(())
            }));
            world.install(PLUGIN, "review", r#"
                points = [{ kind = "island.banner/v2", id = "ask", title = { zh = "审批", en = "Review" } }]
                commands = [{ id = "post", title = { zh = "发送", en = "Post" } }]"#).await;
            world.up(PLUGIN).await;
            world
        });
        let (bridge, _) = Bridge::new(true);
        bridge.kernel.replace(Some(world.kernel.clone()));
        let host = bridge.clone();
        cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
        let (island, cx) = cx.add_window_view(move |_, _| {
            Island::new(host, Default::default(), Default::default(), Room { width: 1000.0, height: 700.0 })
        });
        cx.simulate_resize(gpui::size(gpui::px(1000.0), gpui::px(700.0)));
        let at = At::new(PLUGIN, Point::Banner, "ask");
        let post = |cx: &mut gpui::VisualTestContext, deny: Button| {
            let card = Banner::new().with_title("Review".into()).with_level(Level::Urgent)
                .with_buttons(vec![button("允许").on(true).seals("draft"), deny.shortcut(KEY)]);
            runtime.block_on(world.kernel.command(PLUGIN, "post", Some(serde_json::json!(card)))).unwrap();
            cx.update(|window, cx| island.update(cx, |island, cx| bridge.placed(&at, island, window, cx)));
            cx.run_until_parked();
            cx.update(|_, cx| island.read(cx).desk().banners().shown().cloned().unwrap())
        };
        let press = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| island.update(cx, |island, cx| island.press_card_key(KEY, window, cx)))
        };
        let deny = Button::icon_only("x", "拒绝");
        let unnamed = post(cx, Button::icon_only("x", "\u{200b}").on(false));
        assert!(unnamed.buttons.is_empty());
        assert!(!press(cx));
        let first = post(cx, deny.clone().on("old"));
        assert_eq!(first.buttons[1].shortcut, KEY);
        let failed = post(cx, deny.clone());
        assert!(failed.buttons.is_empty() && failed.has_view);
        assert!(!press(cx));
        assert!(!world.kernel.take_banner_action(PLUGIN, "ask", failed.revision));
        let fixed = post(cx, deny.on(false));
        assert_eq!(fixed.buttons[1].label, "拒绝");
        cx.executor().advance_clock(std::time::Duration::from_secs(1));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert!(press(cx));
        press(cx);
        for _ in 0..3 {
            runtime.block_on(world.kernel.command(PLUGIN, "post", None)).unwrap();
            cx.run_until_parked();
        }
        runtime.block_on(world.kernel.command(PLUGIN, "post", None)).unwrap();
        let mut deliveries = Vec::new();
        let mut answers = Vec::new();
        let mut closed = Vec::new();
        for (_, text) in fake::lock(&world.fakes.heard).iter() {
            match serde_json::from_str::<Inbound>(text).unwrap() {
                Inbound::Delivery { revision, state, .. } => deliveries.push((revision, state)),
                Inbound::Act { act, .. } => answers.push(act.action),
                Inbound::Closed { why, .. } => closed.push(why),
                _ => {}
            }
        }
        assert_eq!(deliveries, [
            (unnamed.revision, DeliveryState::Unavailable),
            (first.revision, DeliveryState::Shown),
            (failed.revision, DeliveryState::Unavailable),
            (fixed.revision, DeliveryState::Shown),
        ]);
        assert_eq!(answers, [Action::of(&false)]);
        assert_eq!(closed, [Closed::Acted]);
        runtime.block_on(world.kernel.close());
    }

    #[gpui::test]
    fn page_has_body_requires_an_installed_unfailed_tree(cx: &mut gpui::TestAppContext) {
        use app_kit::icon::IconSource;
        use app_shell_ui::Standing;

        let (bridge, _) = Bridge::new(true);
        let at = At::new("@a/head", Point::IslandPage, "main");
        let entry = PageEntry {
            key: "@a/head#main".into(),
            plugin: "@a/head".into(),
            title: "Main".into(),
            icon: IconSource::Name("layers".into()),
            rank: None,
            height: None,
            takes_files: false,
            standing: Standing::Ready,
        };
        assert!(!bridge.page_has_body(&entry));
        let page = cx.new(|_| Page::new(|_| {}));
        bridge.views.borrow_mut().insert(at.clone(), page);
        assert!(!bridge.page_has_body(&entry));
        bridge.trees.borrow_mut().insert(at.clone());
        assert!(bridge.page_has_body(&entry));
        bridge.failed.borrow_mut().insert(at.clone());
        assert!(!bridge.page_has_body(&entry));
        bridge.failed.borrow_mut().remove(&at);
        bridge.replacing.borrow_mut().insert("@a/head".to_owned());
        assert!(!bridge.page_has_body(&entry));
        bridge.replacing.borrow_mut().clear();
        assert!(bridge.page_has_body(&entry));
        assert!(!bridge.page_has_body(&PageEntry {
            standing: Standing::Starting,
            ..entry
        }));
    }
}
