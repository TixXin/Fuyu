use std::task::{Context, Poll, Waker};

use fuyu_api::{
    Caller, Closed, Failure, Inbound, Outbound, PROTOCOL, Parts, Point, Ready, Start, Surface, Unknown, UserAct, ViewFrame, raw,
};
use fuyu_view::Rows;
use serde_json::value::RawValue;

use crate::cx::{Core, Cx, Task, Watch};
use crate::link::{bytes_of, text_of};
use crate::Plugin;

const ROUNDS: usize = 32;

/// 查询动态选项时可用的服务和现在的设置。`depends_on` 指名的值以 SettingsQuery 里的为准。
#[non_exhaustive]
pub struct SettingsContext<'a, A>(Cx<'a, A>);

impl<A: crate::Movable + 'static> SettingsContext<'_, A> {
    /// 现在存着的普通设置。可搜索的下拉用它把已选的值放进答复。
    pub fn settings(&self) -> &std::collections::BTreeMap<String, serde_json::Value> {
        self.0.settings()
    }

    /// 先取出客户端，再带进异步任务。
    pub fn service<C: fuyu_api::Contract>(&self) -> std::sync::Arc<C::Api> {
        self.0.service::<C>()
    }
}

/// 一个插件实例：吃一批消息，吐一批消息，从不等待。
pub struct Runtime<P: Plugin> {
    plugin: P,
    core: Core<P::Act>,
    saved: Option<Box<RawValue>>,
    kept: Vec<u8>,
    dirty: bool,
    stopping: Option<u64>,
    images: Vec<u64>,
}

impl<P: Plugin> Default for Runtime<P> {
    fn default() -> Self {
        Self { plugin: P::default(), core: Core::default(), saved: None, kept: Vec::new(), dirty: false, stopping: None, images: Vec::new() }
    }
}

impl<P: Plugin> Runtime<P> {
    /// 固定时间，测试用。
    pub fn set_clock(&mut self, now_ms: u64) {
        self.core.env.clock.set(now_ms);
    }

    pub fn plugin(&self) -> &P {
        &self.plugin
    }

    /// 处理一批消息。
    pub fn turn(&mut self, batch: Vec<Result<Inbound, Unknown>>) -> Vec<Outbound> {
        for message in batch {
            match message {
                Ok(message) => self.take(message),
                Err(Unknown { id: Some(id), .. }) => self.failed(id, Failure::new(Failure::UNSUPPORTED, "unknown message")),
                Err(Unknown { id: None, .. }) => {}
            }
        }
        self.settle();
        for id in std::mem::take(&mut self.images) {
            if self.core.tasks.iter().any(|task| task.during == Some(id)) {
                self.images.push(id);
            } else {
                self.done(id, &());
            }
        }
        if let Some(id) = self.stopping
            && !self.core.tasks.iter().any(|task| task.during == Some(id))
        {
            self.stopping = None;
            self.core.env.clear_surfaces();
            self.dirty = false;
            self.keep();
            match raw(&self.plugin) {
                Ok(body) => self.core.link.push(Outbound::Done { id, body }),
                Err(failure) => self.failed(id, failure),
            }
        }
        self.flush()
    }

    fn cx(&mut self) -> (&mut P, Cx<'_, P::Act>) {
        self.core.targeted = false;
        (&mut self.plugin, Cx { core: &mut self.core })
    }

    fn take(&mut self, message: Inbound) {
        let cause = match &message {
            Inbound::Render { id, surface, .. } | Inbound::RenderWidget { id, surface, .. }
            | Inbound::Rows { id, surface, .. } if surface.point == Point::Unknown => {
                return self.failed(*id, Failure::new(Failure::UNSUPPORTED, "unknown surface"));
            }
            Inbound::Act { surface, .. } | Inbound::Visible { surface, .. } | Inbound::Closed { surface, .. }
                if surface.point == Point::Unknown => return,
            Inbound::Start(start) => Some(start.id),
            Inbound::Command { id, .. } | Inbound::Stop { id } => Some(*id),
            Inbound::Signal { seq, .. } => Some(*seq),
            Inbound::Act { seq, .. } => (*seq > 0).then_some(*seq),
            _ => None,
        };
        self.core.link.origin.set(cause);
        self.core.env.current = match &message {
            Inbound::Render { surface, .. } | Inbound::RenderWidget { surface, .. }
            | Inbound::Rows { surface, .. } | Inbound::Act { surface, .. }
            | Inbound::Visible { surface, .. } => Some(surface.clone()),
            _ => None,
        };
        self.dispatch(message);
        self.core.env.current = None;
        self.core.link.origin.set(None);
    }

