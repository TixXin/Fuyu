use std::{
    future::Future,
    ops::Deref,
    sync::{Arc, Mutex, PoisonError},
};

use fuyu_api::{BoxFuture, Client, Contract, Edit, Failure, Outbound, Point, Signal, SmallMap, Surface, UserAct, WingAction, Wire, raw};
use fuyu_view::{Banner, Hover, Line, Trail};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::value::RawValue;

use crate::Movable;
use crate::env::Env;
use crate::link::{HostWire, Link, Origin};

/// 一路订阅，退订时用。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Watch(pub(crate) u64);

type Posted<A> = Vec<(Option<u64>, A)>;

/// 给本插件提供的服务实现用：它们拿不到 `&mut self`，把动作交回来处理。
pub struct Handle<A> {
    origin: Origin,
    clock: crate::clock::Clock,
    acts: Arc<Mutex<Posted<A>>>,
}

const _: fn(Handle<()>) = |handle| {
    fn send_sync(_: impl Send + Sync) {}
    send_sync(handle);
};

impl<A> Clone for Handle<A> {
    fn clone(&self) -> Self {
        Self { origin: self.origin.clone(), clock: self.clock.clone(), acts: Arc::clone(&self.acts) }
    }
}

impl<A> Handle<A> {
    /// 和插件共用同一个时钟，测试时跟随 Fake::at 和 Fake::pass。
    pub fn time(&self) -> crate::Time {
        self.clock.time()
    }

    pub fn now_ms(&self) -> u64 {
        self.time().unix_ms
    }

    pub fn post(&self, act: A) {
        let during = self.origin.get();
        self.acts.lock().unwrap_or_else(PoisonError::into_inner).push((during, act));
    }

    pub(crate) fn take(&self) -> Posted<A> {
        std::mem::take(&mut self.acts.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

pub(crate) struct Task<A> {
    pub serves: Option<u64>,
    pub during: Option<u64>,
    pub future: BoxFuture<'static, Option<A>>,
}

pub(crate) type OnSignal<A> = Box<dyn FnMut(&RawValue) -> Option<A>>;

pub(crate) struct Core<A> {
    pub env: Env,
    pub link: Link,
    pub tasks: Vec<Task<A>>,
    pub targeted: bool,
    pub watches: SmallMap<u64, OnSignal<A>>,
    pub served: SmallMap<&'static str, Arc<dyn Wire>>,
    pub posted: Handle<A>,
    pub delivery_revision: Option<u64>,
    pub user: Option<(Option<Surface>, UserAct)>,
    pub command: Option<u64>,
}

impl<A> Default for Core<A> {
    fn default() -> Self {
        let link = Link::default();
        Self {
            env: Env { clock: link.clock.clone(), ..Env::default() },
            targeted: false,
            posted: Handle { origin: link.origin.clone(), clock: link.clock.clone(), acts: Arc::default() },
            link,
            tasks: Vec::new(),
            watches: SmallMap::default(),
            served: SmallMap::default(),
            delivery_revision: None,
            user: None,
            command: None,
        }
    }
}

/// 动作里能做的事。读设置、文案、时间的方法从 [`Env`] 继承。
pub struct Cx<'a, A> {
    pub(crate) core: &'a mut Core<A>,
}

impl<A> Deref for Cx<'_, A> {
    type Target = Env;

    fn deref(&self) -> &Env {
        &self.core.env
    }
}

impl<A: Movable + 'static> Cx<'_, A> {
    /// 别人的服务。拿到的东西可以带进 `run` 的任务里。
    pub fn service<C: Contract>(&self) -> Arc<C::Api> {
        C::proxy(Arc::new(HostWire { link: self.core.link.clone(), service: C::NAME, within: C::WITHIN }))
    }

    /// 和 `service` 同一份契约。引入服务 trait 后直接调方法，编译时能裁掉不用的方法。
    pub fn client<C: Contract>(&self) -> Client<C> {
        Client::new(Arc::new(HostWire { link: self.core.link.clone(), service: C::NAME, within: C::WITHIN }))
    }

