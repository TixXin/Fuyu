//! 写插件用的开发包。插件只写「状态 → 界面 → 动作」，消息怎么收发、状态怎么存由这里做。

mod clock;
mod cx;
mod env;
mod guest;
mod keys;
mod link;
mod parts;
mod paths;
mod reply;
mod runtime;
mod settings;
mod sort;
mod texts;
/// 通过用户选择的文件，在不同插件间交接一组业务记录。
pub mod transfer;

#[cfg(not(target_family = "wasm"))]
pub mod fake;

use serde::{Serialize, de::DeserializeOwned};

pub use clock::Time;
pub use cx::{Cx, Handle, Watch};
pub use env::Env;
pub use guest::Guest;
pub use parts::{Collected, Handled, collect, each};
pub use paths::file_path;
pub use reply::Reply;
pub use runtime::Runtime;
pub use runtime::SettingsContext;
pub use settings::SettingKey;
#[cfg(not(target_family = "wasm"))]
pub use settings::generate_settings;
pub use sort::sort_few;
pub use texts::{Texts, parse_texts};

pub use fuyu_api as api;
pub use fuyu_api::{Closed, DeliveryState, Failure, Frame, Point, Surface, service};
pub use fuyu_view as view;
pub use fuyu_view::{Node, Row, Rows};

/// 主程序里跨线程，插件里只有一个线程。
#[cfg(not(target_family = "wasm"))]
pub trait Movable: Send {}
#[cfg(not(target_family = "wasm"))]
impl<T: Send + ?Sized> Movable for T {}
#[cfg(target_family = "wasm")]
pub trait Movable {}
#[cfg(target_family = "wasm")]
impl<T: ?Sized> Movable for T {}

/// 一次取行请求。范围含 from，不含 to。
#[non_exhaustive]
pub struct RowsRequest<'a> {
    pub surface: &'a Surface,
    pub list: &'a str,
    pub from: u32,
    pub to: u32,
    pub env: &'a Env,
}

impl<'a> RowsRequest<'a> {
    pub fn new(surface: &'a Surface, list: &'a str, range: std::ops::Range<u32>, env: &'a Env) -> Self {
        Self { surface, list, from: range.start, to: range.end, env }
    }

    pub fn range(&self) -> std::ops::Range<u32> {
        self.from..self.to
    }
}

/// 一个插件。结构体里的字段就是状态：每次动作之后自动交给主程序存着，重启后读回来。
/// 存不下来的字段标 `#[serde(skip)]`；以后加字段标 `#[serde(default)]`，不然读不回旧状态。
pub trait Plugin: Default + Serialize + DeserializeOwned + 'static {
    /// 用户操作、任务做完、订阅来了新东西，都变成它的一个值。
    type Act: Serialize + DeserializeOwned + Movable + 'static;

    /// `text/zh.toml` 和 `text/en.toml`。
    const TEXT: Texts = Texts::NONE;

    /// 某一块现在长什么样。
    fn view(&self, surface: &Surface, env: &Env) -> Node;

    /// 处理一个动作。这里不等任何东西，要等的事交给 `cx.run`。
    fn act(&mut self, act: Self::Act, cx: &mut Cx<Self::Act>);

    /// 插件起来时调一次：登记订阅、放收起条项目。
    fn start(&mut self, _cx: &mut Cx<Self::Act>) {}

    /// 长列表的第 `from` 到 `to` 行（不含 `to`）。
    fn rows(&self, _request: RowsRequest<'_>) -> Vec<Row> {
        Vec::new()
    }

    /// 某一块开始显示、不再显示。
    fn visible(&mut self, _surface: &Surface, _visible: bool, _cx: &mut Cx<Self::Act>) {}

    fn drive(&mut self, _name: &str, _value: f64, _final_value: bool, _cx: &mut Cx<Self::Act>) {}

    /// 横幅的去向。用 cx.delivery_revision() 区分同名横幅的多次提交。
    fn banner_delivery(&mut self, _id: &str, _state: DeliveryState, _cx: &mut Cx<Self::Act>) {}

    /// 一条横幅没了。`id` 是弹它时给的那个，`why` 说是用户点叉、到时间还是别的。
    fn banner_closed(&mut self, _id: &str, _why: Closed, _cx: &mut Cx<Self::Act>) {}

    /// 设置改了。
    fn settings_changed(&mut self, _cx: &mut Cx<Self::Act>) {}

    /// 为本插件的动态选择框取候选。依赖值从 query.values 取，回包沿用 query.key。
    /// 只读当前状态。等服务时先取出客户端，取消查询会丢弃返回的任务。
    fn settings_options(
        &self,
        _query: api::SettingsQuery,
        _cx: SettingsContext<'_, Self::Act>,
    ) -> api::BoxFuture<'static, Result<api::SettingsOptions, Failure>> {
        Box::pin(async { Err(Failure::new(Failure::UNSUPPORTED, "settings.options")) })
    }

    /// 用户按了清单里的一条命令。带了选中的文字时用 [`Cx::value`] 取。
    fn command(&mut self, _command: &str, _cx: &mut Cx<Self::Act>) {}

    /// 只留在内存里、不许写进磁盘的那一份，例如用户选中的原文。每次动作之后自动交给主程序拿着，
    /// 插件闲置停掉、出错重开后用 [`Plugin::bring_back`] 还回来；浮屿退出、插件停用、移除或换了来源就没了。
    /// 和状态一样最多 1 MB。没有要留的就回 `None`。
    fn in_memory(&self) -> Option<serde_json::Value> {
        None
    }

    /// 还回来 [`Plugin::in_memory`] 上次交出去的那一份，在 `start` 之前调。
    /// 可能是上一个版本交的，读不懂就当没有。
    fn bring_back(&mut self, _kept: serde_json::Value) {}

    /// 状态没存进磁盘时叫一次，`saved` 是假；后来存进去了再叫一次，`saved` 是真。
    fn state_saved(&mut self, _saved: bool, _cx: &mut Cx<Self::Act>) {}

    /// 订阅出错。主程序会重连时 `retrying` 为真，否则这次订阅已结束。
    fn watch_failed(&mut self, watch: Watch, failure: Failure, retrying: bool, _cx: &mut Cx<Self::Act>) {
        eprintln!("{watch:?}: {failure} (retrying: {retrying})");
    }

    /// 这一路从 `from` 到 `to` 的事件已经缺失，包含两端。可以在这里重新读取服务的当前数据。
    fn events_missed(&mut self, watch: Watch, from: u64, to: u64, _cx: &mut Cx<Self::Act>) {
        eprintln!("{watch:?}: missed events {from}..={to}");
    }

    /// 要停了。
    fn stop(&mut self, _cx: &mut Cx<Self::Act>) {}
}

/// 把插件导出给主程序。每个插件的 `lib.rs` 写一次。
#[macro_export]
macro_rules! export {
    ($plugin:ty) => {
        #[cfg(target_family = "wasm")]
        const _: () = {
            ::std::thread_local! {
                static GUEST: ::std::cell::RefCell<$crate::Guest<$plugin>> = ::std::default::Default::default();
            }

            #[allow(unsafe_code)]
            #[unsafe(no_mangle)]
            extern "C" fn fuyu_buffer(length: usize) -> *mut u8 {
                GUEST.with_borrow_mut(|guest| guest.buffer(length))
            }

            #[allow(unsafe_code)]
            #[unsafe(no_mangle)]
            extern "C" fn fuyu_turn(length: usize) -> u64 {
                GUEST.with_borrow_mut(|guest| guest.turn(length))
            }
        };
    };
}
