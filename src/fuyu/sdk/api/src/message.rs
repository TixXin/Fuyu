use std::collections::BTreeMap;

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, value::RawValue};

use crate::contract::{Failure, SignalKind};
use crate::surface::{Frame, Surface, ViewFrame};
use crate::small_map::SmallMap;
use crate::view::Action;

/// 消息格式的版本。
pub const PROTOCOL: u32 = 1;

/// 插件起来时收到的第一条。
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct Start {
    pub id: u64,
    pub protocol: u32,
    /// 设置项当前的值，键是清单里的 `key`。
    pub settings: BTreeMap<String, Value>,
    /// 上次交出来的状态。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<Box<RawValue>>,
    /// 上次交出来的、只留在内存里的那一份。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<Box<RawValue>>,
    /// 例如 `zh-CN`。
    pub locale: String,
    /// 本地时间比 UTC 快多少分钟。沙箱里的标准库拿不到时区。
    pub utc_offset_min: i32,
    /// 插件自己的数据目录。
    pub data_dir: String,
    /// 跑在什么系统上：`windows` 或 `macos`。
    #[serde(default)]
    pub system: String,
    /// 支持的节点。老主程序没报时为空，必需的控件要在清单里声明 min_fuyu。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub view_nodes: Vec<String>,
    /// 支持的界面特性，见 fuyu_view::FEATURES。老主程序没报时为空。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub view_features: Vec<String>,
}

impl Start {
    pub fn new(id: u64) -> Self {
        Self {
            id,
            protocol: PROTOCOL,
            settings: Default::default(),
            state: None,
            memory: None,
            locale: Default::default(),
            utc_offset_min: Default::default(),
            data_dir: Default::default(),
            system: Default::default(),
            view_nodes: crate::view::Node::KINDS.iter().copied().map(str::to_owned).collect(),
            view_features: crate::view::FEATURES.iter().copied().map(str::to_owned).collect(),
        }
    }
}

crate::setters!(Start {
    with_protocol => protocol: u32,
    with_settings => settings: BTreeMap<String, Value>,
    with_state => state: Option<Box<RawValue>>,
    with_memory => memory: Option<Box<RawValue>>,
    with_locale => locale: String,
    with_utc_offset_min => utc_offset_min: i32,
    with_data_dir => data_dir: String,
    with_system => system: String,
    with_view_nodes => view_nodes: Vec<String>,
    with_view_features => view_features: Vec<String>,
});

/// 用户在某一块上做了什么。
#[derive(Debug, Default, Serialize)]
#[non_exhaustive]
pub struct UserAct {
    pub action: Action,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list: Option<String>,
    /// 列表的行，或表单里的行。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row: Option<String>,
    /// 开关的新值、滑条的数、输入框里的字等。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
}

impl UserAct {
    pub fn new(action: Action) -> Self {
        Self { action, ..Self::default() }
    }
}

crate::setters!(UserAct {
    with_list => list: Option<String>,
    with_row => row: Option<String>,
    with_value => value: Option<Value>,
});

/// 一次提交的当前去向。排队后还可能收到显示回执。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum DeliveryState {
    Shown,
    Queued,
    Unavailable,
}

/// 一条横幅是怎么没的。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Closed {
    /// 用户点了叉，或把它划掉了。
    Dismissed,
    /// 到时间自己收了。
    Expired,
    /// 用户按了上面的按钮。按钮的动作另外送到。
    Acted,
    /// 插件自己收的，或插件停用了。
    Withdrawn,
    /// 要用户回答，可是开着勿扰，浮屿没拦着人，让你交回原处去办。
    HandedBack,
    #[serde(other)]
    Unknown,
}

