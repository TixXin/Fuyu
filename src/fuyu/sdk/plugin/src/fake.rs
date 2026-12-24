//! 测试用的假主程序：消息照真的走一遍 JSON，别人的服务用假实现顶上。

mod find;

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::{Arc, Mutex},
    task::{Context, Poll, Waker},
};

use fuyu_api::{
    Caller, Contract, Edit, Failure, Frame, Inbound, Outbound, PROTOCOL, Parts, Point, Signal, Start, Surface, UserAct, Wire,
    raw, read_batch,
};
use fuyu_view::{Action, Banner, Node, Row, Rows, Trail, check, check_rows, ROWS_PER_ASK};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, value::RawValue};

use self::find::{Found, walk, walk_row};
use crate::{Plugin, Runtime, Texts, parse_texts};

/// 一条没有假实现接着的调用。
#[derive(Debug, Clone)]
pub struct Call {
    pub id: u64,
    pub service: String,
    pub method: String,
    pub body: Value,
    /// 这次调用是因哪条消息引起的。
    pub during: Option<u64>,
}

/// 两份文案都读得出、键一样多。插件测试里调一次。
pub fn assert_texts(texts: Texts) {
    let zh = parse_texts(texts.zh).expect("text/zh.toml");
    let en = parse_texts(texts.en).expect("text/en.toml");
    assert_eq!(zh.keys().collect::<Vec<_>>(), en.keys().collect::<Vec<_>>(), "两份文案的键不一样");
}

pub struct Fake<P: Plugin> {
    runtime: Runtime<P>,
    next: u64,
    now: u64,
    locale: String,
    system: String,
    state: Option<Value>,
    settings: BTreeMap<String, Value>,
    services: BTreeMap<&'static str, Arc<dyn Wire>>,
    inbox: VecDeque<Inbound>,
    answers: BTreeMap<u64, Result<Value, Failure>>,
    calls: Vec<Call>,
    watches: BTreeMap<u64, (String, String)>,
    placed: BTreeMap<Surface, Value>,
    changed: Vec<Surface>,
    edits: Vec<(Surface, String, Edit)>,
    served: Vec<String>,
    points: Option<BTreeSet<(Point, String)>>,
}

impl<P: Plugin> Default for Fake<P> {
    fn default() -> Self {
        Self::new()
    }
}

impl<P: Plugin> Fake<P> {
    pub fn new() -> Self {
        Self {
            runtime: Runtime::default(),
            next: 0,
            now: 1_800_000_000_000,
            locale: "zh-CN".to_owned(),
            system: "windows".to_owned(),
            state: None,
            settings: BTreeMap::new(),
            services: BTreeMap::new(),
            inbox: VecDeque::new(),
            answers: BTreeMap::new(),
            calls: Vec::new(),
            watches: BTreeMap::new(),
            placed: BTreeMap::new(),
            changed: Vec::new(),
            edits: Vec::new(),
            served: Vec::new(),
            points: None,
        }
    }

    /// 读插件的 `Cargo.toml`：设置项先照默认值给上，往清单里没写的接入点放东西就 panic。
    pub fn manifest(mut self, cargo_toml: &str) -> Self {
        let document: toml::Table = toml::from_str(cargo_toml).expect("Cargo.toml");
        let fuyu = &document["package"]["metadata"]["fuyu"];
        let list = |key: &str| fuyu.get(key).and_then(toml::Value::as_array).cloned().unwrap_or_default();
        for setting in list("settings") {
            let key = setting.get("key").and_then(toml::Value::as_str).expect("setting key").to_owned();
            if let Some(default) = setting.get("default") {
                self.settings.entry(key).or_insert_with(|| serde_json::to_value(default).expect("default"));
            }
        }
        let points = list("points").into_iter().map(|point| {
            let kind = point.get("kind").cloned().expect("point kind").try_into().expect("unknown point kind");
            (kind, point.get("id").and_then(toml::Value::as_str).expect("point id").to_owned())
        });
        self.points = Some(points.collect());
        self
    }

