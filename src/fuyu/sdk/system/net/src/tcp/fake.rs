use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Mutex, MutexGuard, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure};
use fuyu_system_base::{Bytes, Error};

use super::{Close, Got, MAX_OPEN, Open, Opened, Read, Tcp, Write};

type Reply<'a, T> = BoxFuture<'a, Result<T, Failure>>;

struct Connection {
    owner: String,
    incoming: VecDeque<u8>,
    end: bool,
}

#[derive(Default)]
struct State {
    devices: BTreeMap<(String, u16), (Bytes, bool)>,
    next: u64,
    connections: BTreeMap<u64, Connection>,
    writes: Vec<Write>,
}

/// 测试用的设备。按地址和端口预置应答，不联网，不走时钟。
/// 没有可读数据且还没结束时立即报 `timeout`。
#[derive(Default)]
#[non_exhaustive]
pub struct FakeTcp {
    state: Mutex<State>,
}

impl FakeTcp {
    /// 给之后的每条连接准备一份数据。IPv6 地址不带方括号。
    pub fn serve(&self, host: &str, port: u16, data: Bytes, end: bool) {
        self.lock().devices.insert((host.to_owned(), port), (data, end));
    }

    /// 追加设备发来的字节。设了 `end` 后，插件读完这些字节再读就会收到 EOF。
    pub fn send(&self, id: u64, data: Bytes, end: bool) -> Result<(), Failure> {
        let mut state = self.lock();
        let line = state.connections.get_mut(&id).filter(|line| !line.end).ok_or_else(gone)?;
        line.incoming.extend(data.0);
        line.end = end;
        Ok(())
    }

    /// 模拟设备异常断开。
    pub fn cut(&self, id: u64) {
        self.lock().connections.remove(&id);
    }

    /// 模拟插件结束运行。
    pub fn release(&self, owner: &str) {
        self.lock().connections.retain(|_, line| line.owner != owner);
    }

    /// 取走插件成功写出的各块数据。
    pub fn take_writes(&self) -> Vec<Write> {
        std::mem::take(&mut self.lock().writes)
    }

    /// 还没关闭的连接总数。
    pub fn open_count(&self) -> usize {
        self.lock().connections.len()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn gone() -> Failure {
    Error::gone("TCP connection closed").into()
}

impl State {
    fn owned(&mut self, caller: &Caller, id: u64) -> Result<&mut Connection, Failure> {
        self.connections
            .get_mut(&id)
            .filter(|line| line.owner == caller.plugin().unwrap_or(""))
            .ok_or_else(gone)
    }
}

impl Tcp for FakeTcp {
    fn open(&self, caller: Caller, request: Open) -> Reply<'_, Opened> {
        Box::pin(async move {
            let host = request.checked_host()?;
            let owner = caller.plugin().unwrap_or("");
            let mut state = self.lock();
            if state.connections.values().filter(|line| line.owner == owner).count() >= MAX_OPEN {
                return Err(Error::busy("too many TCP connections").into());
            }
            let (data, end) = state.devices.get(&(host.to_owned(), request.port))
                .cloned().ok_or_else(|| Failure::new("refused", "no such TCP device"))?;
            state.next += 1;
            let id = state.next;
            state.connections.insert(id, Connection {
                owner: owner.to_owned(),
                incoming: data.0.into(),
                end,
            });
            Ok(Opened::new(id))
        })
    }

    fn write(&self, caller: Caller, request: Write) -> Reply<'_, ()> {
        Box::pin(async move {
            request.validate()?;
            let mut state = self.lock();
            state.owned(&caller, request.id)?;
            state.writes.push(request);
            Ok(())
        })
    }

    fn read(&self, caller: Caller, request: Read) -> Reply<'_, Got> {
        Box::pin(async move {
            request.validate()?;
            let mut state = self.lock();
            let line = state.owned(&caller, request.id)?;
            let count = line.incoming.len().min(request.most as usize);
            if count > 0 {
                return Ok(Got::new(Bytes(line.incoming.drain(..count).collect())));
            }
            if !line.end {
                return Err(Error::timeout("TCP read timed out").into());
            }
            state.connections.remove(&request.id);
            Ok(Got::new(Bytes::default()))
        })
    }

    fn close(&self, caller: Caller, request: Close) -> Reply<'_, ()> {
        Box::pin(async move {
            let mut state = self.lock();
            if state.owned(&caller, request.id).is_ok() {
                state.connections.remove(&request.id);
            }
            Ok(())
        })
    }
}