    fn dispatch(&mut self, message: Inbound) {
        match message {
            Inbound::Start(start) => self.start(*start),
            Inbound::Call { id, service, method, body, caller }
                if service == Inbound::SETTINGS_SERVICE && method == Inbound::SETTINGS_OPTIONS && caller.is_empty() =>
            {
                self.settings_options(id, &body);
            }
            Inbound::Call { id, service, method, body, caller } => self.serve(id, service, method, body, caller),
            Inbound::Done { id, body } => {
                let mut queue = self.core.link.lock();
                if queue.clocks.remove(&id).is_some() {
                    self.core.env.clock.update(body.get().as_bytes());
                }
                queue.answer(id, Ok(bytes_of(body)));
            }
            Inbound::Failed { id, failure } if self.core.watches.get(&id).is_some() => self.watch_failed(id, failure, false),
            Inbound::Failed { id, failure } => self.core.link.lock().answer(id, Err(failure)),
            Inbound::WatchFailed { watch, failure, retrying } => self.watch_failed(watch, failure, retrying),
            Inbound::Gap { watch, from, to } => {
                if self.core.watches.get(&watch).is_some() {
                    let (plugin, mut cx) = self.cx();
                    plugin.events_missed(Watch(watch), from, to, &mut cx);
                    self.changed();
                    self.dirty = true;
                }
            }
            Inbound::Part { id, body } => {
                let listener = self.core.link.lock().listeners.get(&id).cloned();
                if let Some((during, listener)) = listener {
                    self.core.link.origin.set(during);
                    listener.give(bytes_of(body));
                }
            }
            Inbound::Cancel { id } => {
                if self.images.contains(&id) {
                    self.images.retain(|pending| *pending != id);
                    self.core.tasks.retain(|task| task.during != Some(id));
                }
                if let Some(at) = self.core.tasks.iter().position(|task| task.serves == Some(id)) {
                    drop(self.core.tasks.swap_remove(at));
                }
            }
            Inbound::Signal { watch, body, .. } => {
                if let Some(act) = self.core.watches.get_mut(&watch).and_then(|on| on(&body)) {
                    self.act(act);
                }
            }
            Inbound::Render { id, surface, frame } => {
                self.render(id, &surface, ViewFrame { area: frame, widget: None });
            }
            Inbound::RenderWidget { id, surface, frame } => self.render(id, &surface, frame),
            Inbound::Drive { name, value, final_value } => {
                let (plugin, mut cx) = self.cx();
                plugin.drive(&name, value, final_value, &mut cx);
                self.dirty |= final_value;
            }
            Inbound::Rows { id, surface, list, from, to } => {
                let rows = self.plugin.rows(crate::RowsRequest::new(&surface, &list, from..to, &self.core.env));
                self.done(id, &Rows::new().with_from(from).with_rows(rows));
            }
            Inbound::Act { surface, act, .. } => self.user(surface, act),
            Inbound::Visible { surface, visible } => {
                if visible {
                    self.core.env.visible.insert(surface.clone(), ());
                } else {
                    self.core.env.visible.remove(&surface);
                }
                let (plugin, mut cx) = self.cx();
                plugin.visible(&surface, visible, &mut cx);
                if !visible {
                    self.core.env.frames.remove(&surface);
                }
                self.dirty = true;
            }
            Inbound::Delivery { surface, revision, state } => {
                if surface.point != Point::Banner {
                    return;
                }
                self.core.delivery_revision = Some(revision);
                let (plugin, mut cx) = self.cx();
                plugin.banner_delivery(&surface.id, state, &mut cx);
                self.core.delivery_revision = None;
                self.changed();
                self.dirty = true;
            }
            Inbound::Closed { surface, why } => {
                let refused = surface.point == Point::Window && why == Closed::HandedBack;
                if !refused || self.core.env.visible.get(&surface).is_none() {
                    self.core.env.frames.remove(&surface);
                }
                let (plugin, mut cx) = self.cx();
                plugin.banner_closed(&surface.id, why, &mut cx);
                self.changed();
                self.dirty = true;
            }
            Inbound::Settings { values } => {
                let env = &mut self.core.env;
                env.changed_keys = values.iter().filter(|(key, value)| env.settings.get(*key) != Some(*value))
                    .map(|(key, _)| key.clone())
                    .chain(env.settings.keys().filter(|key| !values.contains_key(*key)).cloned())
                    .collect();
                env.settings = values;
                let (plugin, mut cx) = self.cx();
                plugin.settings_changed(&mut cx);
                self.core.env.changed_keys.clear();
                self.changed();
                self.dirty = true;
            }
            Inbound::Command { id, command, input } => {
                let image = input.as_ref().and_then(|v| v.as_object())
                    .is_some_and(|fields| fields.len() == 1 && fields.get("image").is_some_and(|id| id.is_u64()));
                let act = UserAct::default().with_value(input);
                self.core.user = Some((None, act));
                self.core.command = Some(id);
                let (plugin, mut cx) = self.cx();
                plugin.command(&command, &mut cx);
                self.core.user = None;
                let answered = self.core.command.take().is_none();
                self.changed();
                self.dirty = true;
                match (answered, image) {
                    (true, _) => {}
                    (false, true) => self.images.push(id),
                    (false, false) => self.done(id, &()),
                }
            }
            Inbound::Stop { id } => {
                let (plugin, mut cx) = self.cx();
                plugin.stop(&mut cx);
                self.stopping = Some(id);
                self.dirty = true;
            }
            Inbound::Saved { saved } => {
                let (plugin, mut cx) = self.cx();
                plugin.state_saved(saved, &mut cx);
                self.changed();
                self.dirty = true;
            }
        }
    }

