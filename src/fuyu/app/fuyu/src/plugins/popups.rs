use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::{Rc, Weak},
    sync::Arc,
    time::Duration,
};

use app_kernel::{Kernel, Status, WindowAt};
use app_kit::{Size as Step, Theme};
use app_shell_core::{
    place::Rect,
    popup::{Anchor, Refusal, WindowStyle, admit},
    taskbar::{SLOT_WIDTH_RANGE, State, TaskbarSettings},
};
use app_shell_ui::{Popup, PopupDeed, PopupHost, PopupSpec, Stays, taskbar::{Strip, StripHost, StripSpec}};
use app_system_base::flow::PerPlugin;
use fuyu_api::{BoxFuture, Caller, Closed, Failure, Out, Point, PointEntry};
use fuyu_contracts_island::{
    CloseWindow, OpenInstance, UpdateWindow, WindowAt as AskedAt, WindowBounds, WindowHost, WindowInfo, WindowKind,
};
use futures::{StreamExt, channel::{mpsc, oneshot}};
use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext, Entity, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled,
    Task, Window, canvas, div, size,
};
use serde_json::Value;

use super::bridge::{At, Bridge};

const USUAL: (f32, f32) = (380.0, 559.0);
const LEAST: f32 = 240.0;
const MOST: f32 = 900.0;
const AROUND_LIST: f32 = 140.0;
const KEPT: Duration = Duration::from_secs(60);

type Keep = Rc<dyn Fn(Put, &mut App)>;
pub type Put = BTreeMap<String, (i32, i32)>;
type Answer<T> = oneshot::Sender<Result<T, Failure>>;
type Order = Box<dyn FnOnce(&Bridge, &mut App) + Send>;

#[derive(Default)]
pub(super) struct Places {
    put: RefCell<Put>,
    keep: RefCell<Option<Keep>>,
    taskbar: RefCell<TaskbarSettings>,
    changes: PerPlugin<WindowInfo>,
    pub(super) connected: Cell<bool>,
}

struct Orders {
    sender: mpsc::UnboundedSender<Order>,
    changes: PerPlugin<WindowInfo>,
}

fn missing() -> Failure {
    Failure::new(Failure::NOT_FOUND, "window not found")
}

fn unsupported() -> Failure {
    Failure::new(Failure::UNSUPPORTED, "window or requested operation not supported")
}

fn busy() -> Failure {
    Failure::new("busy", "taskbar slot unavailable")
}

impl Orders {
    fn ask<T: Send + 'static>(
        &self, caller: Caller, work: impl FnOnce(&Bridge, &str, &mut App, Answer<T>) + Send + 'static,
    ) -> BoxFuture<'static, Result<T, Failure>> {
        let sender = self.sender.clone();
        Box::pin(async move {
            let owner = caller.plugin().ok_or_else(missing)?.to_owned();
            let (send, receive) = oneshot::channel();
            let gone = || Failure::new(Failure::NOT_READY, "window host unavailable");
            sender.unbounded_send(Box::new(move |bridge, cx| {
                if !send.is_canceled() {
                    work(bridge, &owner, cx, send);
                }
            })).map_err(|_| gone())?;
            receive.await.map_err(|_| gone())?
        })
    }
}