    /// 跑一件要等的事，做完变成一个动作回来。
    pub fn run<F>(&mut self, future: F, then: impl FnOnce(F::Output) -> A + Movable + 'static)
    where
        F: Future + Movable + 'static,
    {
        self.task(Box::pin(async move { Some(then(future.await)) }));
    }

    /// 做一件不用等结果的事，只在出错时记一行日志。
    pub fn send<F>(&mut self, future: F)
    where
        F: Future<Output = Result<(), Failure>> + Movable + 'static,
    {
        self.task(Box::pin(async move {
            if let Err(failure) = future.await {
                eprintln!("{failure}");
            }
            None
        }));
    }

    /// 把改好的文字交给用 `intents/v1` 的 `call` 找上门的一方。命令要在清单里写 `answers = true`。
    /// 只能在 [`crate::Plugin::command`] 里叫一次，结果可以等异步的事做完再给。
    /// 回 `Err` 时对方收到这个失败。对方取消或超时后，这件事会被丢掉。
    /// 从快捷键等别处按到这条命令时结果没人要，还最多等 10 秒，所以别给这种命令配快捷键。
    pub fn answer<F>(&mut self, future: F)
    where
        F: Future<Output = Result<String, Failure>> + Movable + 'static,
    {
        let Some(id) = self.core.command.take() else {
            eprintln!("answer works once, inside command");
            return;
        };
        let link = self.core.link.clone();
        let future = Box::pin(async move {
            link.push(match future.await.and_then(|text| raw(&text)) {
                Ok(body) => Outbound::Done { id, body },
                Err(failure) => Outbound::Failed { id, failure },
            });
            None
        });
        self.core.tasks.push(Task { serves: Some(id), during: Some(id), future });
    }

    fn task(&mut self, future: BoxFuture<'static, Option<A>>) {
        let during = self.core.link.origin.get();
        self.core.tasks.push(Task { serves: None, during, future });
    }

    /// 处理完当前动作后再处理这一个。
    pub fn post(&mut self, act: A) {
        self.core.posted.post(act);
    }

    pub fn handle(&self) -> Handle<A> {
        self.core.posted.clone()
    }

    /// 订阅一路状态或事件，每来一次变成一个动作。
    pub fn watch<P: Serialize, T: DeserializeOwned + 'static>(&mut self, signal: Signal<P, T>, param: P, mut then: impl FnMut(T) -> A + 'static) -> Watch {
        self.watch_some(signal, param, move |value| Some(then(value)))
    }

    /// 同 [`Cx::watch`]，但可以放过一次：返回 `None` 时插件不动，界面也不重画。
    pub fn watch_some<P: Serialize, T: DeserializeOwned + 'static>(&mut self, signal: Signal<P, T>, param: P, mut then: impl FnMut(T) -> Option<A> + 'static) -> Watch {
        let body = match raw(&param) {
            Ok(body) => body,
            Err(error) => {
                eprintln!("{} {}: {error}", signal.service, signal.name);
                return Watch(0);
            }
        };
        let id = {
            let mut queue = self.core.link.lock();
            let id = queue.id();
            queue.out.push(Outbound::Watch { id, service: signal.service.to_owned(), signal: signal.name.to_owned(), kind: signal.kind, body });
            id
        };
        let name = signal.name;
        let clock = (signal.service == "timer/v1" && name == "clock").then(|| self.core.env.clock.clone());
        let read = signal.reader();
        self.core.watches.insert(
            id,
            Box::new(move |body| match read(body.get().as_bytes()) {
                Ok(value) => {
                    if let Some(clock) = &clock {
                        clock.update(body.get().as_bytes());
                    }
                    then(value)
                }
                Err(error) => {
                    eprintln!("{name}: {error}");
                    None
                }
            }),
        );
        Watch(id)
    }

    pub fn unwatch(&mut self, watch: Watch) {
        if self.core.watches.remove(&watch.0).is_some() {
            self.core.link.push(Outbound::Unwatch { id: watch.0 });
        }
    }

    /// 提供一个服务。只在 `start` 里调。
    pub fn provide<C: Contract>(&mut self, api: Arc<C::Api>) {
        self.core.served.insert(C::NAME, C::serve(api));
    }

