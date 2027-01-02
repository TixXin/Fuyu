//! The island itself, provided by the main program.

use std::{collections::{BTreeMap, BTreeSet}, sync::{Mutex, MutexGuard, PoisonError}};

use fuyu_api::{BoxFuture, Caller, Failure};
use serde::{Deserialize, Serialize};

mod edge;
mod page;
mod protocol;
mod windows;
pub use edge::{EdgeSide, EdgeWindow};
pub use page::{PAGE_MESSAGE_BYTES, PageMessage};
pub use protocol::{Island, IslandV1, WidgetHost, WindowHost};
pub use windows::{OpenInstance, TaskbarScreens, TaskbarWindow, UpdateWindow, WindowBounds, WindowInfo, WindowKind};

/// The service name.
pub const SERVICE: &str = "island/v1";

/// Which page to open.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Open {
    /// The id of one of your own pages, or `<plugin>/<page>` for a page of another plugin, such as
    /// `@fuyu/todos/main`. Empty is your first page.
    pub page: String,
}

impl Open {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Open { with_page => page: String });

/// Whose settings to open.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Settings {
    /// The id of a plugin, such as `@fuyu/ai-services`. Empty is yourself.
    pub plugin: String,
}

impl Settings {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Settings { with_plugin => plugin: String });

/// Where a window of yours comes up.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum WindowAt {
    /// Beside the mouse pointer.
    #[default]
    Pointer,
    /// In the middle of the screen the pointer is on.
    Center,
    #[serde(other)]
    Unknown,
}

/// Which of your windows to open.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct OpenWindow {
    /// The id of your `plugin-window/v1` contribution.
    pub window: String,
    /// Where it comes up when it is not open yet. Without it, where your manifest or the user says.
    pub at: Option<WindowAt>,
}

impl OpenWindow {
    pub fn new(window: String) -> Self {
        Self { window, ..Self::default() }
    }
}

fuyu_api::setters!(OpenWindow { with_at => at: Option<WindowAt> });

/// Which of your windows to close.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CloseWindow {
    /// The id of your `plugin-window/v1` contribution.
    pub window: String,
}

impl CloseWindow {
    pub const fn new(window: String) -> Self {
        Self { window }
    }
}

/// Whether one of your pages is busy.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Hold {
    /// The id of one of your own pages. Empty is your first page.
    pub page: String,
    /// `true` while the page is busy, `false` when it no longer is.
    pub held: bool,
}

impl Hold {
    pub const fn new(page: String, held: bool) -> Self {
        Self { page, held }
    }
}

/// A `fuyu://` link or a file handed to a plugin command that declared `opens_links` or
/// `opens_files`.
///
/// Read it inside `Plugin::command` with `cx.value::<Handed>()`.
///
/// This input comes from a web page or a file sent by somebody else and is **untrusted**. Only
/// show it to the user for review; never run, import, install, or act on it automatically without
/// the user confirming in the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "handed", rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Handed {
    /// A `fuyu://` link opened from outside Fuyu. Untrusted input: only show it to the user,
    /// never act on it automatically.
    #[non_exhaustive]
    Link {
        /// The `fuyu://` link as opened.
        link: String,
    },
    /// A UTF-8 file opened from outside Fuyu. Only the file name (without any directory path) and
    /// its text (at most 64 KiB) are passed on. Untrusted input: only show it to the user, never
    /// act on it automatically.
    #[non_exhaustive]
    File {
        /// The file name without any directory path.
        name: String,
        /// The UTF-8 contents of the file.
        text: String,
    },
    #[serde(other)]
    Unknown,
}

impl Handed {
    pub fn link(link: String) -> Self {
        Self::Link { link }
    }

    pub fn file(name: String, text: String) -> Self {
        Self::File { name, text }
    }
}

/// Whether something of yours is going on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Stay {
    /// `true` while it goes on, `false` when it no longer does.
    pub on: bool,
}

impl Stay {
    pub const fn new(on: bool) -> Self {
        Self { on }
    }
}

/// One card of yours on the desktop.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct DesktopWidget {
    /// The card. It is the same string as the `instance` of the surface the card draws.
    pub instance: String,
    /// The id of your `widget/v2` contribution.
    pub widget: String,
    /// `true` when the card has settings of its own that the user would lose with it.
    pub configured: bool,
    /// `true` when the widget declares `hide_from_capture` but the system refused to keep this
    /// card out of screenshots and recordings. The card then does not show your content.
    pub hide_from_capture_failed: bool,
}

