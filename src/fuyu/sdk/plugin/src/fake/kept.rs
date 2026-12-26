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

    /// 停掉插件，返回它交出的状态。停机时的调用都要有假实现。
    pub fn stop(&mut self) -> Value {
        let id = self.begin_stop();
        self.take_stopped(id).expect("插件没回停机。要手动回答调用，请用 begin_stop 和 take_stopped")
    }

    /// 发出停机请求，返回请求编号。需要手动回答停机时的调用时，用它代替 [`Fake::stop`]。
    pub fn begin_stop(&mut self) -> u64 {
        let id = self.id();
        self.send(Inbound::Stop { id });
        id
    }

    /// 用 [`Fake::begin_stop`] 的编号取走停机回包。插件还在收尾时返回 `None`。
    pub fn take_stopped(&mut self, id: u64) -> Option<Value> {
        self.answers.remove(&id).map(|answer| answer.expect("插件停机失败"))
    }
}