    /// 发布无参数的事件或完整状态。状态一律发全量。
    pub fn publish<T: Serialize>(&mut self, signal: Signal<(), T>, value: &T) {
        self.publish_for(signal, (), value);
    }

    /// 只发给参数相同的订阅。状态必须传入契约声明的完整值。
    pub fn publish_for<P: Serialize, T: Serialize>(&mut self, signal: Signal<P, T>, param: P, value: &T) {
        let (param, body) = match raw(&param).and_then(|param| raw(value).map(|body| (param, body))) {
            Ok(pair) => pair,
            Err(error) => return eprintln!("{} {}: {error}", signal.service, signal.name),
        };
        let during = self.core.link.origin.get();
        let (service, name) = (signal.service.to_owned(), signal.name.to_owned());
        let param = (param.get() != "null").then_some(param);
        self.core.link.push(Outbound::Publish { service, signal: name, kind: signal.kind, param, full: true, body, during });
    }

    fn put(&mut self, surface: Surface, content: &impl Serialize) {
        if let Ok(content) = raw(content) {
            self.core.link.push(Outbound::Put { surface, content });
        }
    }

    fn remove(&mut self, point: Point, id: &str) {
        self.core.link.push(Outbound::Remove { surface: Surface::new(point, id) });
    }

    /// 放上或改掉一个收起条项目。`id` 是清单里这个接入点的 `id`。
    pub fn trail(&mut self, id: &str, trail: &Trail) {
        self.put(Surface::new(Point::Collapsed, id), trail);
    }

    pub fn hide_trail(&mut self, id: &str) {
        self.remove(Point::Collapsed, id);
    }

    /// 放上或改掉岛下面的那一行。`id` 是清单里这个接入点的 `id`。
    pub fn put_line(&mut self, id: &str, line: &Line) {
        self.put(Surface::new(Point::Line, id), line);
    }

    pub fn remove_line(&mut self, id: &str) {
        self.remove(Point::Line, id);
    }

    /// 放上或改掉悬停卡。`id` 是清单里这个接入点的 `id`。
    pub fn hover(&mut self, id: &str, hover: &Hover) {
        self.put(Surface::new(Point::Hover, id), hover);
    }

    pub fn hide_hover(&mut self, id: &str) {
        self.remove(Point::Hover, id);
    }

    /// 放上或改掉一个侧翼快捷按钮，见 [`WingAction`]。每个插件最多放 4 个 `id`。重启后要重新放。
    pub fn wing_action(&mut self, id: &str, action: &WingAction) {
        self.put(Surface::new(Point::SideDock, id), action);
    }

    /// 撤掉放上去的那一个。清单里同一个 `id` 的按钮回到清单写的样子。
    pub fn remove_wing_action(&mut self, id: &str) {
        self.remove(Point::SideDock, id);
    }

    /// 收横幅回执时，返回主程序给这次提交的修订号。
    pub fn delivery_revision(&self) -> Option<u64> {
        self.core.delivery_revision
    }

    /// 弹一条横幅。同一个 `id` 再弹一次就是改它。
    pub fn banner(&mut self, id: &str, banner: &Banner) {
        self.put(Surface::new(Point::Banner, id), banner);
    }

    pub fn hide_banner(&mut self, id: &str) {
        self.remove(Point::Banner, id);
    }

    /// 请主程序等没有画面开着、手上也没事时，把本插件停一次马上再开。插件的内存只涨不还，搬完一大批数据后用它还掉。
    /// 该存的都存好了再要；又有没存的，用 `false` 收回。主程序每次打开只照做一次。
    pub fn start_afresh(&mut self, wanted: bool) {
        self.core.link.push(Outbound::Afresh { wanted });
    }

    pub fn live_put(&mut self, name: &str, seq: u64, value: fuyu_api::LiveValue) {
        self.core.link.push(Outbound::LivePut { name: name.to_owned(), seq, value });
    }

    /// 请求修改一份组件的配置。保留动作结束时的默认重画。只改这一份可用 [`Cx::only_update_widget`]。
    pub fn update_widget(&mut self, instance: &str, expected_revision: u64, patch: std::collections::BTreeMap<String, serde_json::Value>) {
        self.core.link.push(Outbound::WidgetUpdate { instance: instance.to_owned(), expected_revision, patch });
    }

