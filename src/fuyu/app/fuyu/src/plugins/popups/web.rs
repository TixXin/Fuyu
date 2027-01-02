mod files;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
use mac as system;
#[cfg(windows)]
mod win;
#[cfg(windows)]
use win as system;

use std::{
    collections::BTreeSet,
    path::PathBuf,
    rc::{Rc, Weak},
    time::{Duration, Instant},
};

use app_kit::{Lang, Look, Theme, button::{Button, ButtonStyle}, empty::{Empty, EmptyKind}};
use fuyu_api::{Failure, Json, PageMisfit, Point, PointEntry};
use fuyu_contracts_island::{PAGE_MESSAGE_BYTES, PageMessage};
use futures::{StreamExt, channel::mpsc};
use gpui::{
    AnyElement, App, AppContext, AsyncWindowContext, Bounds, Context, Entity, Hsla, IntoElement, ParentElement, Pixels, Render, Rgba, Styled, Subscription, Task, WeakEntity,
    Window, canvas, div,
};
use serde::Deserialize;
use serde_json::json;
use wry::{
    NewWindowResponse, PermissionResponse, Rect, WebContext, WebView, WebViewBuilder,
    dpi::{LogicalPosition, LogicalSize},
    http::Response,
};

use super::{Inside, Native, missing, unsupported};
use crate::plugins::bridge::{At, Bridge};

pub(super) use system::Readers;

const SCHEME: &str = "fuyu-page";
const SCRIPT: &str = include_str!("web/bridge.js");
const RUNTIME: &str = "https://developer.microsoft.com/microsoft-edge/webview2/";
const WAITING: usize = 64;
const HEARD: usize = 256;
const BETWEEN_LINKS: Duration = Duration::from_secs(1);

#[derive(Clone, Debug)]
pub(super) struct PageFile {
    pub folder: PathBuf,
    pub name: String,
    pub is_native: bool,
    pub misfit: Option<PageMisfit>,
    pub owner: Option<std::sync::Weak<fuyu_api::Manifest>>,
}