impl DesktopWidget {
    pub const fn new(instance: String, widget: String) -> Self {
        Self { instance, widget, configured: false, hide_from_capture_failed: false }
    }
}

fuyu_api::setters!(DesktopWidget {
    with_configured => configured: bool,
    with_hide_from_capture_failed => hide_from_capture_failed: bool,
});

/// Which of your widgets to put on the desktop.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AddWidget {
    /// The id of your `widget/v2` contribution.
    pub widget: String,
}

impl AddWidget {
    pub const fn new(widget: String) -> Self {
        Self { widget }
    }
}

/// Which of your cards to take off the desktop.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RemoveWidget {
    /// The `instance` of the card, as `list_widgets` and `add_widget` give it.
    pub instance: String,
}

impl RemoveWidget {
    pub const fn new(instance: String) -> Self {
        Self { instance }
    }
}

/// An island for plugin tests: it remembers what was asked of it.
#[derive(Default)]
pub struct FakeIsland(Mutex<Asked>);

#[derive(Default)]
struct Asked {
    pages: Vec<Option<String>>,
    settings: Vec<String>,
    windows: Vec<OpenWindow>,
    live: BTreeMap<(String, String), WindowInfo>,
    closed: Vec<String>,
    held: Vec<Hold>,
    stays: Vec<bool>,
    limited: bool,
    hushed: bool,
    quiet: BTreeSet<(String, String)>,
    widgets: Vec<(String, DesktopWidget)>,
    made: u64,
    keeps_widgets: bool,
    cannot_hide: bool,
    no_taskbar: bool,
    declared_kinds: BTreeMap<String, WindowKind>,
    said_to_pages: Vec<PageMessage>,
}

impl FakeIsland {
    /// The pages asked for so far, in order; `None` is a request to fold.
    pub fn asked(&self) -> Vec<Option<String>> {
        self.lock().pages.clone()
    }

    /// The plugins whose settings were asked for, in order; empty is the caller itself.
    pub fn settings_asked(&self) -> Vec<String> {
        self.lock().settings.clone()
    }

    /// The windows asked to be opened, in order.
    pub fn windows_asked(&self) -> Vec<OpenWindow> {
        self.lock().windows.clone()
    }

    /// What was sent to web pages, in order. Send what a page says with `emit` on
    /// `IslandV1::page_message()`.
    pub fn sent_to_pages(&self) -> Vec<PageMessage> {
        self.lock().said_to_pages.clone()
    }

    /// The windows asked to be closed, in order.
    pub fn closed(&self) -> Vec<String> {
        self.lock().closed.clone()
    }

    /// What was said about busy pages, in order.
    pub fn held(&self) -> Vec<Hold> {
        self.lock().held.clone()
    }

    /// What was said about something going on, in order.
    pub fn stays(&self) -> Vec<bool> {
        self.lock().stays.clone()
    }

    /// From now on, treats a window opened without a user action as the real main program does:
    /// one such window per plugin, and asking for a hidden one is `unsupported`. Off by default,
    /// because calls made in tests usually carry no user action. The kind of the window and how
    /// often one is opened are not checked here.
    pub fn limit_background(&self) {
        self.lock().limited = true;
    }

    /// Plays do-not-disturb or a full-screen program: while on, a window that is not open yet and
    /// is asked for without a user action is `busy`. Also does what `limit_background` does.
    pub fn hush(&self, on: bool) {
        let mut asked = self.lock();
        asked.limited = true;
        asked.hushed = on;
    }

    /// Plays a system that cannot keep windows out of screenshots: from now on, asking
    /// `update_window` to hide one is `unsupported`. The `hide_from_capture` key of a manifest is
    /// not read here.
    pub fn cannot_hide_from_capture(&self) {
        self.lock().cannot_hide = true;
    }

    /// Declares the window kind for an id in tests, such as [`WindowKind::Taskbar`].
    pub fn declare_window(&self, id: &str, kind: WindowKind) {
        self.lock().declared_kinds.insert(id.to_owned(), kind);
    }

    /// Plays a system without Windows taskbar strips (such as macOS): from now on, opening a
    /// [`WindowKind::Taskbar`] window returns `unsupported`.
    pub fn without_taskbar(&self) {
        self.lock().no_taskbar = true;
    }