impl WindowHost for Orders {
    fn open_window(&self, caller: Caller, request: OpenInstance) -> BoxFuture<'_, Result<(), Failure>> {
        if !caller.by_user {
            return Box::pin(async { Err(unsupported()) });
        }
        self.ask(caller, move |bridge, plugin, cx, send| {
            match bridge.show_window(plugin, request, false, cx) {
                Ok(host) => host.answer_when_shown(send),
                Err(error) => _ = send.send(Err(error)),
            }
        })
    }

    fn close_window(&self, caller: Caller, request: CloseWindow) -> BoxFuture<'_, Result<(), Failure>> {
        self.ask(caller, move |bridge, plugin, cx, send| {
            let at = At::new(plugin, Point::Window, &request.window);
            let held = bridge.popups.borrow().contains_key(&at);
            let result = if held { Ok(()) } else { bridge.declaration(&at).map(drop) };
            _ = send.send(result.map(|()| bridge.remove_window(&at, cx)));
        })
    }

    fn update_window(&self, caller: Caller, request: UpdateWindow) -> BoxFuture<'_, Result<(), Failure>> {
        let by_user = caller.by_user;
        self.ask(caller, move |bridge, plugin, cx, send| {
            match bridge.change_window(plugin, request, by_user, cx) {
                Ok(Some(host)) => host.answer_when_shown(send),
                Ok(None) => _ = send.send(Ok(())),
                Err(error) => _ = send.send(Err(error)),
            }
        })
    }

    fn windows(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<Vec<WindowInfo>, Failure>> {
        self.ask(caller, |bridge, plugin, _, send| {
            let mut windows: Vec<_> = bridge.popups.borrow().iter()
                .filter(|(at, _)| &*at.plugin == plugin)
                .map(|(_, held)| held.host.info.borrow().clone()).collect();
            windows.sort_by(|a, b| a.id.cmp(&b.id));
            _ = send.send(Ok(windows));
        })
    }

    fn window_changed(&self, caller: Caller, out: Out<WindowInfo>) -> BoxFuture<'static, Result<(), Failure>> {
        match caller.plugin() {
            Some(plugin) => self.changes.listen(plugin, out),
            None => Box::pin(async { Err(missing()) }),
        }
    }
}

#[derive(Clone)]
enum Native {
    Popup(Entity<Popup>),
    Strip(Entity<Strip>),
}

#[derive(Clone)]
pub(super) struct Held {
    native: Native,
    host: Rc<Inside>,
}

impl Held {
    fn popup(&self) -> Option<Entity<Popup>> {
        match &self.native {
            Native::Popup(popup) => Some(popup.clone()),
            Native::Strip(_) => None,
        }
    }
}

fn stays(point: &PointEntry) -> Option<Stays> {
    let aimed = ["at", "at_setting"].iter().any(|name| point.extra.contains_key(*name));
    let remember = point.extra.get("remember").and_then(Value::as_bool);
    match WindowKind::of(point)? {
        WindowKind::Popup => Some(Stays::WhileUsed),
        WindowKind::Small | WindowKind::Normal if remember.unwrap_or(!aimed) => Some(Stays::UntilClosedWhereItWasPut),
        _ => Some(Stays::UntilClosed),
    }
}

fn anchor(kernel: &Kernel, plugin: &str, point: &PointEntry, stays: Stays) -> Anchor {
    let coordinate = |name: &str| i32::try_from(point.extra.get(name)?.as_i64()?).ok();
    if let Some(xy) = coordinate("x").zip(coordinate("y")) {
        return Anchor::At(xy);
    }
    match kernel.chosen(plugin, &point.extra, "at").as_deref() {
        Some("center") => Anchor::Center,
        None if stays != Stays::WhileUsed => Anchor::Center,
        _ => Anchor::Pointer,
    }
}

fn wanted(point: &PointEntry) -> (f32, f32) {
    let asked = |name: &str, usual: f32| point.extra.get(name).and_then(Value::as_f64).map_or(usual, |side| side as f32);
    let (usual, most) = match WindowKind::of(point) {
        Some(WindowKind::Taskbar) => return (asked("width", 280.0).clamp(*SLOT_WIDTH_RANGE.start() as f32, *SLOT_WIDTH_RANGE.end() as f32), 48.0),
        Some(WindowKind::Normal) => ((760.0, 540.0), 8192.0),
        Some(WindowKind::Side) => ((420.0, USUAL.1), 8192.0),
        _ => (USUAL, MOST),
    };
    (asked("width", usual.0).clamp(LEAST, most), asked("height", usual.1).clamp(LEAST, most))
}

fn bounds(frame: Rect) -> WindowBounds {
    WindowBounds { x: frame.left, y: frame.top, width: frame.width as u32, height: frame.height as u32 }
}

fn strip_spec(info: &WindowInfo) -> StripSpec {
    StripSpec { name: info.title.clone().into(), width: f64::from(info.bounds.width), screen: None }
}

struct Inside {
    bridge: Weak<Bridge>,
    at: At,
    window: Cell<Option<AnyWindowHandle>>,
    stays: Stays,
    parent: Option<At>,
    info: RefCell<WindowInfo>,
    hidden: Cell<bool>,
    ready: Cell<bool>,
    pending: RefCell<Vec<Answer<()>>>,
}