impl PageFile {
    pub fn new(package: &std::path::Path, path: &str) -> Option<Self> {
        let (folder, name) = path.rsplit_once('/')?;
        Some(Self { folder: package.join(folder), name: name.to_owned(), is_native: false, misfit: None, owner: None })
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Said {
    Send(Json),
    Ready(()),
    Close(()),
    #[serde(skip)]
    Link(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Trouble {
    Missing,
    Failed,
}

pub(super) struct WebPane {
    host: Weak<Inside>,
    view: Option<Rc<WebView>>,
    readers: Option<Readers>,
    trouble: Option<Trouble>,
    is_ready: bool,
    waiting: Vec<String>,
    look: String,
    bounds: Bounds<Pixels>,
    placed: Bounds<Pixels>,
    linked: Option<Instant>,
    _made: Task<()>,
    _fronted: Subscription,
}

pub(super) fn color(color: Hsla) -> String {
    let Rgba { r, g, b, a } = color.into();
    let part = |part: f32| (part * 255.0).round() as u8;
    format!("rgb({} {} {} / {a:.3})", part(r), part(g), part(b))
}

pub(super) fn look(theme: &Theme) -> Json {
    let colors = theme.colors;
    json!({
        "dark": theme.look == Look::Dark,
        "contrast": theme.contrast,
        "language": if theme.lang == Lang::Zh { "zh" } else { "en" },
        "font": "system-ui, sans-serif",
        "colors": {
            "base": color(colors.base), "surface": color(colors.surface), "card": color(colors.card), "popup": color(colors.popup),
            "text": color(colors.text), "dim": color(colors.dim), "line": color(colors.line), "hover": color(colors.hover),
            "accent": color(colors.accent), "on-accent": color(colors.on_accent),
            "good": color(colors.good), "warn": color(colors.warn), "danger": color(colors.danger), "info": color(colors.info),
        },
    })
}

fn rect(bounds: Bounds<Pixels>) -> Rect {
    Rect {
        position: LogicalPosition::new(f32::from(bounds.left()), f32::from(bounds.top())).into(),
        size: LogicalSize::new(f32::from(bounds.size.width), f32::from(bounds.size.height)).into(),
    }
}

fn origin(plugin: &str) -> String {
    let host = files::host(plugin);
    if cfg!(windows) { format!("https://{SCHEME}.{host}/") } else { format!("{SCHEME}://{host}/") }
}

fn is_own(url: &str, origin: &str) -> bool {
    url.starts_with(origin) || url == "about:blank"
}

fn read(text: &str) -> Option<Said> {
    if text.len() > PAGE_MESSAGE_BYTES + 64 {
        log::warn!("plugins: a page sent a message over 256 KB");
        return None;
    }
    serde_json::from_str(text).ok()
}

struct Plan {
    page: PageFile,
    plugin: String,
    data: PathBuf,
    look: String,
    bounds: Bounds<Pixels>,
    told: mpsc::Sender<Said>,
    pool: gpui::BackgroundExecutor,
}

fn build(plan: Plan, parent: &system::Parent) -> wry::Result<WebView> {
    let Plan { page, plugin, data, look, bounds, told, pool } = plan;
    let own = origin(&plugin);
    let tell = move |said: Said| {
        if told.clone().try_send(said).is_err() {
            log::warn!("plugins: the page of {plugin} speaks faster than it is heard");
        }
    };
    let (links, windows, messages) = (tell.clone(), tell.clone(), tell);
    let (asked, spoke) = (own.clone(), own.clone());
    let mut context = WebContext::new(Some(data));
    let builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_bounds(rect(bounds))
        .with_incognito(true)
        .with_devtools(cfg!(debug_assertions))
        .with_focused(false)
        .with_hotkeys_zoom(false)
        .with_autoplay(false)
        .with_general_autofill_enabled(false)
        .with_initialization_script(SCRIPT.replace("__LOOK__", &look))
        .with_permission_handler(|_| PermissionResponse::Deny)
        .with_download_started_handler(|_, _| false)
        .with_new_window_req_handler(move |url, _| {
            windows(Said::Link(url));
            NewWindowResponse::Deny
        })
        .with_navigation_handler(move |url| {
            let own = is_own(&url, &asked);
            if !own {
                links(Said::Link(url));
            }
            own
        })
        .with_ipc_handler(move |request| {
            if is_own(&request.uri().to_string(), &spoke) && let Some(said) = read(request.body()) {
                messages(said);
            }
        })
        .with_asynchronous_custom_protocol(SCHEME.into(), move |_, request, responder| {
            let (folder, path) = (page.folder.clone(), request.uri().path().to_owned());
            pool.spawn(async move {
                let body = files::read(&folder, &path);
                let answer = Response::builder()
                    .status(if body.is_some() { 200 } else { 404 })
                    .header("Content-Type", files::kind(&path))
                    .header("Content-Security-Policy", files::POLICY)
                    .header("X-Content-Type-Options", "nosniff")
                    .header("Cache-Control", "no-store")
                    .body(body.unwrap_or_default());
                match answer {
                    Ok(answer) => responder.respond(answer),
                    Err(error) => log::warn!("plugins: a page could not be answered: {error}"),
                }
            }).detach();
        });
    #[cfg(windows)]
    let builder = {
        use wry::WebViewBuilderExtWindows;
        builder.with_https_scheme(true).with_browser_accelerator_keys(false)
    };
    builder.with_url(format!("{own}{}", files::encode_segment(&page.name))).build_as_child(parent)
}

impl WebPane {
    pub fn new(host: &Rc<Inside>, page: PageFile, window: &mut Window, cx: &mut App) -> Entity<Self> {
        let (weak, plugin) = (Rc::downgrade(host), host.at.plugin.to_string());
        let data = host.bridge.upgrade().and_then(|bridge| bridge.data.borrow().clone()).unwrap_or_else(std::env::temp_dir).join(".web");
        let look = look(&Theme::of(cx)).to_string();
        cx.new(|cx| {
            let started = look.clone();
            let fronted = cx.observe_window_activation(window, |_: &mut Self, window, cx| {
                if window.is_window_active() {
                    Self::give_keyboard(cx);
                }
            });
            let made = cx.spawn_in(window, async move |this, cx| Self::make(this, page, plugin, data, started, cx).await);
            Self {
                host: weak, view: None, readers: None, trouble: None, is_ready: false, waiting: Vec::new(), look,
                bounds: Bounds::default(), placed: Bounds::default(), linked: None, _made: made, _fronted: fronted,
            }
        })
    }

    async fn make(this: WeakEntity<Self>, page: PageFile, plugin: String, data: PathBuf, look: String, cx: &mut AsyncWindowContext) {
        let has_runtime = cx.background_spawn(async { wry::webview_version().is_ok() }).await;
        if !has_runtime {
            _ = this.update(cx, |this, cx| this.stuck(Trouble::Missing, cx));
            return;
        }
        let (told, mut heard) = mpsc::channel(HEARD);
        let Ok(Some((parent, bounds, pool))) = this.update_in(cx, |this, window, cx| {
            let whole = Bounds::new(gpui::Point::default(), window.viewport_size());
            let bounds = if this.bounds.is_empty() { whole } else { this.bounds };
            this.placed = bounds;
            system::Parent::of(window).map(|parent| (parent, bounds, cx.background_executor().clone()))
        }) else { return };
        let made = build(Plan { page, plugin: plugin.clone(), data, look, bounds, told, pool }, &parent);
        let view = match made {
            Ok(view) => view,
            Err(error) => {
                log::warn!("plugins: the page of {plugin} did not open: {error}");
                _ = this.update(cx, |this, cx| this.stuck(Trouble::Failed, cx));
                return;
            }
        };
        let readers = system::Readers::show(&view);
        if this.update_in(cx, |this, window, cx| {
            this.view = Some(Rc::new(view));
            this.readers = readers;
            this.place();
            if window.is_window_active() {
                Self::give_keyboard(cx);
            }
            cx.notify();
        }).is_err() {
            return;
        }
        while let Some(said) = heard.next().await {
            if this.update(cx, |this, cx| this.hear(said, cx)).is_err() {
                return;
            }
        }
    }

    fn give_keyboard(cx: &Context<Self>) {
        cx.spawn(async move |this, cx| {
            if let Ok(Some(view)) = this.read_with(cx, |this, _| this.view.clone())
                && let Err(error) = view.focus()
            {
                log::info!("plugins: a page did not get the keyboard: {error}");
            }
        }).detach();
    }

    fn stuck(&mut self, trouble: Trouble, cx: &mut Context<Self>) {
        self.trouble = Some(trouble);
        cx.notify();
    }

    fn hear(&mut self, said: Said, cx: &mut Context<Self>) {
        let Some(host) = self.host.upgrade() else { return };
        let Some(bridge) = host.page_callback(cx) else { return };
        match said {
            Said::Ready(()) => {
                self.is_ready = true;
                for script in std::mem::take(&mut self.waiting) {
                    self.run(&script);
                }
            }
            Said::Send(data) => {
                bridge.places.said.send(&host.at.plugin, &PageMessage::new(host.at.surface.id.clone(), data));
            }
            Said::Close(()) => {
                let host = self.host.clone();
                cx.defer(move |cx| {
                    if let Some(host) = host.upgrade() && let Some(bridge) = host.page_callback(cx) {
                        bridge.remove_window(&host.at, cx);
                    }
                });
            }
            Said::Link(url) => {
                let now = Instant::now();
                let too_soon = self.linked.is_some_and(|last| now.duration_since(last) < BETWEEN_LINKS);
                if crate::plugins::pages::opens(&url) && !too_soon {
                    self.linked = Some(now);
                    cx.open_url(&url);
                }
            }
        }
    }

    pub fn shut(&mut self) {
        self._made = Task::ready(());
        self.is_ready = false;
        self.waiting.clear();
        self.view.take();
        self.readers.take();
    }

    fn turn_away(&mut self) -> Option<Readers> {
        let readers = self.readers.take();
        self.shut();
        readers
    }

    fn run(&self, script: &str) {
        if let Some(view) = &self.view && let Err(error) = view.evaluate_script(script) {
            log::warn!("plugins: a page could not be told: {error}");
        }
    }

    fn take(&mut self, message: &str) -> bool {
        let script = format!("window.__fuyuTake({message})");
        if self.is_ready {
            self.run(&script);
        } else if self.waiting.len() < WAITING {
            self.waiting.push(script);
        } else {
            return false;
        }
        true
    }

    pub fn tell(&mut self, data: &Json) -> bool {
        self.take(&json!({ "data": data }).to_string())
    }

    fn place(&mut self) {
        if let Some(view) = &self.view && !self.bounds.is_empty() && self.placed != self.bounds {
            self.placed = self.bounds;
            _ = view.set_bounds(rect(self.bounds));
        }
    }

    fn dress(&mut self, theme: &Theme) {
        let next = look(theme).to_string();
        if self.look != next {
            let message = format!(r#"{{"look":{next}}}"#);
            self.look = next;
            self.take(&message);
        }
    }

    fn explain(trouble: Trouble, theme: &Theme) -> AnyElement {
        let say = |zh: &'static str, en: &'static str| if theme.lang == Lang::Zh { zh } else { en };
        let empty = match trouble {
            Trouble::Missing => Empty::new("page", EmptyKind::Failed, say("这台电脑缺少网页组件", "This computer has no web component"))
                .hint(say("这个插件的窗口是网页，要先装微软的 WebView2，装好后重新打开", "This window is a web page and needs Microsoft WebView2. Install it, then open the window again"))
                .action(Button::new("get", say("去微软下载", "Get it from Microsoft")).style(ButtonStyle::Primary).on_press(|_, cx| cx.open_url(RUNTIME))),
            Trouble::Failed => Empty::new("page", EmptyKind::Failed, say("网页没打开", "The page did not open"))
                .hint(say("关掉窗口再开一次，还是不行就告诉插件作者", "Close the window and try again. If it still fails, tell the plugin's author")),
        };
        div().size_full().flex().items_center().justify_center().child(empty).into_any_element()
    }
}

impl Render for WebPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        self.dress(&theme);
        let this = cx.entity().downgrade();
        let watch = canvas(move |bounds, _, cx| {
            _ = this.update(cx, |this, _| {
                this.bounds = bounds;
                this.place();
            });
        }, |_, (), _, _| {}).absolute().size_full();
        div().relative().size_full().bg(theme.colors.base).child(watch).children(self.trouble.map(|trouble| Self::explain(trouble, &theme)))
    }
}

const PER_PLUGIN: usize = 1;
const TOTAL: usize = 3;

impl Inside {
    pub(super) fn web_content(&self, page: &PageFile, window: &mut Window, cx: &mut App) -> AnyElement {
        let there = self.pane.borrow().clone();
        let pane = there.or_else(|| {
            let host = self.bridge()?.popups.borrow().get(&self.at).map(|held| Rc::clone(&held.host))?;
            let pane = WebPane::new(&host, page.clone(), window, cx);
            self.pane.replace(Some(pane.clone()));
            Some(pane)
        });
        div().size_full().children(pane).into_any_element()
    }
}

struct DeclaredPage<'a> {
    plugin: app_kernel::Plugin,
    path: &'a str,
    is_native: bool,
    misfit: Option<PageMisfit>,
}

impl Bridge {
    fn declared_page<'a>(&self, at: &At, point: &'a PointEntry) -> Result<Option<DeclaredPage<'a>>, Failure> {
        let bad = |why| Failure::new(Failure::BAD_PARAMS, why);
        let kernel = self.kernel().ok_or_else(missing)?;
        let plugin = kernel.plugins().into_iter().find(|plugin| plugin.id == at.plugin).ok_or_else(missing)?;
        let is_native = self.is_native(&plugin, point);
        let Some(path) = (if is_native { point.native_page() } else { point.web_page() }).map_err(bad)? else {
            return Ok(None);
        };
        if point.page_by_choice() && !self.paged.borrow().contains(at.plugin.as_ref()) {
            return Ok(None);
        }
        let misfit = is_native.then(|| point.native_page_fits().err()).flatten();
        if let Some(why) = misfit {
            log::info!("plugins: the page of {} was made with another NSH: {why:?}", at.plugin);
            if point.page_by_choice() {
                return Ok(None);
            }
        }
        Ok(Some(DeclaredPage { plugin, path, is_native, misfit }))
    }

