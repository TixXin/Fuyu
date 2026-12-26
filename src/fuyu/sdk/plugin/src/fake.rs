//! 测试用的假主程序：消息照真的走一遍 JSON，别人的服务用假实现顶上。

mod audit;
mod data;
mod escape;
mod find;
mod kept;
mod widgets;

pub use audit::LOCALES;

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::{Arc, Mutex},
    task::{Context, Poll, Waker},
};

use fuyu_api::{
    Caller, Click, Closed, Contract, Edit, Failure, Frame, Inbound, MESSAGE_LIMIT, Outbound, Parts, Point, Signal, Start, Surface, UserAct, Wire, raw, read_batch,
};
use fuyu_view::{Action, Banner, Button, Hover, Line, List, Node, Row, Rows, SendWhen, Trail, check, check_rows, column, ROWS_PER_ASK};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, value::RawValue};

use self::find::{Found, walk, walk_row};
use crate::{Plugin, Runtime, Texts, parse_texts};

const ASKING_MS: u64 = 4_000;
const LARGEST: usize = MESSAGE_LIMIT - 16;

fn too_large(what: &str, size: usize) -> Failure {
    Failure::new(Failure::TOO_LARGE, format!("{what} is {size} bytes, and one message can hold {LARGEST}"))
}

#[derive(Clone, PartialEq)]
struct Press {
    surface: Surface,
    list: Option<String>,
    row: Option<String>,
    on: Action,
    label: String,
    name: String,
    seal: String,
}

impl Press {
    fn of(surface: &Surface, button: &Button, row: Option<(&str, &str)>) -> Self {
        Self {
            surface: surface.clone(),
            list: row.map(|(list, _)| list.to_owned()),
            row: row.map(|(_, row)| row.to_owned()),
            on: button.on.clone(),
            label: button.label.clone(),
            name: button.name.clone(),
            seal: button.seal.clone(),
        }
    }
}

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
    data_dir: String,
    utc_offset_min: i32,
    asking: Vec<(Press, u64)>,
    clicks: BTreeMap<u64, Click>,
    pressed: Option<Press>,
    state: Option<Value>,
    memory: Option<Value>,
    settings: BTreeMap<String, Value>,
    services: BTreeMap<&'static str, Arc<dyn Wire>>,
    inbox: VecDeque<Inbound>,
    answers: BTreeMap<u64, Result<Value, Failure>>,
    calls: Vec<Call>,
    watches: BTreeMap<u64, (String, String, Value)>,
    placed: BTreeMap<Surface, Value>,
    changed: Vec<Surface>,
    edits: Vec<(Surface, String, Edit)>,
    served: Vec<String>,
    afresh: bool,
    points: Option<BTreeSet<(Point, String)>>,
}

impl<P: Plugin> Default for Fake<P> {
    fn default() -> Self {
        Self::new()
    }
}

struct Typed {
    on: Action,
    submit: Action,
    send: SendWhen,
    list: Option<String>,
    row: Option<String>,
}