impl Inside {
    fn bridge(&self) -> Option<Rc<Bridge>> {
        self.bridge.upgrade().filter(|bridge| {
            bridge.popups.borrow().get(&self.at).is_some_and(|held| std::ptr::eq(self, &*held.host))
        })
    }

    fn answer_when_shown(&self, send: Answer<()>) {
        if self.info.borrow().visible {
            _ = send.send(Ok(()));
        } else {
            self.pending.borrow_mut().push(send);
        }
    }

    fn answered(&self, result: Result<(), Failure>) {
        for send in self.pending.take() {
            _ = send.send(result.clone());
        }
    }

    fn fail(&self, error: Failure, cx: &mut App) {
        let Some(bridge) = self.bridge() else { return };
        self.answered(Err(error.clone()));
        bridge.refused(&self.at, error);
        bridge.remove_window(&self.at, cx);
    }

    fn seen(&self, bridge: &Bridge, own: Option<AnyWindowHandle>, cx: &mut App) {
        let seen = own.is_some();
        self.window.set(own);
        let changed = self.info.borrow().visible != seen;
        self.info.borrow_mut().visible = seen;
        if changed {
            bridge.surface_seen(&self.at, seen, cx);
            if !seen {
                bridge.views.borrow_mut().remove(&self.at);
                bridge.rooms.borrow_mut().remove(&self.at);
            }
            self.publish(bridge);
        }
        if seen {
            self.ready.set(true);
            self.answered(Ok(()));
        }
    }

    fn publish(&self, bridge: &Bridge) {
        bridge.places.changes.send(&self.at.plugin, &self.info.borrow());
    }

    fn frame(&self, bridge: &Bridge, frame: Rect, through: bool, cx: &mut App) {
        let now = bounds(frame);
        let mut info = self.info.borrow_mut();
        if info.bounds == now && info.click_through == through {
            return;
        }
        info.bounds = now;
        info.click_through = through;
        drop(info);
        if self.ready.get() {
            self.publish(bridge);
        }
        bridge.follow_previews(&self.at, cx);
    }
}

impl StripHost for Inside {
    fn content(&self, _: &mut Window, _: &mut App) -> AnyElement {
        let inside = self.bridge().and_then(|bridge| bridge.element(&self.at));
        div().size_full().overflow_hidden().children(inside).into_any_element()
    }

    fn placed(&self, state: State, shown: Option<(AnyWindowHandle, Rect)>, cx: &mut App) {
        let Some(bridge) = self.bridge() else { return };
        if let Some((window, frame)) = shown.filter(|_| !self.hidden.get()) {
            self.frame(&bridge, frame, false, cx);
            bridge.measured(&self.at, (frame.width as u32, frame.height as u32), cx);
            self.seen(&bridge, Some(window), cx);
            drop(window.update(cx, |_, window, _| window.refresh()));
        } else if !self.ready.get() && !self.hidden.get() {
            let why = if matches!(state, State::Upright | State::NoBar) { unsupported() } else { busy() };
            self.fail(why, cx);
        } else {
            self.answered(Err(busy()));
            self.seen(&bridge, None, cx);
        }
    }

    fn failed(&self, cx: &mut App) {
        self.fail(unsupported(), cx);
    }
}

impl PopupHost for Inside {
    fn content(&self, _: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Theme::of(cx);
        let inside = self.bridge().and_then(|bridge| bridge.element(&self.at));
        let toasts = inside.as_ref().and_then(|view| view.read(cx).toasts());
        let (host, at) = (self.bridge.clone(), self.at.clone());
        let measure = canvas(move |bounds, window, cx| {
            let Some(bridge) = host.upgrade() else { return };
            let own = bridge.popups.borrow().get(&at).and_then(|held| held.host.window.get());
            if own == Some(window.window_handle()) {
                bridge.measured(&at, (f32::from(bounds.size.width) as u32, f32::from(bounds.size.height) as u32), cx);
            }
        }, |_, (), _, _| {}).absolute().size_full();
        let body = div()
            .id(SharedString::from(format!("plugin-popup {}#{}", self.at.plugin, self.at.surface.id)))
            .size_full()
            .overflow_y_scroll()
            .children(inside);
        let content = div().relative().size_full().child(measure).child(body).children(toasts);
        div().size_full().px(theme.space(Step::S)).pb(theme.space(Step::S)).child(content).into_any_element()
    }