    pub(super) fn declared_page_kind(&self, at: &At, point: &PointEntry) -> Result<Option<bool>, Failure> {
        Ok(self.declared_page(at, point)?.map(|declared| declared.is_native))
    }

    pub(super) fn page_file(&self, at: &At, point: &PointEntry) -> Result<Option<PageFile>, Failure> {
        let Some(DeclaredPage { plugin, path, is_native, misfit }) = self.declared_page(at, point)? else {
            return Ok(None);
        };
        let open: Vec<_> = self.popups.borrow().iter().filter(|(open, held)| *open != at && (held.host.page.borrow().is_some() || held.host.trouble.get().is_some())).map(|(open, _)| open.plugin == at.plugin).collect();
        if open.iter().filter(|own| **own).count() >= PER_PLUGIN {
            return Err(Failure::new("busy", "a plugin may have one web page window open"));
        }
        if open.len() >= TOTAL {
            return Err(Failure::new("busy", "at most 3 web page windows may be open"));
        }
        let owner = plugin.manifest.as_ref().map(std::sync::Arc::downgrade);
        PageFile::new(&plugin.folder, path).map(|page| Some(PageFile { is_native, misfit, owner, ..page })).ok_or_else(missing)
    }
}

impl Bridge {
    pub(in crate::plugins) fn is_web_window(&self, at: &At) -> bool {
        self.popups.borrow().get(at).is_some_and(|held| held.host.page.borrow().is_some() || held.host.trouble.get().is_some())
    }