    fn render(&mut self, id: u64, surface: &Surface, frame: ViewFrame) {
        if let Some(widget) = &frame.widget
            && (!matches!(surface.point, Point::Widget | Point::Settings) || surface.instance.as_deref() != Some(widget.instance.as_str()))
        {
            self.core.env.frames.remove(surface);
            return self.failed(id, Failure::new(Failure::BAD_PARAMS, "widget frame does not match its surface"));
        }
        self.core.env.remember_frame(surface, frame);
        let node = self.plugin.view(surface, &self.core.env);
        self.done(id, &node);
    }

    fn watch_failed(&mut self, id: u64, failure: Failure, retrying: bool) {
        if self.core.watches.get(&id).is_none() {
            return;
        }
        let (plugin, mut cx) = self.cx();
        if !retrying {
            cx.unwatch(Watch(id));
        }
        plugin.watch_failed(Watch(id), failure, retrying, &mut cx);
        self.changed();
        self.dirty = true;
    }

    fn start(&mut self, start: Start) {
        if start.protocol != PROTOCOL {
            return self.failed(start.id, Failure::new(Failure::UNSUPPORTED, format!("protocol {}", start.protocol)));
        }
        if let Some(state) = &start.state {
            match serde_json::from_str(state.get()) {
                Ok(plugin) => self.plugin = plugin,
                Err(error) => return self.failed(start.id, Failure::new(Failure::BAD_PARAMS, format!("saved state: {error}"))),
            }
        }
        if let Some(memory) = start.memory {
            self.kept = bytes_of(memory);
            if let Some(kept) = std::str::from_utf8(&self.kept).ok().and_then(|kept| serde_json::from_str(kept).ok()) {
                self.plugin.bring_back(kept);
            }
        }
        let env = &mut self.core.env;
        env.clear_surfaces();
        env.texts = P::TEXT.pick(&start.locale);
        env.locale = start.locale;
        env.settings = start.settings;
        env.clock.offset(start.utc_offset_min);
        env.data_dir = start.data_dir;
        env.system = start.system;
        env.view_nodes = start.view_nodes;
        env.view_features = start.view_features;
        self.saved = self.state().or(start.state);
        let (plugin, mut cx) = self.cx();
        plugin.start(&mut cx);
        let serves = self.core.served.entries().iter().map(|(name, _)| (*name).to_owned()).collect();
        self.done(start.id, &Ready::new(serves));
        self.dirty = true;
    }