    fn escape(&self, _: &mut App) -> bool {
        self.bridge().is_some_and(|bridge| bridge.takes_escape(&self.at))
    }

    fn told(&self, deed: PopupDeed, window: &mut Window, cx: &mut App) {
        let Some(bridge) = self.bridge() else { return };
        match deed {
            PopupDeed::Pinned(place) if self.stays != Stays::UntilClosed => bridge.put_down(&self.at, place, cx),
            PopupDeed::Pinned(_) => {}
            PopupDeed::Seen(true) if !self.hidden.get() => self.seen(&bridge, Some(window.window_handle()), cx),
            PopupDeed::Seen(true) => {}
            PopupDeed::Seen(false) => {
                if bridge.popup(&self.at).is_some_and(|popup| popup.read(cx).is_open()) {
                    return;
                }
                if self.hidden.get() {
                    self.seen(&bridge, None, cx);
                } else {
                    bridge.remove_window(&self.at, cx);
                }
            }
        }
        window.refresh();
    }

    fn changed(&self, frame: Rect, through: bool, cx: &mut App) {
        if !self.hidden.get() && let Some(bridge) = self.bridge() {
            self.frame(&bridge, frame, through, cx);
        }
    }

    fn failed(&self, cx: &mut App) {
        self.fail(unsupported(), cx);
    }
}

impl Bridge {
    pub fn window_host(&self, cx: &mut App) -> Arc<dyn WindowHost> {
        self.places.connected.set(true);
        let (sender, mut orders) = mpsc::unbounded::<Order>();
        let me = self.me.clone();
        cx.spawn(async move |cx| {
            while let Some(order) = orders.next().await {
                let Some(bridge) = me.upgrade() else { break };
                cx.update(|cx| order(&bridge, cx));
            }
        }).detach();
        Arc::new(Orders { sender, changes: self.places.changes.clone() })
    }

    pub fn set_taskbar(&self, settings: TaskbarSettings, cx: &mut App) {
        self.places.taskbar.replace(settings.cleaned());
        let active = self.popups.borrow().iter().find_map(|(at, held)| matches!(held.native, Native::Strip(_)).then(|| at.clone()));
        if let Some(at) = active && !self.chosen(&at) {
            self.remove_window(&at, cx);
        }
    }

    fn chosen(&self, at: &At) -> bool {
        let key = format!("{}/{}", at.plugin, at.surface.id);
        self.places.taskbar.borrow().chosen(&[&key]).is_some()
    }

    pub fn sync_windows(&self, cx: &mut App) {
        let Some(kernel) = self.kernel() else { return };
        self.set_taskbar(self.places.taskbar.take(), cx);
        let held: Vec<_> = self.popups.borrow().keys().cloned().collect();
        for at in held {
            let replacing = matches!(kernel.status(&at.plugin), Some(Status::Starting | Status::Updating | Status::Waiting { .. }));
            if !replacing && self.declaration(&at).is_err() {
                self.remove_window(&at, cx);
            }
        }
    }

    pub fn screens_changed(&self, cx: &mut App) {
        let windows: Vec<_> = self.popups.borrow().values().filter_map(Held::popup).collect();
        for popup in windows {
            popup.update(cx, |popup, cx| popup.hear(app_shell_native::Moment::ScreensChanged, cx));
        }
    }

    fn declaration(&self, at: &At) -> Result<PointEntry, Failure> {
        let kernel = self.kernel().ok_or_else(missing)?;
        let id = at.surface.id.split('#').next().ok_or_else(missing)?;
        let owner = kernel.plugins().into_iter().find(|plugin| plugin.id == at.plugin).ok_or_else(missing)?;
        if matches!(owner.status, Status::Off { .. } | Status::NotNeeded | Status::Broken { .. }) {
            return Err(missing());
        }
        let manifest = owner.manifest.ok_or_else(missing)?;
        let point = manifest.points.iter().find(|point| point.kind == Point::Window && point.id == id).ok_or_else(missing)?;
        if WindowKind::of(point) == Some(WindowKind::Taskbar)
            && manifest.points.iter().find(|one| WindowKind::of(one) == Some(WindowKind::Taskbar)).is_some_and(|one| one.id != id)
        {
            return Err(busy());
        }
        Ok(point.clone())
    }