    pub fn locale(mut self, locale: &str) -> Self {
        self.locale = locale.to_owned();
        self
    }

    /// 假装跑在哪个系统上，默认 `windows`。
    pub fn system(mut self, system: &str) -> Self {
        self.system = system.to_owned();
        self
    }

    pub fn setting(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.settings.insert(key.to_owned(), value.into());
        self
    }

    /// 上次存下的状态。
    pub fn state(mut self, state: Value) -> Self {
        self.state = Some(state);
        self
    }

    /// 现在几点（毫秒）。
    pub fn at(mut self, now_ms: u64) -> Self {
        self.now = now_ms;
        self
    }

    /// 用一个假实现顶替别人的服务；没顶的调用留在 [`Fake::calls`] 里等你回。
    pub fn serve<C: Contract>(mut self, api: Arc<C::Api>) -> Self {
        self.services.insert(C::NAME, C::serve(api));
        self
    }

    /// 启动插件。启动失败直接 panic。
    pub fn start(mut self) -> Self {
        let id = self.id();
        let state = self.state.as_ref().map(|state| raw(state).expect("state"));
        self.runtime.set_clock(self.now);
        self.send(Inbound::Start(Box::new(Start {
            id,
            protocol: PROTOCOL,
            settings: self.settings.clone(),
            state,
            locale: self.locale.clone(),
            utc_offset_min: 480,
            data_dir: String::new(),
            system: self.system.clone(),
        })));
        let ready = self.answers.remove(&id).expect("插件没回启动").expect("插件启动失败");
        self.served = serde_json::from_value(ready["serves"].clone()).unwrap_or_default();
        self
    }

