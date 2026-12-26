//! 插件和浮屿之间的约定：服务怎么声明、出错怎么说、两边传什么消息、清单写什么。

mod contract;
mod inbound;
mod macros;
mod manifest;
mod message;
mod settings_blocks;
mod settings_check;
mod setting_value;
mod show_if;
mod small_map;
mod surface;

pub use contract::{
    BoxFuture, Caller, Click, Contract, Failure, Give, Out, Parts, Shared, Signal, SignalKind, Wire, decode, encode,
};
pub use manifest::{Command, Manifest, PluginRuntime, PointEntry, Setting, SettingKind, Words};
pub use message::{
    Closed, Edit, Inbound, Outbound, PROTOCOL, Ready, Start, Unknown, UserAct, raw, read_batch,
};
pub use settings_blocks::{BlockKind, SettingDetails, SettingsBlock, SettingsGroup, SettingsQuery, SettingsOptions};
pub use show_if::{ShowIf, goes_round, is_wanted, conditions_hold};
pub use surface::{Frame, Point, Surface};

pub use fuyu_view as view;

/// 主程序和插件之间一条消息最多多少字节，两个方向都一样。字节走 Base64，会长三分之一。
pub const MESSAGE_LIMIT: usize = 4 << 20;

#[doc(hidden)]
pub use serde_json::value::RawValue;
#[doc(hidden)]
pub use small_map::SmallMap;