impl<P: Plugin> Fake<P> {
    pub fn new() -> Self {
        Self {
            runtime: Runtime::default(),
            next: 0,
            now: 1_800_000_000_000,
            locale: "zh-CN".to_owned(),
            system: "windows".to_owned(),
            data_dir: String::new(),
            utc_offset_min: 480,
            asking: Vec::new(),
            clicks: BTreeMap::new(),
            pressed: None,
            state: None,
            memory: None,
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
            afresh: false,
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
            if setting.get("kind").and_then(toml::Value::as_str) == Some("password") {
                self.settings.remove(&key);
                continue;
            }
            if let Some(default) = setting.get("default") {
                self.settings.entry(key).or_insert_with(|| serde_json::to_value(default).expect("default"));
            }
        }
        let points = list("points").into_iter().map(|point| {
            let kind = point.get("kind").cloned().expect("point kind").try_into().expect("unknown point kind");
            assert_ne!(kind, Point::Unknown, "unknown point kind");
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

    /// 现在几点：从 1970 年起的毫秒数，按 UTC 算，也就是 `cx.now_ms()` 读到的数。
    /// 默认 `1_800_000_000_000`（UTC 2027-01-15 08:00）。时间是固定的，只有 [`Fake::pass`] 会往后拨。
    /// `cx.local_ms()` 是它加上 [`Fake::utc_offset`]，和跑测试的电脑在哪个时区无关。
    pub fn at(mut self, now_ms: u64) -> Self {
        self.now = now_ms;
        self
    }

    /// 假装在哪个时区：本地时间比 UTC 快几分钟，默认 `480`（东八区），比 UTC 慢的写负数。
    pub fn utc_offset(mut self, minutes: i32) -> Self {
        self.utc_offset_min = minutes;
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
        let memory = self.memory.as_ref().map(|memory| raw(memory).expect("memory"));
        self.runtime.set_clock(self.now);
        self.send(Inbound::Start(Box::new(Start::new(id)
            .with_settings(self.settings.clone())
            .with_state(state)
            .with_memory(memory)
            .with_locale(self.locale.clone())
            .with_utc_offset_min(self.utc_offset_min)
            .with_data_dir(self.data_dir.clone())
            .with_system(self.system.clone()))));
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
            let message = match message {
                Inbound::Done { id, body } if body.get().len() > LARGEST => Inbound::Failed { id, failure: too_large("the answer", body.get().len()) },
                Inbound::Signal { body, .. } if body.get().len() > LARGEST => continue,
                message => message,
            };
            let wire = serde_json::to_vec(&[message]).expect("inbound");
            assert!(wire.len() <= MESSAGE_LIMIT + 4096, "主程序送不进这么大的消息：{} 字节", wire.len());
            let out = self.runtime.turn(read_batch(&wire));
            for one in &out {
                let size = serde_json::to_vec(one).expect("outbound").len();
                assert!(size + 2 <= MESSAGE_LIMIT, "插件发出的一条消息有 {size} 字节，最多 {MESSAGE_LIMIT}");
            }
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
                Some(wire) => self.answer(&*wire, id, &method, &body, during),
                None => self.calls.push(Call { id, service, method, body: value(&body), during }),
            },
            Outbound::Cancel { id } => self.calls.retain(|call| call.id != id),
            Outbound::Watch { id, service, signal, body, .. } => drop(self.watches.insert(id, (service, signal, value(&body)))),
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
            Outbound::Memory { body } => self.memory = Some(value(&body)).filter(|kept| !kept.is_null()),
            Outbound::Afresh { wanted } => self.afresh = wanted,
            Outbound::Part { .. } | Outbound::Publish { .. } | Outbound::LivePut { .. } | Outbound::WidgetUpdate { .. } => {}
        }
    }

    fn answer(&mut self, wire: &dyn Wire, id: u64, method: &str, body: &RawValue, during: Option<u64>) {
        let parts = Arc::new(Mutex::new(Vec::new()));
        let keep = Arc::clone(&parts);
        let out = Parts::new(Arc::new(move |part| keep.lock().expect("parts").push(part)));
        let click = during.and_then(|seq| self.clicks.get(&seq).cloned());
        let caller = Caller::of(&Arc::from("test-plugin")).with_click(click);
        let mut future = wire.call(caller, method, body.get().as_bytes().to_vec(), out);
        let Poll::Ready(result) = future.as_mut().poll(&mut Context::from_waker(Waker::noop())) else {
            panic!("假实现要当场回答：{method}");
        };
        for part in parts.lock().expect("parts").drain(..) {
            if part.len() > LARGEST {
                let failure = too_large("one part", part.len());
                return self.inbox.push_back(Inbound::Failed { id, failure });
            }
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
        let frame = Frame::new(640, 360, true);
        let node: Node = self.ask(|id| Inbound::Render { id, surface: surface.clone(), frame });
        if let Err(broken) = check(&node) {
            panic!("{broken}");
        }
        self.forget_gone(surface, &node);
        node
    }

    fn forget_gone(&mut self, surface: &Surface, tree: &Node) {
        let mut there = Vec::new();
        walk(tree, None, &mut |found| {
            if let Found::Button(button, row) = found {
                there.push(Press::of(surface, button, row));
            }
        });
        let now = self.now;
        self.asking.retain(|(press, until)| *until > now && (press.surface != *surface || there.contains(press)));
    }

    /// 一个列表的第 `from` 到 `to` 行（不含 `to`），直接放在树里的行和插件 `rows` 给的行都算。
    /// 这一页上没有这个 id 的列表、或者该有行却一行都没给，会 panic。
    pub fn rows(&mut self, surface: &Surface, list: &str, from: u32, to: u32) -> Vec<Row> {
        let tree = self.render(surface);
        let mut lists: Vec<&List> = Vec::new();
        walk(&tree, None, &mut |found| {
            if let Found::Other(Node::List(list)) = found {
                lists.push(list);
            }
        });
        let ids: Vec<&str> = lists.iter().map(|list| list.id.as_str()).collect();
        let found = lists.iter().find(|one| one.id == list);
        let found = found.unwrap_or_else(|| panic!("没有列表 {list}，这一页上的列表：{ids:?}"));
        let to = to.min(found.total);
        let inline = found.rows.len() as u32;
        let mut rows: Vec<Row> = found.rows.iter().take(to as usize).skip(from as usize).cloned().collect();
        let from = from.max(inline);
        if from < to {
            let asked = self.ask_rows(surface, list, from, to);
            assert!(!asked.is_empty(), "列表 {list} 报了 {} 行，rows 却没给第 {from} 到 {to} 行", found.total);
            rows.extend(asked);
        }
        rows
    }

    fn ask_rows(&mut self, surface: &Surface, list: &str, from: u32, to: u32) -> Vec<Row> {
        let rows: Rows = self.ask(|id| Inbound::Rows { id, surface: surface.clone(), list: list.to_owned(), from, to });
        if let Err(broken) = check_rows(&rows.rows) {
            panic!("{broken}");
        }
        rows.rows
    }

    /// 按一下清单里的命令。
    pub fn command(&mut self, command: &str) {
        self.run_command(command, None);
    }

    /// 让一条横幅没了：用户点叉（`Closed::Dismissed`）、到时间等。
    pub fn close_banner(&mut self, id: &str, why: Closed) {
        let surface = Surface::new(Point::Banner, id);
        assert!(self.placed.remove(&surface).is_some(), "没有叫 {id} 的横幅");
        self.send(Inbound::Closed { surface, why });
    }

    /// 带着输入按一下命令：`takes_selection` 的命令，插件用 `cx.value()` 读到它。
    pub fn command_with(&mut self, command: &str, input: &impl Serialize) {
        let input = serde_json::to_value(input).unwrap_or_else(|error| panic!("命令的输入写不成 JSON：{error}"));
        self.run_command(command, Some(input));
    }

    fn run_command(&mut self, command: &str, input: Option<Value>) {
        let command = command.to_owned();
        self.ask::<()>(|id| Inbound::Command { id, command, input });
    }

    pub fn show(&mut self, surface: &Surface) {
        self.send(Inbound::Visible { surface: surface.clone(), visible: true });
    }

    pub fn hide(&mut self, surface: &Surface) {
        self.asking.retain(|(press, _)| press.surface != *surface);
        self.send(Inbound::Visible { surface: surface.clone(), visible: false });
    }

    pub fn act(&mut self, surface: &Surface, act: UserAct) {
        self.press(surface, act, "");
    }

    fn press(&mut self, surface: &Surface, act: UserAct, seal: &str) {
        let seq = self.id();
        if !seal.is_empty() {
            self.clicks.insert(seq, Click::new(seal));
        }
        self.send(Inbound::Act { seq, surface: surface.clone(), act });
    }

    /// 点一个按钮，按它的字或读屏名字找。
    ///
    /// 带 `.confirm(…)` 的按钮和主程序里一样：第一下只是问，什么都不发生；4 秒内再点它一下
    /// （用原来的字或确认那句话都行）才真的执行。[`Fake::escape`]、藏起这一页、用 [`Fake::pass`]
    /// 过掉 4 秒都算没答应。点别的按钮不会取消它。
    ///
    /// 也能点横幅：`Surface::new(Point::Banner, …)`，下面那排按钮和内容里的都找。
    pub fn click(&mut self, surface: &Surface, label: &str) {
        let tree = match self.banner(&surface.id).filter(|_| surface.point == Point::Banner) {
            Some(banner) => {
                let content = banner.content.map(|content| *content);
                column(content.into_iter().chain(banner.buttons.into_iter().map(Node::Button))).into()
            }
            None => self.render(surface),
        };
        let mut buttons = Vec::new();
        walk(&tree, None, &mut |found| {
            if let Found::Button(button, row) = found {
                buttons.push((button, Press::of(surface, button, row)));
            }
        });
        let asked = buttons.iter().find(|(button, press)| button.confirm == label && self.is_asking(press));
        let named = || buttons.iter().find(|(button, _)| button.label == label || button.name == label);
        let (button, press) = asked.or_else(named).unwrap_or_else(|| panic!("没有按钮 {label}"));
        assert!(!button.disabled && !button.busy, "按钮 {label} 现在点不了");
        self.pressed = Some(press.clone());
        if !button.confirm.is_empty() {
            if !self.is_asking(press) {
                self.asking.push((press.clone(), self.now + ASKING_MS));
                return;
            }
            self.asking.retain(|(known, _)| known != press);
        }
        let act = UserAct::new(press.on.clone()).with_list(press.list.clone()).with_row(press.row.clone()).with_value(None);
        let seal = press.seal.clone();
        self.press(surface, act, &seal);
    }

    fn is_asking(&self, press: &Press) -> bool {
        self.asking.iter().any(|(known, until)| known == press && *until > self.now)
    }

    /// 这一页上哪些按钮正在问「确定吗」：给出它们的确认文字，按点的先后。空的就是没在问。
    pub fn asking(&mut self, surface: &Surface) -> Vec<String> {
        let tree = self.render(surface);
        let mut buttons = Vec::new();
        walk(&tree, None, &mut |found| {
            if let Found::Button(button, row) = found {
                buttons.push((Press::of(surface, button, row), button.confirm.clone()));
            }
        });
        let asked = self.asking.iter();
        asked.filter_map(|(press, _)| buttons.iter().find(|(there, _)| there == press).map(|(_, confirm)| confirm.clone())).collect()
    }

    /// 按 Esc：刚点过的那个按钮如果正在问，就不问了。
    pub fn escape(&mut self) {
        if let Some(pressed) = &self.pressed {
            self.asking.retain(|(press, _)| press != pressed);
        }
    }

    /// 点列表、表格或时间线的一整行。
    pub fn tap(&mut self, surface: &Surface, row_id: &str) {
        let tree = self.render(surface);
        let mut hit = None;
        let mut long = Vec::new();
        walk(&tree, None, &mut |found| match found {
            Found::Row(list, row) if row.id == row_id => {
                hit = Some(UserAct::new(row.on.clone()).with_list(Some(list.to_owned())).with_row(Some(row.id.clone())).with_value(None));
            }
            Found::Other(Node::List(list)) if list.total as usize > list.rows.len() => long.push((list.id.clone(), list.total)),
            Found::Other(Node::Table(table)) => {
                if let Some(line) = table.rows.iter().find(|line| line.id == row_id) {
                    hit = Some(UserAct::new(line.on.clone()).with_list(Some(table.id.clone())).with_row(Some(line.id.clone())).with_value(None));
                }
            }
            Found::Other(Node::Timeline(timeline)) => {
                if let Some(moment) = timeline.moments.iter().find(|moment| moment.id == row_id) {
                    hit = Some(UserAct::new(moment.on.clone()).with_list(Some(timeline.id.clone())).with_row(Some(moment.id.clone())).with_value(None));
                }
            }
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
                hit = row.map(|row| UserAct::new(row.on).with_list(Some(list.clone())).with_row(Some(row.id)).with_value(None));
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

    /// 往单行或多行输入框里打字并按回车。有 `.submit()` 的只交它，没有的交 `.on()`。
    pub fn submit(&mut self, surface: &Surface, key: &str, text: &str) {
        let typed = self.typed(surface, key);
        let action = if typed.submit.is_empty() { typed.on } else { typed.submit };
        self.act(surface, UserAct::new(action).with_list(typed.list).with_row(typed.row).with_value(Some(text.into())));
    }

    /// 往输入框里打字，不按回车。和主程序停手后做的一样：把整框的字交给 `.on()`。
    /// 没挂 `.on()` 的、`send(SendWhen::Enter)` 的框这时什么都不交。
    pub fn type_into(&mut self, surface: &Surface, key: &str, text: &str) {
        let typed = self.typed(surface, key);
        if typed.send != SendWhen::Enter && !typed.on.is_empty() {
            self.act(surface, UserAct::new(typed.on).with_list(typed.list).with_row(typed.row).with_value(Some(text.into())));
        }
    }

    fn typed(&mut self, surface: &Surface, key: &str) -> Typed {
        let tree = self.render(surface);
        let mut hit = None;
        walk(&tree, None, &mut |found| {
            let (on, submit, send, row) = match found {
                Found::Input(input, row) if input.key == key => (&input.on, &input.submit, input.send, row),
                Found::Textarea(area, row) if area.key == key => (&area.on, &area.submit, area.send, row),
                _ => return,
            };
            let (list, row) = row.map(|(list, row)| (list.to_owned(), row.to_owned())).unzip();
            hit = Some(Typed { on: on.clone(), submit: submit.clone(), send, list, row });
        });
        hit.unwrap_or_else(|| panic!("没有输入框 {key}"))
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

    /// 把 `list` 里的这几行拖到别的程序里放下。没有这个列表、没有这一行、行上没有文件，就 panic。
    pub fn drag_out(&mut self, surface: &Surface, list: &str, rows: &[&str]) {
        let there = self.rows(surface, list, 0, u32::MAX);
        for id in rows {
            let row = there.iter().find(|row| row.id == *id).unwrap_or_else(|| panic!("列表 {list} 里没有行 {id}"));
            assert!(!row.files.is_empty(), "行 {id} 上没有文件，拖不出去");
        }
        let mut action = Action::default();
        walk(&self.render(surface), None, &mut |found| {
            if let Found::Other(Node::List(made)) = found
                && made.id == list
            {
                action = made.on_dragged.clone();
            }
        });
        if !action.is_empty() {
            self.act(surface, UserAct::new(action).with_list(Some(list.to_owned())).with_row(None).with_value(Some(rows.into())));
        }
    }

    fn value(&mut self, surface: &Surface, action: Action, row: Option<String>, value: Value) {
        self.act(surface, UserAct::new(action).with_list(None).with_row(row).with_value(Some(value)));
    }

    /// 这一页上的所有字，按出现顺序。
    pub fn texts(&mut self, surface: &Surface) -> Vec<String> {
        let tree = self.render(surface);
        let mut texts = Vec::new();
        walk(&tree, None, &mut |found| self.read(surface, found, &mut texts));
        texts.retain(|text| !text.is_empty());
        texts
    }

    /// 同 [`Fake::texts`]，但只收一个列表第 `from` 到 `to` 行里的字。找行的规矩见 [`Fake::rows`]。
    pub fn row_texts(&mut self, surface: &Surface, list: &str, from: u32, to: u32) -> Vec<String> {
        let rows = self.rows(surface, list, from, to);
        let mut texts = Vec::new();
        rows.iter().for_each(|row| walk_row(list, row, &mut |found| self.read(surface, found, &mut texts)));
        texts.retain(|text| !text.is_empty());
        texts
    }

    fn read(&self, surface: &Surface, found: Found<'_>, texts: &mut Vec<String>) {
        match found {
            Found::Button(button, row) if self.is_asking(&Press::of(surface, button, row)) => texts.push(button.confirm.clone()),
            found => read(found, texts),
        }
    }

    /// 给这一路的所有订阅发一次。要区分参数用 [`Fake::emit_for`]。
    pub fn emit<Q, T: Serialize>(&mut self, signal: Signal<Q, T>, value: &T) -> usize {
        self.emit_matching(signal, None, value)
    }

    /// 只给参数相同的订阅发一次。
    pub fn emit_for<Q: Serialize, T: Serialize>(&mut self, signal: Signal<Q, T>, param: Q, value: &T) -> usize {
        self.emit_matching(signal, Some(serde_json::to_value(param).expect("param")), value)
    }
    fn emit_matching<Q, T: Serialize>(&mut self, signal: Signal<Q, T>, param: Option<Value>, value: &T) -> usize {
        let watches: Vec<u64> = self.watches.iter().filter_map(|(id, (service, name, body))| {
            (service == signal.service && name == signal.name && param.as_ref().is_none_or(|p| p == body)).then_some(*id)
        }).collect();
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

    pub fn line(&self, id: &str) -> Option<Line> {
        self.placed_at(Point::Line, id)
    }

    pub fn hover(&self, id: &str) -> Option<Hover> {
        self.placed_at(Point::Hover, id)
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

    /// 插件是不是正等着被重开一次。
    pub fn wants_afresh(&self) -> bool {
        self.afresh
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
}

fn read(found: Found<'_>, texts: &mut Vec<String>) {
    match found {
        Found::Button(button, _) => texts.push(button.label.clone()),
        Found::Row(_, row) => texts.push(row.title.iter().map(|span| span.text.as_str()).collect()),
        Found::Toggle(toggle) => texts.push(toggle.label.clone()),
        Found::Slider(slider) => texts.push(slider.name.clone()),
        Found::Input(input, _) => texts.push(input.value.clone()),
        Found::Textarea(area, _) => texts.push(area.value.clone()),
        Found::Other(Node::Code(code)) => texts.push(code.source.clone()),
        Found::Other(Node::Markdown(markdown)) => texts.push(markdown.source.clone()),
        Found::Other(Node::Diff(diff)) => texts.push(diff.name.clone()),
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
        Found::Other(Node::Menu(menu)) => texts.push(menu.label.clone()),
        Found::Other(Node::Toast(toast)) => texts.push(toast.text.clone()),
        Found::Other(Node::Table(table)) => {
            texts.extend(table.columns.iter().map(|column| column.title.clone()));
            let cells = table.rows.iter().flat_map(|row| &row.cells).chain(&table.totals);
            texts.extend(cells.filter(|cell| cell.node.is_none()).map(|cell| cell.text.clone()));
        }
        Found::Other(Node::Timeline(timeline)) => texts.extend(timeline.moments.iter().map(|moment| moment.title.iter().map(|span| span.text.as_str()).collect())),
        Found::Other(Node::TimedText(timed)) => texts.extend(timed.lines.iter().map(|line| line.text.clone())),
        Found::Other(Node::Preview(preview)) => walk(&preview.content, None, &mut |found| read(found, texts)),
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