    fn refused(&self, at: &At, error: Failure) {
        log::warn!("plugins: cannot open {}: {error}", at.name());
        if let Some(kernel) = self.kernel() {
            kernel.closed(&at.plugin, at.surface.clone(), Closed::HandedBack);
        }
    }

    pub fn press_popup(&self, plugin: &str, id: &str, cx: &mut App) {
        self.request_window(plugin, id, None, true, cx);
    }

    pub(super) fn open_popup(&self, plugin: &str, id: &str, at: Option<WindowAt>, cx: &mut App) {
        let at = at.map(|at| match at {
            WindowAt::Pointer => AskedAt::Pointer,
            WindowAt::Center => AskedAt::Center,
        });
        self.request_window(plugin, id, at, false, cx);
    }

    fn request_window(&self, plugin: &str, id: &str, at: Option<AskedAt>, press: bool, cx: &mut App) {
        let request = OpenInstance { window: id.to_owned(), instance: None, at };
        if let Err(error) = self.show_window(plugin, request, press, cx) {
            self.refused(&At::new(plugin, Point::Window, id), error);
        }
    }

    fn show_window(&self, plugin: &str, request: OpenInstance, press: bool, cx: &mut App) -> Result<Rc<Inside>, Failure> {
        request.validate()?;
        let at = At::new(plugin, Point::Window, &request.id());
        let point = self.declaration(&at)?;
        let (width, height) = wanted(&point);
        let info = WindowInfo::declared(&point, request.id(), self.locale(), width as u32, height as u32)?;
        let asked = match request.at {
            at if info.kind == WindowKind::Taskbar && (request.instance.is_some() || at.is_some()) => return Err(unsupported()),
            Some(AskedAt::Pointer) => Some(Anchor::Pointer),
            Some(AskedAt::Center) => Some(Anchor::Center),
            Some(_) => return Err(unsupported()),
            None => None,
        };
        let stays = stays(&point).ok_or_else(unsupported)?;
        let kernel = self.kernel().ok_or_else(missing)?;
        let aim = anchor(&kernel, plugin, &point, stays);
        let existing = self.popups.borrow().get(&at).cloned();
        let held = match existing {
            Some(held) => held,
            None => self.make_window(&at, &point, info, stays, aim, cx)?,
        };
        let host = held.host;
        let hidden = host.hidden.replace(false);
        self.hold_parent(&host, cx);
        match held.native {
            Native::Popup(popup) => {
                popup.update(cx, |popup, cx| {
                    if hidden && host.info.borrow().click_through {
                        popup.click_through(false, cx);
                    } else if !hidden {
                        popup.aim_from(aim);
                    }
                    if press {
                        popup.press(cx);
                    } else {
                        popup.open_at(asked, cx);
                    }
                });
                if !popup.read(cx).is_open() {
                    self.remove_window(&at, cx);
                }
            }
            Native::Strip(_) if press && host.ready.get() && !hidden => self.remove_window(&at, cx),
            Native::Strip(strip) => {
                strip.update(cx, |strip, cx| strip.hide(false, cx));
                if host.ready.get() && strip.read(cx).state() != State::Shown {
                    return Err(busy());
                }
            }
        }
        Ok(host)
    }