    pub fn set_paged(&self, paged: BTreeSet<String>, cx: &mut App) {
        if *self.paged.borrow() == paged {
            return;
        }
        let previous = self.paged.replace(paged);
        let hosts: Vec<_> = self.popups.borrow().values()
            .filter(|held| {
                let id = held.host.at.plugin.as_ref();
                previous.contains(id) != self.paged.borrow().contains(id)
            })
            .map(|held| Rc::clone(&held.host))
            .collect();
        for host in hosts {
            self.turn_page(&host, cx);
        }
    }

    fn turn_page(&self, host: &Rc<Inside>, cx: &mut App) {
        let at = &host.at;
        let Some(kernel) = self.kernel() else { return };
        let Some(plugin) = kernel.plugins().into_iter().find(|plugin| plugin.id == at.plugin) else { return };
        let Some(manifest) = &plugin.manifest else { return };
        let id = at.surface.id.split('#').next().unwrap_or_default();
        let Some(point) = manifest.points.iter().find(|point| point.kind == Point::Window && point.id == id && point.page_by_choice()) else { return };
        if self.is_web_window(at) == self.paged.borrow().contains(at.plugin.as_ref()) {
            return;
        }
        if host.page.borrow().as_ref().is_some_and(|page| page.is_native) || self.is_native(&plugin, point) {
            return self.turn_native(host, cx);
        }
        let page = self.page_file(at, point).unwrap_or_else(|why| {
            log::info!("plugins: the window of {} stays as it was drawn: {why}", at.plugin);
            None
        });
        if let Some(pane) = host.pane.take() {
            let readers = pane.update(cx, |pane, _| pane.turn_away());
            host.readers.take();
            if let Some(readers) = &readers {
                readers.put_back();
            }
            host.readers.replace(readers);
        }
        if page.is_some() {
            let reset = {
                let mut info = host.info.borrow_mut();
                let changed = info.click_through || info.hide_from_capture;
                info.click_through = false;
                info.hide_from_capture = false;
                changed
            };
            if reset {
                if let Some(popup) = self.popup(at) {
                    popup.update(cx, |popup, cx| {
                        popup.click_through(false, cx);
                        popup.hide_from_capture(false);
                    });
                }
                host.publish(self);
            }
        }
        let owner = page.as_ref().and_then(|page| page.owner.clone());
        host.page_owner.replace(owner);
        host.page.replace(page);
        self.draws_again(host, cx);
    }

