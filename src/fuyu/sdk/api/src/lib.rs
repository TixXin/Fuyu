//! 插件和浮屿之间的约定：服务怎么声明、出错怎么说、两边传什么消息、清单写什么。

mod compat;
mod contract;
pub mod extensions;
mod family;
mod page;
mod inbound;
mod macros;
mod manifest;
mod message;
mod setting_value;
mod settings_blocks;
mod settings_check;
mod show_if;
mod small_map;
mod surface;
mod wants;

pub use compat::{decode_items, extension, read_items, unknown_variant};
pub use serde_json::Value as Json;
pub use contract::{
    BoxFuture, Caller, Click, Client, Confirmation, Contract, Failure, Give, Out, Parts, Shared, Signal,
    SignalKind, Wire, decode, decode_result, encode, encode_request, method_budget_ms,
};
pub use page::{OLDEST_PAGE_NSH, PAGE_NSH, PageMisfit, page_nsh_fits};
pub use wants::Helper;
pub use manifest::{Command, Manifest, PluginRuntime, PointEntry, Setting, SettingKind, Words};
pub use message::{
    Closed, DeliveryState, Edit, Inbound, Outbound, PROTOCOL, LiveValue, Ready, Start, Unknown, UserAct, raw, read_batch,
};
pub use settings_blocks::{
    BlockKind, SettingDetails, SettingsBlock, SettingsGroup, SettingsOptions, SettingsQuery,
};
pub use show_if::{ShowIf, conditions_hold, goes_round, is_wanted};
pub use surface::{Frame, Point, Surface, ViewFrame, WidgetContext, WingAction};

pub use fuyu_view as view;
#[doc(hidden)]
pub use fuyu_view::setters;

/// 主程序和插件之间一条消息最多多少字节，两个方向都一样。字节走 Base64，会长三分之一。
pub const MESSAGE_LIMIT: usize = 4 << 20;

#[doc(hidden)]
pub use serde_json::value::RawValue;
#[doc(hidden)]
pub use small_map::SmallMap;