    fn make_window(
        &self, at: &At, point: &PointEntry, info: WindowInfo, stays: Stays, aim: Anchor, cx: &mut App,
    ) -> Result<Held, Failure> {
        let strip = info.kind == WindowKind::Taskbar;
        let windows = self.popups.borrow();
        let used = windows.iter().map(|(key, held)| (at.plugin == key.plugin, matches!(held.native, Native::Strip(_))));
        admit(used, strip, !strip || cfg!(windows), !strip || self.chosen(at)).map_err(|why| match why {
            Refusal::Unsupported => unsupported(),
            Refusal::TaskbarBusy => busy(),
            Refusal::PluginLimit => Failure::new("busy", "a plugin may have at most 8 windows"),
            Refusal::TotalLimit => Failure::new("busy", "at most 24 plugin windows may be open"),
        })?;
        drop(windows);
        let parent = if info.kind == WindowKind::Side {
            let beside = point.extra.get("beside").and_then(Value::as_str)
                .ok_or_else(|| Failure::new(Failure::BAD_PARAMS, "a side preview needs beside"))?;
            let key = At::new(&at.plugin, Point::Window, beside);
            let source = self.popup(&key).filter(|_| self.shown.borrow().contains(&key)).ok_or_else(missing)?;
            Some((key, source))
        } else {
            None
        };
        let style = WindowStyle { normal: info.kind == WindowKind::Normal, topmost: info.topmost, click_through: info.click_through };
        let name = info.title.clone().into();
        let room = size(info.bounds.width as f32, info.bounds.height as f32);
        let host = Rc::new(Inside {
            bridge: self.me.clone(), at: at.clone(), window: Cell::default(), stays,
            parent: parent.as_ref().map(|(key, _)| key.clone()), info: RefCell::new(info),
            hidden: Cell::default(), ready: Cell::default(), pending: RefCell::default(),
        });
        let native = if strip {
            let spec = strip_spec(&host.info.borrow());
            Native::Strip(cx.new(|cx| Strip::new(spec, host.clone(), cx)))
        } else {
            let pinned = self.places.put.borrow().get(&at.name()).copied().filter(|_| stays != Stays::UntilClosed);
            let spec = PopupSpec { name, size: room, anchor: aim, pinned, keep: Some(KEPT), stays };
            let native = self.places.connected.get();
            let popup = cx.new(|cx| Popup::new(spec, host.clone(), cx).managed(style, native));
            if let Some((_, source)) = parent {
                let frame = source.read(cx).frame_on_screen().ok_or_else(unsupported)?;
                popup.update(cx, |popup, cx| popup.beside(frame, cx));
            }
            Native::Popup(popup)
        };
        let held = Held { native, host };
        self.popups.borrow_mut().insert(at.clone(), held.clone());
        Ok(held)
    }

    pub fn keeps_windows(&self, put: Put, keep: impl Fn(Put, &mut App) + 'static) {
        self.places.connected.set(true);
        *self.places.put.borrow_mut() = put;
        *self.places.keep.borrow_mut() = Some(Rc::new(keep));
    }

    fn put_down(&self, at: &At, place: Option<(i32, i32)>, cx: &mut App) {
        let latest = {
            let key = at.name();
            let mut put = self.places.put.borrow_mut();
            match place {
                Some(place) => put.insert(key, place),
                None => put.remove(&key),
            };
            put.clone()
        };
        let keep = self.places.keep.borrow().clone();
        if let Some(keep) = keep {
            keep(latest, cx);
        }
    }

    fn change_window(&self, plugin: &str, request: UpdateWindow, by_user: bool, cx: &mut App) -> Result<Option<Rc<Inside>>, Failure> {
        let at = At::new(plugin, Point::Window, &request.id);
        self.declaration(&at)?;
        let held = self.popups.borrow().get(&at).cloned().ok_or_else(missing)?;
        let host = held.host;
        let current = host.info.borrow().clone();
        let mut next = current.updated(&request, by_user)?;
        let show = request.visible == Some(true) && host.hidden.get();
        if !host.ready.get() {
            return Err(Failure::new("busy", "window is opening"));
        }
        let hide = request.visible == Some(false);
        match held.native {
            Native::Popup(popup) => {
                popup.update(cx, |popup, cx| {
                    if next.topmost != current.topmost && !popup.topmost(next.topmost) {
                        return Err(unsupported());
                    }
                    if next.title != current.title {
                        popup.title(next.title.clone().into(), cx);
                    }
                    if next.click_through != current.click_through {
                        popup.click_through(next.click_through, cx);
                    }
                    if hide {
                        popup.close(cx);
                    }
                    if let Some(b) = request.bounds {
                        popup.move_resize(Rect::new(b.x, b.y, b.width as i32, b.height as i32), cx);
                    }
                    if show {
                        popup.open(cx);
                    }
                    Ok(())
                })?;
            }
            Native::Strip(strip) => strip.update(cx, |strip, cx| {
                strip.set_spec(strip_spec(&next), cx);
                if let Some(visible) = request.visible {
                    strip.hide(!visible, cx);
                }
            }),
        }
        if current.visible && !hide {
            next.bounds = current.bounds;
        }
        host.info.replace(next);
        if let Some(visible) = request.visible {
            host.hidden.set(!visible);
            self.hold_parent(&host, cx);
        }
        if hide {
            host.answered(Err(Failure::new(Failure::CANCELLED, "window hidden")));
            self.close_previews(&at, cx);
            host.seen(self, None, cx);
        } else if *host.info.borrow() != current {
            host.publish(self);
        }
        Ok(show.then_some(host))
    }

