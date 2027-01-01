use std::sync::Arc;

use fuyu_api::{BoxFuture, Caller, Contract, Failure, Out, Shared, Signal, Wire, service};

use crate::{
    AddWidget, CloseWindow, DesktopWidget, Hold, Open, OpenInstance, OpenWindow, PageMessage, RemoveWidget, Settings, Stay,
    UpdateWindow, WindowInfo,
};

type Answer<'a, T = ()> = BoxFuture<'a, Result<T, Failure>>;

service! {
    pub trait Protocol as Messages = "island/v1" {
        async fn open(Open) -> ();
        async fn close(()) -> ();
        async fn settings(Settings) -> ();
        async fn open_window(OpenInstance) -> ();
        async fn close_window(CloseWindow) -> ();
        async fn hold(Hold) -> ();
        async fn stay(Stay) -> ();
        async fn update_window(UpdateWindow) -> ();
        async fn windows(()) -> Vec<WindowInfo>;
        async fn send_to_page(PageMessage) -> ();
        async fn list_widgets(()) -> Vec<DesktopWidget>;
        async fn add_widget(AddWidget) -> DesktopWidget;
        async fn remove_widget(RemoveWidget) -> ();
        event window_changed -> WindowInfo;
        event page_message -> PageMessage;
    }
}

/// 窗口由界面线程管理。调用者身份和用户操作标记由主程序传入。
pub trait WindowHost: Shared + 'static {
    /// 等待窗口建好，或返回 unsupported、busy 等错误。
    fn open_window(&self, caller: Caller, request: OpenInstance) -> Answer<'_>;
    /// 关闭指定实例。
    fn close_window(&self, caller: Caller, request: CloseWindow) -> Answer<'_>;
    /// 修改指定实例。
    fn update_window(&self, caller: Caller, request: UpdateWindow) -> Answer<'_>;
    /// 只列该调用者自己的实例。
    fn windows(&self, caller: Caller, request: ()) -> Answer<'_, Vec<WindowInfo>>;
    /// 按调用者分别发送窗口状态。
    fn window_changed(&self, caller: Caller, out: Out<WindowInfo>) -> Answer<'static>;
    /// 给自己的网页窗口发一条消息。
    fn send_to_page(&self, _: Caller, _: PageMessage) -> Answer<'_> {
        unsupported()
    }
    /// 按调用者分别送页面发来的消息。
    fn page_message(&self, _: Caller, _: Out<PageMessage>) -> Answer<'static> {
        unsupported()
    }
    /// 主程序提供的桌面组件管理器。
    fn widget_host(&self) -> Option<&dyn WidgetHost> {
        None
    }
}

/// 桌面组件卡由界面线程管理。调用者身份和用户操作标记由主程序传入。
pub trait WidgetHost: Shared + 'static {
    /// 只列该调用者自己的卡。
    fn list_widgets(&self, caller: Caller, request: ()) -> Answer<'_, Vec<DesktopWidget>>;
    /// 添加一张自己的卡。只有用户操作才能添加。
    fn add_widget(&self, caller: Caller, request: AddWidget) -> Answer<'_, DesktopWidget>;
    /// 移除自己的一张卡。只有用户操作才能移除，卡上有设置时先问用户。
    fn remove_widget(&self, caller: Caller, request: RemoveWidget) -> Answer<'_>;
}

/// 主程序提供的岛和窗口服务。
pub trait Island: Shared + 'static {
    /// 展开到指定页面。
    fn open(&self, caller: Caller, request: Open) -> Answer<'_>;
    /// 折叠岛。
    fn close(&self, caller: Caller, request: ()) -> Answer<'_>;
    /// 打开插件的设置。
    fn settings(&self, caller: Caller, request: Settings) -> Answer<'_>;
    /// 打开默认实例。不带用户操作时只开不抢焦点的小窗，限制见 [`OpenInstance`]。
    fn open_window(&self, caller: Caller, request: OpenWindow) -> Answer<'_>;
    /// 关闭自己的窗口。
    fn close_window(&self, caller: Caller, request: CloseWindow) -> Answer<'_>;
    /// 告诉岛当前页面有未完成的操作。
    fn hold(&self, caller: Caller, request: Hold) -> Answer<'_>;
    /// 有任务时，阻止岛自动贴边收起。
    fn stay(&self, caller: Caller, request: Stay) -> Answer<'_>;
    /// 主程序提供的窗口管理器。
    fn window_host(&self) -> Option<&dyn WindowHost> {
        None
    }

    /// 带实例名的 open_window。省略实例名等同于原来的 open_window。
    fn open_instance(&self, caller: Caller, request: OpenInstance) -> Answer<'_> {
        match self.window_host() {
            Some(host) => host.open_window(caller, request),
            None if request.instance.is_none() => self.open_window(caller, OpenWindow { window: request.window, at: request.at }),
            None => unsupported(),
        }
    }

    /// 改标题、位置、大小、置顶、点穿或显隐。
    fn update_window(&self, caller: Caller, request: UpdateWindow) -> Answer<'_> {
        self.window_host().map_or_else(unsupported, |host| host.update_window(caller, request))
    }

    /// 只列自己的窗口，包含暂时隐藏的。
    fn windows(&self, caller: Caller, request: ()) -> Answer<'_, Vec<WindowInfo>> {
        self.window_host().map_or_else(unsupported, |host| host.windows(caller, request))
    }

    /// 给自己的网页窗口发一条消息。页面还没载好时先排着，窗口没开回 `not-found`。
    fn send_to_page(&self, caller: Caller, request: PageMessage) -> Answer<'_> {
        self.window_host().map_or_else(unsupported, |host| host.send_to_page(caller, request))
    }

    /// 只列自己的桌面组件卡。
    fn list_widgets(&self, caller: Caller, request: ()) -> Answer<'_, Vec<DesktopWidget>> {
        let host = self.window_host().and_then(WindowHost::widget_host);
        host.map_or_else(unsupported, |host| host.list_widgets(caller, request))
    }

    /// 把自己的一个组件放到桌面上。只有用户操作才能添加。
    fn add_widget(&self, caller: Caller, request: AddWidget) -> Answer<'_, DesktopWidget> {
        let host = self.window_host().and_then(WindowHost::widget_host);
        host.map_or_else(unsupported, |host| host.add_widget(caller, request))
    }

    /// 从桌面移除自己的一张卡。只有用户操作才能移除。
    fn remove_widget(&self, caller: Caller, request: RemoveWidget) -> Answer<'_> {
        let host = self.window_host().and_then(WindowHost::widget_host);
        host.map_or_else(unsupported, |host| host.remove_widget(caller, request))
    }
}