    fn id(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    /// 发一条消息，把它引出来的往来全部走完。
    pub fn send(&mut self, message: Inbound) {
        self.inbox.push_back(message);
        for _ in 0..1_000 {
            let Some(message) = self.inbox.pop_front() else { return };
            let wire = serde_json::to_vec(&[message]).expect("inbound");
            let out = self.runtime.turn(read_batch(&wire));
            let back = serde_json::to_vec(&out).expect("outbound");
            for message in read_batch::<Outbound>(&back) {
                self.take(message.expect("插件发了读不懂的消息"));
            }
        }
        panic!("插件和假主程序来回发了一千轮还没停");
    }

    fn take(&mut self, message: Outbound) {
        match message {
            Outbound::Done { id, body } => drop(self.answers.insert(id, Ok(value(&body)))),
            Outbound::Failed { id, failure } => drop(self.answers.insert(id, Err(failure))),
            Outbound::Call { id, service, method, body, during, .. } => match self.services.get(service.as_str()).cloned() {
                Some(wire) => self.answer(&*wire, id, &method, &body),
                None => self.calls.push(Call { id, service, method, body: value(&body), during }),
            },
            Outbound::Cancel { id } => self.calls.retain(|call| call.id != id),
            Outbound::Watch { id, service, signal, .. } => drop(self.watches.insert(id, (service, signal))),
            Outbound::Unwatch { id } => drop(self.watches.remove(&id)),
            Outbound::Put { surface, content } => {
                if let Some(points) = &self.points {
                    let declared = points.contains(&(surface.point, surface.id.clone()));
                    assert!(declared, "清单的 points 里没有 {} {}", surface.point.name(), surface.id);
                }
                self.placed.insert(surface, value(&content));
            }
            Outbound::Remove { surface } => drop(self.placed.remove(&surface)),
            Outbound::Changed { surface, .. } => self.changed.push(surface),
            Outbound::Edit { surface, key, edit } => self.edits.push((surface, key, edit)),
            Outbound::State { body } => self.state = Some(value(&body)),
            Outbound::Part { .. } | Outbound::Publish { .. } => {}
        }
    }

    fn answer(&mut self, wire: &dyn Wire, id: u64, method: &str, body: &RawValue) {
        let parts = Arc::new(Mutex::new(Vec::new()));
        let keep = Arc::clone(&parts);
        let out = Parts::new(Arc::new(move |part| keep.lock().expect("parts").push(part)));
        let caller = Caller::of(&Arc::from("test-plugin"));
        let mut future = wire.call(caller, method, body.get().as_bytes().to_vec(), out);
        let Poll::Ready(result) = future.as_mut().poll(&mut Context::from_waker(Waker::noop())) else {
            panic!("假实现要当场回答：{method}");
        };
        for part in parts.lock().expect("parts").drain(..) {
            self.inbox.push_back(Inbound::Part { id, body: text(part) });
        }
        self.inbox.push_back(match result {
            Ok(body) => Inbound::Done { id, body: text(body) },
            Err(failure) => Inbound::Failed { id, failure },
        });
    }

    fn ask<T: DeserializeOwned>(&mut self, make: impl FnOnce(u64) -> Inbound) -> T {
        let id = self.id();
        self.send(make(id));
        let answer = self.answers.remove(&id).expect("插件没回").expect("插件回了失败");
        serde_json::from_value(answer).expect("回的内容读不懂")
    }

    /// 要某一块的界面树。画不出来（超限、能点的没名字）就 panic。
    pub fn render(&mut self, surface: &Surface) -> Node {
        let frame = Frame { width: 640, height: 360, dark: true };
        let node: Node = self.ask(|id| Inbound::Render { id, surface: surface.clone(), frame });
        if let Err(broken) = check(&node) {
            panic!("{broken}");
        }
        node
    }

    pub fn rows(&mut self, surface: &Surface, list: &str, from: u32, to: u32) -> Vec<Row> {
        let rows: Rows = self.ask(|id| Inbound::Rows { id, surface: surface.clone(), list: list.to_owned(), from, to });
        if let Err(broken) = check_rows(&rows.rows) {
            panic!("{broken}");
        }
        rows.rows
    }

    /// 按一下清单里的命令。
    pub fn command(&mut self, command: &str) {
        let command = command.to_owned();
        self.ask::<()>(|id| Inbound::Command { id, command, input: None });
    }

    pub fn show(&mut self, surface: &Surface) {
        self.send(Inbound::Visible { surface: surface.clone(), visible: true });
    }

    pub fn hide(&mut self, surface: &Surface) {
        self.send(Inbound::Visible { surface: surface.clone(), visible: false });
    }

    pub fn act(&mut self, surface: &Surface, act: UserAct) {
        self.send(Inbound::Act { surface: surface.clone(), act });
    }

    /// 点一个按钮，按它的字或读屏名字找。
    pub fn click(&mut self, surface: &Surface, label: &str) {
        let tree = self.render(surface);
        let mut hit = None;
        walk(&tree, None, &mut |found| {
            if let Found::Button(button, row) = found
                && hit.is_none()
                && (button.label == label || button.name == label)
            {
                assert!(!button.disabled && !button.busy, "按钮 {label} 现在点不了");
                hit = Some(UserAct {
                    action: button.on.clone(),
                    list: row.map(|(list, _)| list.to_owned()),
                    row: row.map(|(_, row)| row.to_owned()),
                    value: None,
                });
            }
        });
        let act = hit.unwrap_or_else(|| panic!("没有按钮 {label}"));
        self.act(surface, act);
    }

    /// 点列表的一整行。
    pub fn tap(&mut self, surface: &Surface, row_id: &str) {
        let tree = self.render(surface);
        let mut hit = None;
        let mut long = Vec::new();
        walk(&tree, None, &mut |found| match found {
            Found::Row(list, row) if row.id == row_id => {
                hit = Some(UserAct { action: row.on.clone(), list: Some(list.to_owned()), row: Some(row.id.clone()), value: None });
            }
            Found::Other(Node::List(list)) if list.total as usize > list.rows.len() => long.push((list.id.clone(), list.total)),
            _ => {}
        });
        for (list, total) in long {
            let mut from = 0;
            while hit.is_none() && from < total {
                let rows = self.rows(surface, &list, from, from + ROWS_PER_ASK);
                if rows.is_empty() {
                    break;
                }
                from += ROWS_PER_ASK;
                let row = rows.into_iter().find(|row| row.id == row_id);
                hit = row.map(|row| UserAct { action: row.on, list: Some(list.clone()), row: Some(row.id), value: None });
            }
        }
        let act = hit.unwrap_or_else(|| panic!("没有行 {row_id}"));
        self.act(surface, act);
    }

    /// 拨一个开关，按它的名字找。
    pub fn toggle(&mut self, surface: &Surface, label: &str, on: bool) {
        let tree = self.render(surface);
        let mut hit = None;
        walk(&tree, None, &mut |found| {
            if let Found::Toggle(toggle) = found
                && toggle.label == label
            {
                hit = Some(toggle.on.clone());
            }
        });
        let action = hit.unwrap_or_else(|| panic!("没有开关 {label}"));
        self.value(surface, action, None, on.into());
    }

    /// 往输入框里打字并按回车。
    /// 把这块界面或横幅上叫 `name` 的滑条拖到 `to`。
    pub fn slide(&mut self, surface: &Surface, name: &str, to: f64) {
        let tree = match self.banner(&surface.id).filter(|_| surface.point == Point::Banner) {
            Some(banner) => *banner.content.expect("这条横幅没有内容"),
            None => self.render(surface),
        };
        let mut hit = None;
        walk(&tree, None, &mut |found| {
            if let Found::Slider(slider) = found
                && slider.name == name
            {
                hit = Some(slider.on.clone());
            }
        });
        let action = hit.unwrap_or_else(|| panic!("没有滑条 {name}"));
        self.value(surface, action, None, to.into());
    }

    pub fn submit(&mut self, surface: &Surface, key: &str, text: &str) {
        let tree = self.render(surface);
        let mut hit = None;
        walk(&tree, None, &mut |found| {
            if let Found::Input(input) = found
                && input.key == key
            {
                hit = Some(if input.submit.is_empty() { input.on.clone() } else { input.submit.clone() });
            }
        });
        let action = hit.unwrap_or_else(|| panic!("没有输入框 {key}"));
        self.value(surface, action, None, text.into());
    }

    /// 改表单里的一行。
    pub fn fill(&mut self, surface: &Surface, row: &str, value: impl Into<Value>) {
        let tree = self.render(surface);
        let mut hit = None;
        walk(&tree, None, &mut |found| {
            if let Found::Other(Node::Form(form)) = found
                && form.sections.iter().flat_map(|section| &section.rows).any(|field| field.key == row)
            {
                hit = Some(form.on.clone());
            }
        });
        let action = hit.unwrap_or_else(|| panic!("表单里没有 {row}"));
        self.value(surface, action, Some(row.to_owned()), value.into());
    }

    fn value(&mut self, surface: &Surface, action: Action, row: Option<String>, value: Value) {
        self.act(surface, UserAct { action, list: None, row, value: Some(value) });
    }

    /// 这一页上的所有字，按出现顺序。
    pub fn texts(&mut self, surface: &Surface) -> Vec<String> {
        let tree = self.render(surface);
        let mut texts = Vec::new();
        walk(&tree, None, &mut |found| read(found, &mut texts));
        texts.retain(|text| !text.is_empty());
        texts
    }

    pub fn row_texts(&mut self, surface: &Surface, list: &str, from: u32, to: u32) -> Vec<String> {
        let rows = self.rows(surface, list, from, to);
        let mut texts = Vec::new();
        rows.iter().for_each(|row| walk_row(list, row, &mut |found| read(found, &mut texts)));
        texts.retain(|text| !text.is_empty());
        texts
    }

    /// 让插件订阅的一路东西来一次。返回有几个订阅收到。
    pub fn emit<Q, T: Serialize>(&mut self, signal: Signal<Q, T>, value: &T) -> usize {
        let watches: Vec<u64> = self
            .watches
            .iter()
            .filter(|(_, (service, name))| service == signal.service && name == signal.name)
            .map(|(id, _)| *id)
            .collect();
        for watch in &watches {
            let seq = self.id();
            self.send(Inbound::Signal { watch: *watch, seq, body: raw(value).expect("signal") });
        }
        watches.len()
    }

    /// 回一条还没人答的调用。
    pub fn reply(&mut self, id: u64, value: &impl Serialize) {
        self.calls.retain(|call| call.id != id);
        self.send(Inbound::Done { id, body: raw(value).expect("reply") });
    }

    pub fn fail(&mut self, id: u64, code: &str, message: &str) {
        self.calls.retain(|call| call.id != id);
        self.send(Inbound::Failed { id, failure: Failure::new(code, message) });
    }

    pub fn calls(&self) -> &[Call] {
        &self.calls
    }

    pub fn trail(&self, id: &str) -> Option<Trail> {
        self.placed_at(Point::Collapsed, id)
    }

    pub fn banner(&self, id: &str) -> Option<Banner> {
        self.placed_at(Point::Banner, id)
    }

    fn placed_at<T: DeserializeOwned>(&self, point: Point, id: &str) -> Option<T> {
        self.placed.get(&Surface::new(point, id)).map(|content| serde_json::from_value(content.clone()).expect("content"))
    }

    /// 上次取走之后要求重画过的块。
    pub fn take_changed(&mut self) -> Vec<Surface> {
        std::mem::take(&mut self.changed)
    }

    pub fn take_edits(&mut self) -> Vec<(Surface, String, Edit)> {
        std::mem::take(&mut self.edits)
    }

    /// 插件最后交出来的状态。
    pub fn saved(&self) -> Option<&Value> {
        self.state.as_ref()
    }

    pub fn serves(&self) -> &[String] {
        &self.served
    }

    pub fn plugin(&self) -> &P {
        self.runtime.plugin()
    }

    /// 过一段时间。定时器要另外用 [`Fake::emit`] 叫。
    pub fn pass(&mut self, ms: u64) {
        self.now += ms;
        self.runtime.set_clock(self.now);
    }

    pub fn now(&self) -> u64 {
        self.now
    }

    pub fn change_settings(&mut self, values: BTreeMap<String, Value>) {
        self.settings.extend(values);
        self.send(Inbound::Settings { values: self.settings.clone() });
    }

    /// 停掉插件，返回它交出的状态。
    pub fn stop(&mut self) -> Value {
        self.ask(|id| Inbound::Stop { id })
    }
}

fn read(found: Found<'_>, texts: &mut Vec<String>) {
    match found {
        Found::Button(button, _) => texts.push(button.label.clone()),
        Found::Row(_, row) => texts.push(row.title.iter().map(|span| span.text.as_str()).collect()),
        Found::Toggle(toggle) => texts.push(toggle.label.clone()),
        Found::Slider(slider) => texts.push(slider.name.clone()),
        Found::Input(input) => texts.push(input.value.clone()),
        Found::Other(Node::Text(text)) => texts.push(text.plain()),
        Found::Other(Node::Stack(stack)) => texts.push(stack.title.clone()),
        Found::Other(Node::Empty(empty)) => {
            texts.push(empty.title.clone());
            texts.push(empty.hint.clone());
        }
        Found::Other(Node::Metric(metric)) => {
            if let fuyu_view::Figure::Text(value) = &metric.value {
                texts.push(value.clone());
            }
            texts.push(metric.unit.clone());
            texts.push(metric.caption.clone());
        }
        Found::Other(Node::Badge(badge)) => {
            if let fuyu_view::BadgeKind::Text(text) = &badge.kind {
                texts.push(text.clone());
            }
        }
        Found::Other(_) => {}
    }
}

fn value(body: &RawValue) -> Value {
    serde_json::from_str(body.get()).expect("json")
}

fn text(bytes: Vec<u8>) -> Box<RawValue> {
    RawValue::from_string(String::from_utf8(bytes).expect("utf-8")).expect("json")
}