    fn popup(&self, at: &At) -> Option<Entity<Popup>> {
        self.popups.borrow().get(at).and_then(Held::popup)
    }

    fn previews(&self, at: &At) -> Vec<At> {
        self.popups.borrow().iter().filter(|(_, held)| held.host.parent.as_ref() == Some(at)).map(|(key, _)| key.clone()).collect()
    }

    fn follow_previews(&self, at: &At, cx: &mut App) {
        let Some(frame) = self.popup(at).and_then(|popup| popup.read(cx).frame_on_screen()) else { return };
        for preview in self.previews(at) {
            if let Some(popup) = self.popup(&preview) {
                popup.update(cx, |popup, cx| popup.beside(frame, cx));
            }
        }
    }

    fn hold_parent(&self, host: &Inside, cx: &mut App) {
        let Some(parent) = &host.parent else { return };
        let Some(popup) = self.popup(parent) else { return };
        let held = self.popups.borrow().values().any(|child| child.host.parent.as_ref() == Some(parent) && !child.host.hidden.get());
        popup.update(cx, |popup, cx| popup.hold_open(held, cx));
    }

    fn close_previews(&self, at: &At, cx: &mut App) {
        for preview in self.previews(at) {
            self.remove_window(&preview, cx);
        }
    }

    fn remove_window(&self, at: &At, cx: &mut App) {
        let Some(held) = self.popups.borrow_mut().remove(at) else { return };
        self.close_previews(at, cx);
        let host = held.host;
        if let Native::Popup(popup) = held.native {
            if host.stays == Stays::UntilClosedWhereItWasPut && popup.read(cx).is_open()
                && let Some(frame) = popup.read(cx).frame_on_screen()
            {
                self.put_down(at, Some((frame.left, frame.top)), cx);
            }
            popup.update(cx, Popup::close);
        }
        self.hold_parent(&host, cx);
        host.answered(Err(Failure::new(Failure::CANCELLED, "window closed")));
        host.info.borrow_mut().closed = true;
        if host.info.borrow().visible {
            host.seen(self, None, cx);
        } else {
            host.publish(self);
        }
        self.views.borrow_mut().remove(at);
        self.drawn.borrow_mut().remove(at);
        self.escaped.borrow_mut().remove(at);
        self.escape_forgotten(at);
    }

    pub(super) fn close_popup(&self, plugin: &str, id: &str, cx: &mut App) {
        self.remove_window(&At::new(plugin, Point::Window, id), cx);
    }

    pub(super) fn popups_gone(&self, plugin: &Arc<str>, cx: &mut App) {
        let gone: Vec<_> = self.popups.borrow().keys().filter(|at| at.plugin == *plugin).cloned().collect();
        for at in gone {
            self.remove_window(&at, cx);
        }
    }

    pub(super) fn popup_room(&self, at: &At) -> Option<(u32, u32)> {
        self.rooms.borrow().get(at).copied().filter(|_| at.surface.point == Point::Window)
    }

    pub fn leave(&self, plugin: &str, cx: &mut App) -> Task<bool> {
        let open = self.popups.borrow().iter().filter(|(at, _)| &*at.plugin == plugin)
            .filter_map(|(_, held)| held.popup()).filter(|popup| popup.read(cx).is_open())
            .max_by_key(|popup| popup.read(cx).in_front());
        let Some(popup) = open else { return Task::ready(false) };
        let (left, plugin) = (popup.update(cx, Popup::leave), plugin.to_owned());
        cx.spawn(async move |_| {
            let result = left.await.inspect_err(|why| log::info!("the window under the pop-up of {plugin} did not come back: {why:?}")).is_ok();
            drop(popup);
            result
        })
    }