    fn settings_options(&mut self, id: u64, body: &RawValue) {
        let Ok(query) = serde_json::from_str(body.get()) else {
            return self.failed(id, Failure::new(Failure::BAD_PARAMS, "settings.options"));
        };
        let (plugin, cx) = self.cx();
        let answer = plugin.settings_options(query, SettingsContext(cx));
        let link = self.core.link.clone();
        let future = Box::pin(async move {
            match answer.await.and_then(|options| raw(&options)) {
                Ok(body) => link.push(Outbound::Done { id, body }),
                Err(failure) => link.push(Outbound::Failed { id, failure }),
            }
            None
        });
        self.core.tasks.push(Task { serves: Some(id), during: Some(id), future });
    }

    fn serve(&mut self, id: u64, service: String, method: String, body: Box<RawValue>, caller: Vec<String>) {
        let wire = self.core.served.get(service.as_str()).cloned();
        let link = self.core.link.clone();
        let caller = Caller::new().with_path(caller.into_iter().map(Into::into).collect());
        let parts = Parts::new(std::sync::Arc::new({
            let link = link.clone();
            move |body| link.push(Outbound::Part { id, body: text_of(body) })
        }));
        let future = Box::pin(async move {
            let result = match wire {
                Some(wire) => wire.call(caller, &method, bytes_of(body), parts).await,
                None => Err(Failure::new(Failure::NOT_READY, service)),
            };
            link.push(match result {
                Ok(body) => Outbound::Done { id, body: text_of(body) },
                Err(failure) => Outbound::Failed { id, failure },
            });
            None
        });
        self.core.tasks.push(Task { serves: Some(id), during: Some(id), future });
    }

    fn user(&mut self, surface: Surface, act: UserAct) {
        let Some(action) = act.action.read::<P::Act>() else {
            eprintln!("unknown action {}", act.action.0);
            return;
        };
        self.core.user = Some((Some(surface), act));
        self.act(action);
        self.core.user = None;
    }

    fn act(&mut self, act: P::Act) {
        let (plugin, mut cx) = self.cx();
        plugin.act(act, &mut cx);
        self.changed();
        self.dirty = true;
    }

    fn settle(&mut self) {
        let mut context = Context::from_waker(Waker::noop());
        for _ in 0..ROUNDS {
            let mut acts = self.core.posted.take();
            let mut tasks = std::mem::take(&mut self.core.tasks);
            tasks.retain_mut(|task| {
                self.core.link.origin.set(task.during);
                let poll = task.future.as_mut().poll(&mut context);
                self.core.link.origin.set(None);
                match poll {
                    Poll::Ready(act) => {
                        acts.extend(act.map(|act| (task.during, act)));
                        false
                    }
                    Poll::Pending => true,
                }
            });
            self.core.tasks.append(&mut tasks);
            acts.extend(self.core.posted.take());
            if acts.is_empty() {
                return;
            }
            for (cause, act) in acts {
                self.core.link.origin.set(cause.or(self.stopping));
                self.act(act);
                self.core.link.origin.set(None);
            }
        }
        eprintln!("actions keep posting actions; the rest waits for the next message");
    }

    fn changed(&mut self) {
        if std::mem::take(&mut self.core.targeted) {
            return;
        }
        let mut queue = self.core.link.lock();
        for (surface, ()) in self.core.env.visible.entries() {
            queue.change(surface, None);
        }
    }

    fn done(&mut self, id: u64, value: &impl serde::Serialize) {
        match raw(value) {
            Ok(body) => self.core.link.push(Outbound::Done { id, body }),
            Err(failure) => self.failed(id, failure),
        }
    }

    fn failed(&mut self, id: u64, failure: Failure) {
        self.core.link.push(Outbound::Failed { id, failure });
    }

    fn keep(&mut self) {
        let now = self.plugin.in_memory().and_then(|kept| serde_json::to_vec(&kept).ok()).unwrap_or_default();
        if now != self.kept {
            let body = if now.is_empty() { b"null".to_vec() } else { now.clone() };
            self.core.link.push(Outbound::Memory { body: text_of(body) });
            self.kept = now;
        }
    }

    fn state(&self) -> Option<Box<RawValue>> {
        raw(&self.plugin)
            .inspect_err(|error| eprintln!("could not serialize plugin state, keeping the previous state: {error}"))
            .ok()
    }