    /// Pretends the user changed the settings of a card, so that taking it off asks them first.
    pub fn configure_widget(&self, instance: &str) {
        let mut asked = self.lock();
        for (_, card) in asked.widgets.iter_mut().filter(|(_, card)| card.instance == instance) {
            card.configured = true;
        }
    }

    /// From now on the pretend user says no when asked about removing a card with settings.
    pub fn keep_widgets(&self) {
        self.lock().keeps_widgets = true;
    }

    fn lock(&self) -> MutexGuard<'_, Asked> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Island for FakeIsland {
    fn open(&self, _caller: Caller, request: Open) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock().pages.push(Some(request.page));
        Box::pin(std::future::ready(Ok(())))
    }

    fn close(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock().pages.push(None);
        Box::pin(std::future::ready(Ok(())))
    }

    fn settings(&self, _caller: Caller, request: Settings) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock().settings.push(request.plugin);
        Box::pin(std::future::ready(Ok(())))
    }

    fn open_window(&self, caller: Caller, request: OpenWindow) -> BoxFuture<'_, Result<(), Failure>> {
        self.open_instance(caller, request.into())
    }

    fn open_instance(&self, caller: Caller, request: OpenInstance) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            request.validate()?;
            let id = request.id();
            let key = (caller.plugin().unwrap_or_default().to_owned(), id.clone());
            let mut asked = self.lock();
            let kind = asked.declared_kinds.get(&request.window).copied().unwrap_or(WindowKind::Normal);
            if kind == WindowKind::Taskbar {
                if asked.no_taskbar || request.instance.is_some() || request.at.is_some() {
                    return Err(Failure::new(Failure::UNSUPPORTED, "window or requested operation not supported"));
                }
                if !caller.by_user && asked.limited {
                    return Err(Failure::new(Failure::UNSUPPORTED, "opening a taskbar strip requires a user action"));
                }
            }
            if caller.by_user {
                asked.quiet.remove(&key);
            } else if asked.limited {
                if let Some(open) = asked.live.get(&key) {
                    return match open.visible {
                        true => Ok(()),
                        false => Err(Failure::new(Failure::UNSUPPORTED, "showing a hidden window requires a user action")),
                    };
                }
                if asked.hushed || asked.quiet.iter().any(|(plugin, _)| *plugin == key.0) {
                    return Err(Failure::new("busy", "no window without a user action right now"));
                }
                asked.quiet.insert(key.clone());
            }
            asked.windows.push(OpenWindow { window: id.clone(), at: request.at });
            let (width, height) = if kind == WindowKind::Taskbar { (280, 48) } else { (760, 540) };
            let info = asked.live.entry(key).or_insert_with(|| WindowInfo {
                title: request.window,
                id,
                kind,
                bounds: WindowBounds { width, height, ..WindowBounds::default() },
                topmost: kind == WindowKind::Taskbar,
                click_through: false,
                visible: true,
                closed: false,
                hide_from_capture: false,
            });
            info.visible = true;
            info.click_through = false;
            Ok(())
        })
    }

    fn close_window(&self, caller: Caller, request: CloseWindow) -> BoxFuture<'_, Result<(), Failure>> {
        let mut asked = self.lock();
        let key = (caller.plugin().unwrap_or_default().to_owned(), request.window.clone());
        asked.quiet.remove(&key);
        asked.live.remove(&key);
        asked.closed.push(request.window);
        Box::pin(std::future::ready(Ok(())))
    }

    fn update_window(&self, caller: Caller, request: UpdateWindow) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            let key = (caller.plugin().unwrap_or_default().to_owned(), request.id.clone());
            let mut asked = self.lock();
            let cannot_hide = asked.cannot_hide;
            let info = asked.live.get_mut(&key).ok_or_else(|| Failure::new(Failure::NOT_FOUND, "window not found"))?;
            if cannot_hide && request.hide_from_capture == Some(true) {
                return Err(Failure::new(Failure::UNSUPPORTED, "this system cannot hide windows from capture"));
            }
            *info = info.updated(&request, caller.by_user)?;
            info.visible = request.visible.unwrap_or(info.visible);
            Ok(())
        })
    }

    fn send_to_page(&self, caller: Caller, message: PageMessage) -> BoxFuture<'_, Result<(), Failure>> {
        let key = (caller.plugin().unwrap_or_default().to_owned(), message.window.clone());
        let mut asked = self.lock();
        let answer = if asked.live.contains_key(&key) {
            asked.said_to_pages.push(message);
            Ok(())
        } else {
            Err(Failure::new(Failure::NOT_FOUND, "window not found"))
        };
        Box::pin(std::future::ready(answer))
    }

    fn windows(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<Vec<WindowInfo>, Failure>> {
        let owner = caller.plugin().unwrap_or_default();
        let windows = self.lock().live.iter().filter(|((plugin, _), _)| plugin == owner).map(|(_, info)| info.clone()).collect();
        Box::pin(std::future::ready(Ok(windows)))
    }

    fn list_widgets(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<Vec<DesktopWidget>, Failure>> {
        let owner = caller.plugin().unwrap_or_default();
        let cards = self.lock().widgets.iter().filter(|(plugin, _)| plugin == owner).map(|(_, card)| card.clone()).collect();
        Box::pin(std::future::ready(Ok(cards)))
    }

    fn add_widget(&self, caller: Caller, request: AddWidget) -> BoxFuture<'_, Result<DesktopWidget, Failure>> {
        let answer = if !caller.by_user {
            Err(Failure::new(Failure::UNSUPPORTED, "a user action is required"))
        } else if request.widget.is_empty() {
            Err(Failure::new(Failure::NOT_FOUND, "widget not found"))
        } else {
            let mut asked = self.lock();
            asked.made += 1;
            let card = DesktopWidget::new(format!("desktop/{}", asked.made), request.widget);
            asked.widgets.push((caller.plugin().unwrap_or_default().to_owned(), card.clone()));
            Ok(card)
        };
        Box::pin(std::future::ready(answer))
    }

    fn remove_widget(&self, caller: Caller, request: RemoveWidget) -> BoxFuture<'_, Result<(), Failure>> {
        let owner = caller.plugin().unwrap_or_default();
        let mut asked = self.lock();
        let found = asked.widgets.iter().position(|(plugin, card)| plugin == owner && card.instance == request.instance);
        let answer = match found {
            _ if !caller.by_user => Err(Failure::new(Failure::UNSUPPORTED, "a user action is required")),
            None => Err(Failure::new(Failure::NOT_FOUND, "widget not found")),
            Some(at) if asked.keeps_widgets && asked.widgets[at].1.configured => {
                Err(Failure::new(Failure::CANCELLED, "the user kept the widget"))
            }
            Some(at) => {
                asked.widgets.remove(at);
                Ok(())
            }
        };
        Box::pin(std::future::ready(answer))
    }

    fn hold(&self, _caller: Caller, request: Hold) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock().held.push(request);
        Box::pin(std::future::ready(Ok(())))
    }

    fn stay(&self, _caller: Caller, request: Stay) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock().stays.push(request.on);
        Box::pin(std::future::ready(Ok(())))
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::Arc,
        task::{Context, Poll, Waker},
    };

    use fuyu_api::{Contract, decode, encode};

    use super::*;

    fn now<T>(mut future: BoxFuture<'_, Result<T, Failure>>) -> Result<T, Failure> {
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        match future.as_mut().poll(&mut context) {
            std::task::Poll::Ready(result) => result,
            std::task::Poll::Pending => panic!("the fake should answer immediately"),
        }
    }

    #[test]
    fn the_fake_can_limit_windows_opened_without_a_user_action() {
        let island = FakeIsland::default();
        let background = || Caller::of(&"one".into());
        let named = |name: &str| OpenInstance { window: name.into(), ..OpenInstance::default() };
        island.hush(true);
        assert!(now(island.open_instance(background(), named("ring"))).unwrap_err().is("busy"));
        assert!(island.windows_asked().is_empty());
        island.hush(false);
        now(island.open_instance(background(), named("ring"))).unwrap();
        now(island.open_instance(background(), named("ring"))).unwrap();
        assert!(now(island.open_instance(background(), named("bar"))).unwrap_err().is("busy"));
        now(island.open_instance(background().with_by_user(true), named("bar"))).unwrap();
        now(island.close_window(background(), CloseWindow::new("ring".into()))).unwrap();
        now(island.open_instance(background(), named("note"))).unwrap();
        assert_eq!(island.windows_asked().len(), 3);
    }

    fn answer<T>(mut future: BoxFuture<'_, Result<T, Failure>>) -> Result<T, Failure> {
        match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(result) => result,
            Poll::Pending => panic!("the fake should answer immediately"),
        }
    }

    #[test]
    fn a_plugin_only_touches_its_own_cards_and_only_after_a_press() {
        let island = IslandV1::proxy(IslandV1::serve(Arc::new(FakeIsland::default())));
        let by = |plugin: &str, press: bool| Caller::of(&plugin.into()).with_by_user(press);
        let add = |caller| answer(island.add_widget(caller, AddWidget::new("clock".into())));
        assert!(add(by("one", false)).unwrap_err().is(Failure::UNSUPPORTED));
        let card = add(by("one", true)).unwrap();
        let list = |caller| answer(island.list_widgets(caller, ())).unwrap();
        assert_eq!(list(by("one", false)), std::slice::from_ref(&card));
        assert!(list(by("two", true)).is_empty());
        let remove = |caller| answer(island.remove_widget(caller, RemoveWidget::new(card.instance.clone())));
        assert!(remove(by("two", true)).unwrap_err().is(Failure::NOT_FOUND));
        assert!(remove(by("one", false)).unwrap_err().is(Failure::UNSUPPORTED));
        remove(by("one", true)).unwrap();
        assert!(list(by("one", true)).is_empty());
    }

    #[test]
    fn the_fake_refuses_to_hide_windows_where_the_system_cannot() {
        let island = FakeIsland::default();
        let caller = || Caller::of(&"one".into());
        let named = OpenInstance { window: "code".into(), ..OpenInstance::default() };
        answer(island.open_instance(caller().with_by_user(true), named)).unwrap();
        let hide = UpdateWindow { id: "code".into(), hide_from_capture: Some(true), ..UpdateWindow::default() };
        answer(island.update_window(caller(), hide.clone())).unwrap();
        assert!(answer(island.windows(caller(), ())).unwrap()[0].hide_from_capture);
        answer(island.update_window(caller(), UpdateWindow { hide_from_capture: Some(false), ..hide.clone() })).unwrap();
        island.cannot_hide_from_capture();
        assert!(answer(island.update_window(caller(), hide)).unwrap_err().is(Failure::UNSUPPORTED));
        assert!(!answer(island.windows(caller(), ())).unwrap()[0].hide_from_capture);
    }

    #[test]
    fn a_card_with_settings_stays_when_the_user_says_no() {
        let island = FakeIsland::default();
        let caller = || Caller::of(&"one".into()).with_by_user(true);
        let card = answer(island.add_widget(caller(), AddWidget::new("clock".into()))).unwrap();
        island.configure_widget(&card.instance);
        island.keep_widgets();
        let kept = answer(island.remove_widget(caller(), RemoveWidget::new(card.instance)));
        assert!(kept.unwrap_err().is(Failure::CANCELLED));
        assert!(answer(island.list_widgets(caller(), ())).unwrap()[0].configured);
    }

    #[test]
    fn handed_values_use_the_handed_tag_on_the_wire() {
        let link = Handed::Link { link: "fuyu://action/import?d=abc".into() };
        let link_bytes = encode(&link).unwrap();
        assert_eq!(
            std::str::from_utf8(&link_bytes).unwrap(),
            r#"{"handed":"link","link":"fuyu://action/import?d=abc"}"#
        );
        assert_eq!(decode::<Handed>(&link_bytes).unwrap(), link);

        let file = Handed::File { name: "a.fuyuaction".into(), text: "{}".into() };
        let file_bytes = encode(&file).unwrap();
        assert_eq!(
            std::str::from_utf8(&file_bytes).unwrap(),
            r#"{"handed":"file","name":"a.fuyuaction","text":"{}"}"#
        );
        assert_eq!(decode::<Handed>(&file_bytes).unwrap(), file);
    }

    #[test]
    fn the_fake_rejects_taskbar_strips_where_unsupported() {
        let island = FakeIsland::default();
        island.declare_window("strip", WindowKind::Taskbar);
        let caller = || Caller::of(&"one".into()).with_by_user(true);
        answer(island.open_window(caller(), OpenWindow::new("strip".into()))).unwrap();
        let list = answer(island.windows(caller(), ())).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].kind, WindowKind::Taskbar);
        assert_eq!(list[0].bounds.height, 48);
        assert!(list[0].topmost);
        let with_instance = OpenInstance { window: "strip".into(), instance: Some("two".into()), at: None };
        assert!(answer(island.open_instance(caller(), with_instance)).unwrap_err().is(Failure::UNSUPPORTED));
        island.without_taskbar();
        let err = answer(island.open_window(caller(), OpenWindow::new("strip".into()))).unwrap_err();
        assert!(err.is(Failure::UNSUPPORTED));
    }
}