/// 主程序发给插件的消息。
#[derive(Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Inbound {
    Start(Box<Start>),
    /// 别人调本插件提供的服务。
    Call { id: u64, service: String, method: String, body: Box<RawValue>, caller: Vec<String> },
    /// 本插件发出的调用做完了。
    Done { id: u64, body: Box<RawValue> },
    Failed { id: u64, failure: Failure },
    /// 分段答复的一段。
    Part { id: u64, body: Box<RawValue> },
    Cancel { id: u64 },
    /// 订阅的状态或事件。`watch` 是订阅时给的编号。
    Signal { watch: u64, seq: u64, body: Box<RawValue> },
    /// 这一路订阅出了错。`retrying` 为真时主程序会自动重连。
    WatchFailed { watch: u64, failure: Failure, retrying: bool },
    /// 这一路有事件已无法补送。首尾都是这一路的事件序号，包含两端，和调用链用的 `Signal.seq` 分开。
    Gap { watch: u64, from: u64, to: u64 },
    /// 要这一块的界面树，用 `Done` 回一个节点。
    Render { id: u64, surface: Surface, frame: Frame },
    #[serde(rename = "render")]
    RenderWidget { id: u64, surface: Surface, frame: ViewFrame },
    Drive { name: String, value: f64, final_value: bool },
    /// 要列表的第 `from` 到 `to` 行（不含 `to`），用 `Done` 回。
    Rows { id: u64, surface: Surface, list: String, from: u32, to: u32 },
    /// `seq` 是这条消息的编号：处理它时发出的调用带上它，主程序才认得是用户引起的。旧主程序不给，是 0。
    Act { #[serde(default)] seq: u64, surface: Surface, act: UserAct },
    /// 用户按了清单里的一条命令，用 `Done` 回。`input` 是选中的文字等。
    Command { id: u64, command: String, #[serde(default, skip_serializing_if = "Option::is_none")] input: Option<Value> },
    /// 某一块开始显示、不再显示。
    Visible { surface: Surface, visible: bool },
    /// 只对应同一块的这次提交。
    Delivery { surface: Surface, revision: u64, state: DeliveryState },
    /// 一条横幅没了。
    Closed { surface: Surface, why: Closed },
    /// 设置改了，给全部当前值。
    Settings { values: BTreeMap<String, Value> },
    /// 要停了：用 `Done` 回要保存的状态。
    Stop { id: u64 },
    /// 状态没存进盘时说一次，后来存进去了再说一次。
    Saved { saved: bool },
}

impl Inbound {
    /// 只供主程序直接问某个插件。这里借用 Call 的格式，不登记为服务。
    pub const SETTINGS_SERVICE: &'static str = "$fuyu.settings";
    pub const SETTINGS_OPTIONS: &'static str = "options";

    /// 用同一编号回 SettingsOptions 或 Failed。旧开发包会回服务未就绪。
    pub fn settings_options(id: u64, query: &crate::SettingsQuery) -> Result<Self, Failure> {
        Ok(Self::Call {
            id,
            service: Self::SETTINGS_SERVICE.into(),
            method: Self::SETTINGS_OPTIONS.into(),
            body: raw(query)?,
            caller: Vec::new(),
        })
    }
}

/// 插件改输入框里的字。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", try_from = "Value")]
#[non_exhaustive]
pub enum Edit {
    Clear,
    Set(String),
    /// 插到光标处。
    Insert(String),
    Unknown,
}

impl TryFrom<Value> for Edit {
    type Error = &'static str;

    fn try_from(value: Value) -> Result<Self, Self::Error> {
        let (name, body) = match value {
            Value::String(name) => (name, Value::Null),
            Value::Object(fields) if fields.len() == 1 => fields.into_iter().next().ok_or("empty edit")?,
            _ => return Err("expected one edit"),
        };
        match (name.as_str(), body) {
            ("clear", Value::Null) => Ok(Self::Clear),
            ("set", Value::String(text)) => Ok(Self::Set(text)),
            ("insert", Value::String(text)) => Ok(Self::Insert(text)),
            ("clear" | "set" | "insert", _) => Err("invalid edit body"),
            _ => Ok(Self::Unknown),
        }
    }
}

/// 插件发给主程序的消息。
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outbound {
    Done { id: u64, body: Box<RawValue> },
    Failed { id: u64, failure: Failure },
    Part { id: u64, body: Box<RawValue> },
    /// 用别人的服务。`during` 是正在处理的那条消息的编号，调用链靠它记。
    Call { id: u64, service: String, method: String, body: Box<RawValue>, budget_ms: u32, #[serde(default, skip_serializing_if = "Option::is_none")] during: Option<u64> },
    Cancel { id: u64 },
    /// 订阅一路状态或事件。
    Watch { id: u64, service: String, signal: String, kind: SignalKind, body: Box<RawValue> },
    Unwatch { id: u64 },
    /// `param` 和订阅时的参数相同，省略等于 `null`。状态一律发全量，旧消息没写 `full` 也按全量读。
    Publish {
        service: String,
        signal: String,
        kind: SignalKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        param: Option<Box<RawValue>>,
        #[serde(default = "whole")]
        full: bool,
        body: Box<RawValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        during: Option<u64>,
    },
    /// 某一块要重画；`list` 有值时只是那个列表的行变了。
    Changed { surface: Surface, #[serde(default, skip_serializing_if = "Option::is_none")] list: Option<String> },
    /// 放一个收起条项目、岛下浮条或横幅，内容是 `view::Trail`、`view::Line` 或 `view::Banner`。同一块再放一次就是改它。
    Put { surface: Surface, content: Box<RawValue> },
    Remove { surface: Surface },
    Edit { surface: Surface, key: String, edit: Edit },
    /// 要保存的状态，重启和崩溃后在 `Start` 里交回。
    State { body: Box<RawValue> },
    /// 只留在内存里的那一份，不写盘，在下一次的 `Start` 里交回。`null` 是不用留了。
    Memory { body: Box<RawValue> },
    /// 请主程序等没有画面开着、手上也没事时，把本插件停一次马上再开，好还掉撑大的内存。`wanted` 是假就是收回。主程序每次打开只照做一次。
    Afresh { wanted: bool },
    #[serde(rename = "live.put")]
    LivePut { name: String, seq: u64, value: LiveValue },
    #[serde(rename = "widget.update")]
    WidgetUpdate { instance: String, expected_revision: u64, patch: BTreeMap<String, Value> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LiveValue {
    Number(f64),
    Progress { value: f64, at: u64, rate: f64 },
    Samples(Vec<f64>),
    Unknown,
}

fn whole() -> bool {
    true
}

/// 启动完成时用 `Done` 回的内容。
#[derive(Debug, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Ready {
    /// 提供的服务，例如 `todos/v1`。
    pub serves: Vec<String>,
}

impl Ready {
    pub const fn new(serves: Vec<String>) -> Self {
        Self { serves }
    }
}

/// 认不出来的一条消息。`id` 有值说明对方在等答复，该回 `unsupported`。
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Unknown {
    pub id: Option<u64>,
}

impl Unknown {
    pub const fn new(id: Option<u64>) -> Self {
        Self { id }
    }
}

/// 把任何值写成消息里的 `body`。
pub fn raw<T: Serialize>(value: &T) -> Result<Box<RawValue>, Failure> {
    serde_json::value::to_raw_value(value).map_err(|error| Failure::new(Failure::BAD_RESULT, error.to_string()))
}

/// 读一批消息。一条认不出来不连累别的；整批不是数组时返回一个没有编号的 `Unknown`。
pub fn read_batch<T: DeserializeOwned>(bytes: &[u8]) -> Vec<Result<T, Unknown>> {
    let text = std::str::from_utf8(bytes).unwrap_or_default();
    let Ok(items) = serde_json::from_str::<Vec<&RawValue>>(text) else {
        return vec![Err(Unknown { id: None })];
    };
    items.into_iter().map(|item| serde_json::from_str::<T>(item.get()).map_err(|_| Unknown { id: id_of(item) })).collect()
}

fn id_of(item: &RawValue) -> Option<u64> {
    let outer: SmallMap<&str, &RawValue> = serde_json::from_str(item.get()).ok()?;
    let inner: SmallMap<&str, &RawValue> = serde_json::from_str(outer.entries().first()?.1.get()).ok()?;
    serde_json::from_str(inner.get("id")?.get()).ok()
}