    /// 只发配置请求，取消本次动作的默认重画。实例号为空或与当前实例不符时不发。
    /// 主程序接受后会重画这一份。版本冲突时忽略请求。没有保存回执，配置和版本以下次收到的帧为准。
    pub fn only_update_widget(&mut self, instance: &str, expected_revision: u64, patch: std::collections::BTreeMap<String, serde_json::Value>) {
        self.core.targeted = true;
        if instance.is_empty() || self.widget_instance().is_some_and(|current| current != instance) {
            return;
        }
        self.update_widget(instance, expected_revision, patch);
    }

    fn target(&self, surface: &Surface) -> Surface {
        self.core.env.current.as_ref().filter(|one| surface.instance.is_none() && one.point == surface.point && one.id == surface.id).unwrap_or(surface).clone()
    }

    fn change(&self, surface: &Surface, list: Option<&str>) {
        let target = self.target(surface);
        if target.point == Point::Widget && target.instance.as_deref().is_none_or(str::is_empty) {
            return;
        }
        self.core.link.lock().change(&target, list);
    }

    /// 本次动作只重画指定的界面。可多次调用，也可搭配 [`Cx::only_rows_changed`]。
    /// 组件省略实例号时，只补同一接入点、同一 id 的当前实例。找不到就不发，也不改成全刷。
    /// 延迟动作请传入事先保存的完整 [`Surface`]。重画不会确认配置已保存。
    pub fn redraw(&mut self, surface: &Surface) {
        self.core.targeted = true;
        self.change(surface, None);
    }

    /// 通知列表重新取行。实例号规则同 [`Cx::redraw`]，保留动作结束时的默认重画。
    pub fn rows_changed(&mut self, surface: &Surface, list: &str) {
        self.change(surface, Some(list));
    }

    /// 只让这个列表重新取行。实例号规则同 [`Cx::redraw`]。同一批里整页重画只覆盖该实例的列表请求。
    pub fn only_rows_changed(&mut self, surface: &Surface, list: &str) {
        self.core.targeted = true;
        self.rows_changed(surface, list);
    }

    /// 改某个输入框里的字。
    pub fn edit(&mut self, surface: &Surface, key: &str, edit: Edit) {
        self.core.link.push(Outbound::Edit { surface: self.target(surface), key: key.to_owned(), edit });
    }

    /// 当前动作是用户在哪一块上做的；任务和订阅来的动作是 `None`。
    pub fn surface(&self) -> Option<&Surface> {
        self.core.user.as_ref().and_then(|(surface, _)| surface.as_ref())
    }

    /// 当前动作带的列表编号。普通表单和后台动作没有列表，返回 `None`。
    pub fn list(&self) -> Option<&str> {
        self.core.user.as_ref().and_then(|(_, act)| act.list.as_deref())
    }

    /// 列表里的行编号，或普通表单的字段 `key`。拖到空白处或无法确认落点时是 `None`。
    pub fn row(&self) -> Option<&str> {
        self.core.user.as_ref().and_then(|(_, act)| act.row.as_deref())
    }

    /// 控件带回来的值：开关的布尔、滑条的数、输入框里的字。
    pub fn value<T: DeserializeOwned>(&self) -> Option<T> {
        self.try_value().ok().flatten()
    }

    /// 没传返回 Ok(None)。用 Option<T> 读显式 null，会得到 Ok(Some(None))。
    pub fn try_value<T: DeserializeOwned>(&self) -> Result<Option<T>, serde_json::Error> {
        self.core.user.as_ref().and_then(|(_, act)| act.value.clone())
            .map(serde_json::from_value).transpose()
    }

    /// 读表单事件，包括列表内的表单。拿不到行号时返回 None。
    pub fn form_event<T: DeserializeOwned>(&self) -> Result<Option<fuyu_view::FormEvent<'_, T>>, serde_json::Error> {
        let Some((_, act)) = &self.core.user else { return Ok(None) };
        act.row.as_deref().map(|row| fuyu_view::FormEvent::read(row, act.list.is_some(), act.value.as_ref())).transpose()
    }
}