    pub(super) fn draws_again(&self, host: &Inside, cx: &mut App) {
        self.views.borrow_mut().remove(&host.at);
        self.rooms.borrow_mut().remove(&host.at);
        if let Some(window) = host.window.get() {
            cx.defer(move |cx| drop(window.update(cx, |_, window, _| window.refresh())));
        }
    }

    pub(super) fn tell_page(&self, plugin: &str, message: &PageMessage, cx: &mut App) -> Result<(), Failure> {
        if message.data.to_string().len() > PAGE_MESSAGE_BYTES {
            return Err(Failure::new("too-large", "a page message may have 256 KB"));
        }
        let held = self.popups.borrow().get(&At::new(plugin, Point::Window, &message.window)).cloned().ok_or_else(missing)?;
        let host = held.host;
        if host.page_owner.borrow().is_some() && !host.page_is_current(self) {
            self.remove_window(&host.at, cx);
            return Err(missing());
        }
        if let Native::Page(page) = held.native {
            return page.tell(&message.data);
        }
        if host.page.borrow().is_none() {
            return Err(match host.trouble.get() {
                Some(super::native::Trouble::NoProgram) => Failure::new(Failure::NOT_READY, "the page program is not ready"),
                Some(super::native::Trouble::Fell { .. }) => Failure::new("failed", "the page is not running"),
                Some(super::native::Trouble::Misfit(_)) | None => unsupported(),
            });
        }
        let pane = host.pane.borrow().clone().ok_or_else(|| Failure::new(Failure::NOT_READY, "the page is not shown"))?;
        let taken = pane.update(cx, |pane, _| pane.tell(&message.data));
        if taken { Ok(()) } else { Err(Failure::new("busy", "the page is not ready and too much is waiting for it")) }
    }
}

