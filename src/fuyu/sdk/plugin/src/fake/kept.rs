use fuyu_api::Inbound;
use serde_json::Value;

use super::Fake;
use crate::Plugin;

impl<P: Plugin> Fake<P> {
    /// 插件自己的数据目录，也就是 `cx.data_dir()` 读到的；默认是空的。
    pub fn data_dir(mut self, folder: &str) -> Self {
        self.data_dir = folder.to_owned();
        self
    }

    /// 上次交给主程序拿着的、只留内存的那一份（[`Plugin::in_memory`]）。
    pub fn memory(mut self, memory: Value) -> Self {
        self.memory = Some(memory);
        self
    }

    /// 插件现在交给主程序拿着的、只留内存的那一份。
    pub fn in_memory(&self) -> Option<&Value> {
        self.memory.as_ref()
    }

    /// 告诉插件状态没存进磁盘（假），或者又存进去了（真）。
    pub fn state_saved(&mut self, saved: bool) {
        self.send(Inbound::Saved { saved });
    }
}