    pub(super) fn tallest_list(&self, at: &At) -> Option<f32> {
        if at.surface.point == Point::Tray {
            return Some(app_shell_ui::tray::CARD_ROOM.1 as f32);
        }
        self.popup_room(at).map(|(_, height)| (height as f32 - AROUND_LIST).max(LEAST - AROUND_LIST))
    }

    pub(super) fn in_window(&self, at: &At, window: &mut Window, cx: &mut App, work: impl FnOnce(&mut Window, &mut App)) {
        let visible = || self.shown.borrow().contains(at);
        let own = match at.surface.point {
            Point::Tray => self.tray_window.get().filter(|_| visible()),
            Point::Window => self.popups.borrow().get(at).and_then(|held| held.host.window.get()).filter(|_| visible()),
            _ => match self.wings.window_of(at) {
                Some(wing) => Some(wing),
                None => return work(window, cx),
            },
        };
        if let Some(own) = own {
            drop(own.update(cx, |_, window, cx| {
                work(window, cx);
                window.refresh();
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn point(said: Value) -> PointEntry {
        serde_json::from_value(said).expect("a point")
    }

    #[test]
    fn a_pop_up_has_the_usual_size_unless_the_manifest_asks_for_another() {
        let usual = point(json!({ "kind": "plugin-window/v1", "id": "popup", "title": { "zh": "一", "en": "one" }, "window": "popup" }));
        assert_eq!(stays(&usual), Some(Stays::WhileUsed));
        assert_eq!(wanted(&usual), USUAL);
        let wide = point(json!({ "kind": "plugin-window/v1", "id": "popup", "title": { "zh": "一", "en": "one" }, "window": "popup", "width": 640, "height": 90000 }));
        assert_eq!(wanted(&wide), (640.0, MOST));
    }

    #[gpui::test]
    fn where_a_window_was_put_is_kept_and_forgotten_when_unpinned(cx: &mut gpui::TestAppContext) {
        let kept: Rc<RefCell<Put>> = Rc::default();
        let hears = Rc::clone(&kept);
        let (bridge, _teller) = Bridge::new(true);
        bridge.keeps_windows(Put::from([("@a/one#small".into(), (40, 60))]), move |put, _| *hears.borrow_mut() = put);
        let popup = At::new("@a/one", Point::Window, "popup");
        cx.update(|cx| bridge.put_down(&popup, Some((70, 80)), cx));
        assert_eq!(*kept.borrow(), Put::from([("@a/one#small".into(), (40, 60)), ("@a/one#popup".into(), (70, 80))]));
        cx.update(|cx| bridge.put_down(&popup, None, cx));
        assert_eq!(*kept.borrow(), Put::from([("@a/one#small".into(), (40, 60))]));
    }

    #[test]
    fn other_windows_and_pages_are_no_pop_ups() {
        for other in [
            json!({ "kind": "plugin-window/v1", "id": "small", "title": { "zh": "一", "en": "one" }, "window": "panel" }),
            json!({ "kind": "island.page/v2", "id": "main", "title": { "zh": "一", "en": "one" }, "window": "popup" }),
        ] {
            assert_eq!(stays(&point(other)), None);
        }
    }

    #[test]
    fn a_small_window_remembers_its_place_unless_the_manifest_says_where_it_goes() {
        let small = |more: &str| {
            let said = format!(r#"{{ "kind": "plugin-window/v1", "id": "w", "title": {{ "zh": "一", "en": "one" }}, "window": "small"{more} }}"#);
            stays(&serde_json::from_str(&said).expect("a point"))
        };
        assert_eq!(small(""), Some(Stays::UntilClosedWhereItWasPut));
        assert_eq!(small(r#", "at": "center""#), Some(Stays::UntilClosed));
        assert_eq!(small(r#", "at_setting": "place""#), Some(Stays::UntilClosed));
    }
}