impl Drop for WebPane {
    fn drop(&mut self) {
        self.shut();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_goes_nowhere_but_its_own_address() {
        let own = origin("@a/one");
        assert!(is_own(&format!("{own}index.html"), &own));
        for other in [origin("@a/two"), origin("@a/one-more"), "https://example.com/".to_owned(), format!("{}.evil.com/", own.trim_end_matches('/')), "file:///etc/passwd".to_owned()] {
            assert!(!is_own(&other, &own), "{other}");
        }
    }

    #[test]
    fn a_page_can_only_say_the_few_things_there_are() {
        assert!(matches!(read(r#"{"send":{"a":1}}"#), Some(Said::Send(_))));
        assert!(matches!(read(r#"{"close":null}"#), Some(Said::Close(()))));
        assert!(read(r#"{"link":"https://example.com"}"#).is_none());
        assert!(read(r#"{"open":"x"}"#).is_none());
        assert!(read("not json").is_none());
        assert!(read(&format!(r#"{{"send":"{}"}}"#, "a".repeat(PAGE_MESSAGE_BYTES + 64))).is_none());
    }

    #[test]
    fn the_page_is_split_into_its_folder_and_its_name() {
        let page = PageFile::new(std::path::Path::new("p"), "assets/page/index.html").unwrap();
        assert_eq!((page.folder, page.name.as_str()), (std::path::Path::new("p").join("assets/page"), "index.html"));
    }

    #[test]
    fn web_page_windows_refuse_click_through_and_hide_from_capture_updates() {
        use std::cell::{Cell, RefCell};
        use fuyu_contracts_island::{UpdateWindow, WindowBounds, WindowInfo, WindowKind};

        let at = At::new("@a/demo", Point::Window, "page");
        let page = PageFile::new(std::path::Path::new("p"), "assets/page/index.html");
        let info = WindowInfo {
            id: "page".into(), kind: WindowKind::Normal, title: "Page".into(),
            bounds: WindowBounds::default(), topmost: false, click_through: false,
            visible: true, closed: false, hide_from_capture: false,
        };
        let host = Rc::new_cyclic(|me| Inside {
            me: me.clone(), bridge: Weak::new(), at, edge: None, taskbar: None,
            window: Cell::default(), stays: app_shell_ui::Stays::UntilClosed, parent: None,
            info: RefCell::new(info), hidden: Cell::default(), quiet: Cell::default(),
            ready: Cell::new(true), auto_opened: Cell::default(), opening: RefCell::default(),
            pending: RefCell::default(), page: RefCell::new(page), page_owner: RefCell::default(),
            getting_seq: Cell::default(), getting: RefCell::default(), pane: RefCell::default(),
            readers: RefCell::default(), trouble: Cell::default(),
        });
        let click = UpdateWindow { id: "page".into(), click_through: Some(true), ..Default::default() };
        assert!(host.validate_change(&click, true).unwrap_err().is(Failure::UNSUPPORTED));
        let hide = UpdateWindow { id: "page".into(), hide_from_capture: Some(true), ..Default::default() };
        assert!(host.validate_change(&hide, true).unwrap_err().is(Failure::UNSUPPORTED));
        let rename = UpdateWindow { id: "page".into(), title: Some("New".into()), ..Default::default() };
        assert_eq!(host.validate_change(&rename, true).unwrap().title, "New");
    }
}