    fn flush(&mut self) -> Vec<Outbound> {
        if std::mem::take(&mut self.dirty) {
            if let Some(body) = self.state()
                && self.saved.as_deref().is_none_or(|saved| saved.get() != body.get())
            {
                self.core.link.push(Outbound::State { body: body.clone() });
                self.saved = Some(body);
            }
            self.keep();
        }
        self.core.link.lock().take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Env, Node, api::{BoxFuture, SettingsOptions, SettingsQuery, Wire}, link::HostWire};
    use serde::{Deserialize, Serialize};
    use serde_json::json;

    #[derive(Default, Serialize, Deserialize)]
    struct Older;

    impl Plugin for Older {
        type Act = ();
        fn view(&self, _: &Surface, _: &Env) -> Node { unreachable!() }
        fn act(&mut self, _: (), _: &mut Cx<()>) { unreachable!() }
    }

    #[derive(Default, Serialize, Deserialize)]
    struct Screens(u32);

    impl Plugin for Screens {
        type Act = ();
        fn view(&self, _: &Surface, _: &Env) -> Node { unreachable!() }
        fn act(&mut self, _: (), _: &mut Cx<()>) { unreachable!() }
        fn command(&mut self, _: &str, _: &mut Cx<()>) { unreachable!() }
        fn settings_changed(&mut self, _: &mut Cx<()>) { self.0 += 1; }
        fn settings_options(
            &self, query: SettingsQuery, _: SettingsContext<'_, ()>,
        ) -> BoxFuture<'static, Result<SettingsOptions, Failure>> {
            let version = self.0;
            Box::pin(async move {
                Ok(SettingsOptions { key: query.key, items: vec![query.values["screen"].clone(), json!(version)] })
            })
        }
    }

    fn ask() -> Inbound {
        Inbound::settings_options(67, &SettingsQuery {
            key: "layout".into(), options_from: "layouts".into(),
            values: [("screen".into(), json!("left"))].into(), query: String::new(),
        }).unwrap()
    }

    #[test]
    fn options_read_state_without_changing_it_or_sending_a_command() {
        let mut runtime = Runtime::<Screens>::default();
        runtime.turn(vec![Ok(Inbound::Start(Box::new(Start::new(1))))]);
        runtime.turn(vec![Ok(Inbound::Settings { values: Default::default() })]);
        let wire = serde_json::to_vec(&[ask()]).unwrap();
        let answer = runtime.turn(fuyu_api::read_batch(&wire));
        let [Outbound::Done { id: 67, body }] = answer.as_slice() else { panic!() };
        let answer: SettingsOptions = serde_json::from_str(body.get()).unwrap();
        assert_eq!(answer.key, "layout");
        assert_eq!(answer.items, [json!("left"), json!(1)]);
        assert_eq!(runtime.plugin().0, 1);
        assert!(runtime.turn(vec![Ok(ask()), Ok(Inbound::Cancel { id: 67 })]).is_empty());
    }

    #[test]
    fn an_answer_nobody_waits_for_any_more_is_not_kept() {
        let mut runtime = Runtime::<Older>::default();
        let wire = HostWire { link: runtime.core.link.clone(), service: "slow/v1", within: &[] };
        let mut calls: Vec<_> = (0..3)
            .map(|_| wire.call(Caller::default(), "think", b"null".to_vec(), Parts::default()))
            .collect();
        calls.truncate(1);
        let done = |id| Ok(Inbound::Done { id, body: raw(&7).unwrap() });
        let failure = Failure::new("dry", "no water");
        runtime.turn(vec![done(1), done(2), Ok(Inbound::Failed { id: 3, failure })]);
        let queue = runtime.core.link.lock();
        assert!(matches!(queue.answers.entries(), [(1, Ok(body))] if body == b"7"));
    }

    #[test]
    fn missing_callback_and_foreign_callers_never_run_the_query() {
        let reply = Runtime::<Older>::default().turn(vec![Ok(ask())]);
        assert!(matches!(&reply[..], [Outbound::Failed { id: 67, failure }] if failure.is(Failure::UNSUPPORTED)));
        let mut other = ask();
        if let Inbound::Call { caller, .. } = &mut other {
            caller.push("@other/demo".into());
        }
        let reply = Runtime::<Screens>::default().turn(vec![Ok(other)]);
        assert!(matches!(&reply[..], [Outbound::Failed { id: 67, failure }] if failure.is(Failure::NOT_READY)));
    }
}
