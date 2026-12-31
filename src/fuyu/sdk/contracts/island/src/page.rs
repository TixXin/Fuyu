use serde::{Deserialize, Serialize};

/// 一条消息写成 JSON 最多多少字节。
pub const PAGE_MESSAGE_BYTES: usize = 256 * 1024;

/// 插件和它自己的网页窗口之间的一条消息。
///
/// 网页窗口在清单的 `plugin-window/v1` 里写 `page = "assets/page/index.html"`。页面里用
/// `fuyu.send(值)` 和 `fuyu.on(收到的函数)`。
///
/// 从页面来的消息不算用户操作，要用户点过才能做的事，仍要在浮屿画的界面里点。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PageMessage {
    /// 自己的窗口 id，见 [`OpenInstance::id`](crate::OpenInstance::id)。
    pub window: String,
    /// 内容，写成 JSON 最多 256 KB。
    pub data: fuyu_api::Json,
}

impl PageMessage {
    pub const fn new(window: String, data: fuyu_api::Json) -> Self {
        Self { window, data }
    }
}
