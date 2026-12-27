use fuyu_api::{Inbound, Signal, Surface, raw};
use serde::Serialize;
use serde_json::{Value, value::RawValue};

use super::{Fake, Plugin, value};

pub(super) const LIMIT: usize = 1 << 20;

impl<P: Plugin> Fake<P> {
    /// 按参数投递，按主程序的 1 MiB 上限保留状态和内存。
    pub fn strict(mut self) -> Self {
        self.strict = true;
        self
    }

    pub(super) fn save(&mut self, body: &RawValue) {
        let saved = !self.strict || body.get().len() <= LIMIT;
        if saved {
            self.state = Some(value(body));
        }
        if self.unsaved == saved {
            self.unsaved = !saved;
            self.inbox.push_back(Inbound::Saved { saved });
        }
    }

    /// 取走刷新请求。没有列表名表示整页。
    pub fn take_refreshes(&mut self) -> Vec<(Surface, Option<String>)> {
        std::mem::take(&mut self.changed)
    }

    /// 给这一路的所有订阅发一次。严格模式只匹配空参数。要区分参数用 [`Fake::emit_for`]。
    pub fn emit<Q, T: Serialize>(&mut self, signal: Signal<Q, T>, value: &T) -> usize {
        self.emit_matching(signal, self.strict.then_some(Value::Null), value)
    }

    /// 只给参数相同的订阅发一次。
    pub fn emit_for<Q: Serialize, T: Serialize>(&mut self, signal: Signal<Q, T>, param: Q, value: &T) -> usize {
        self.emit_matching(signal, Some(serde_json::to_value(param).expect("param")), value)
    }

    fn emit_matching<Q, T: Serialize>(&mut self, signal: Signal<Q, T>, param: Option<Value>, value: &T) -> usize {
        let watches: Vec<u64> = self.watches.iter().filter_map(|(id, (service, name, kind, body))| {
            (service == signal.service && name == signal.name && *kind == signal.kind && param.as_ref().is_none_or(|p| p == body)).then_some(*id)
        }).collect();
        for watch in &watches {
            let seq = self.id();
            self.send(Inbound::Signal { watch: *watch, seq, body: raw(value).expect("signal") });
        }
        watches.len()
    }
}