fn unsupported<'a, T: 'a>() -> Answer<'a, T> {
    Box::pin(async { Err(Failure::new(Failure::UNSUPPORTED, "window management is unavailable")) })
}

/// island/v1。
pub struct IslandV1;

impl IslandV1 {
    /// 自己的窗口移动、缩放、显隐或关闭。
    pub const fn window_changed() -> Signal<(), WindowInfo> {
        Messages::window_changed()
    }

    /// 自己的网页窗口里，页面用 `fuyu.send` 发来的消息。
    pub const fn page_message() -> Signal<(), PageMessage> {
        Messages::page_message()
    }
}

impl Contract for IslandV1 {
    const NAME: &'static str = Messages::NAME;
    const METHODS: &'static [&'static str] = Messages::METHODS;
    const STATES: &'static [&'static str] = Messages::STATES;
    const EVENTS: &'static [&'static str] = Messages::EVENTS;
    type Api = dyn Island;

    fn proxy(wire: Arc<dyn Wire>) -> Arc<Self::Api> {
        Arc::new(Client(Messages::proxy(wire)))
    }

    fn serve(api: Arc<Self::Api>) -> Arc<dyn Wire> {
        Messages::serve(Arc::new(Server(api)))
    }
}

struct Client(Arc<dyn Protocol>);
struct Server(Arc<dyn Island>);

macro_rules! forward {
    ($($name:ident($request:ty) -> $answer:ty;)*) => {
        $(fn $name(&self, caller: Caller, request: $request) -> Answer<'_, $answer> {
            self.0.$name(caller, request)
        })*
    };
}

macro_rules! shared {
    () => {
        forward! {
            open(Open) -> ();
            close(()) -> ();
            settings(Settings) -> ();
            hold(Hold) -> ();
            stay(Stay) -> ();
            update_window(UpdateWindow) -> ();
            windows(()) -> Vec<WindowInfo>;
            send_to_page(PageMessage) -> ();
            list_widgets(()) -> Vec<DesktopWidget>;
            add_widget(AddWidget) -> DesktopWidget;
            remove_widget(RemoveWidget) -> ();
        }
    };
}

impl Island for Client {
    shared!();
    forward! { close_window(CloseWindow) -> (); }

    fn open_window(&self, caller: Caller, request: OpenWindow) -> Answer<'_> {
        self.0.open_window(caller, request.into())
    }

    fn open_instance(&self, caller: Caller, request: OpenInstance) -> Answer<'_> {
        self.0.open_window(caller, request)
    }
}

impl Protocol for Server {
    shared!();

    fn open_window(&self, caller: Caller, request: OpenInstance) -> Answer<'_> {
        self.0.open_instance(caller, request)
    }

    fn close_window(&self, caller: Caller, request: CloseWindow) -> Answer<'_> {
        match self.0.window_host() {
            Some(host) => host.close_window(caller, request),
            None => self.0.close_window(caller, request),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::task::{Context, Poll, Waker};

    use super::*;
    use crate::FakeIsland;

    fn answer<T>(mut future: Answer<'_, T>) -> Result<T, Failure> {
        match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(result) => result,
            Poll::Pending => panic!("the fake should answer immediately"),
        }
    }

    #[test]
    fn the_wire_keeps_instances_and_callers_apart() {
        let island = IslandV1::proxy(IslandV1::serve(Arc::new(FakeIsland::default())));
        let owner = || Caller::of(&"one".into()).with_by_user(true);
        let other = || Caller::of(&"two".into());
        let default = OpenWindow { window: "read".into(), at: None };
        let instance = OpenInstance { instance: Some("second".into()), ..default.clone().into() };
        answer(island.open_window(owner(), default)).unwrap();
        answer(island.open_instance(owner(), instance.clone())).unwrap();
        answer(island.open_instance(owner(), instance.clone())).unwrap();
        let change = UpdateWindow {
            id: instance.id(),
            title: Some("另一扇".into()),
            visible: Some(false),
            ..UpdateWindow::default()
        };
        assert!(answer(island.update_window(other(), change.clone())).unwrap_err().is(Failure::NOT_FOUND));
        answer(island.update_window(owner(), change)).unwrap();
        assert!(answer(island.windows(other(), ())).unwrap().is_empty());
        let windows = answer(island.windows(owner(), ())).unwrap();
        assert_eq!(windows.len(), 2);
        assert!(windows.iter().any(|info| info.id == "read" && info.visible));
        assert!(windows.iter().any(|info| info.id == instance.id() && !info.visible && info.title == "另一扇"));
        answer(island.close_window(owner(), CloseWindow { window: instance.id() })).unwrap();
        let left = answer(island.windows(owner(), ())).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].id, "read");
    }
}
