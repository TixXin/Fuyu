use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure};
use fuyu_system_base::{
    Bytes, Error,
    blob::{Blob, FakeBlob, Id as BlobId, MAX_READ as BLOB_MAX_READ, Read as BlobRead},
};

use super::{
    Close, Got, Ipc, Kept, MAX_BLOB, MAX_OPEN, Open, Opened, Read, ReadBlob, Write, WriteBlob,
    parse_address,
};

type Reply<'a, T> = BoxFuture<'a, Result<T, Failure>>;

struct Endpoint {
    data: Bytes,
    end: bool,
    same_user: bool,
}

struct Connection {
    owner: String,
    incoming: VecDeque<u8>,
    end: bool,
}

#[derive(Default)]
struct State {
    endpoints: BTreeMap<String, Endpoint>,
    refusals: BTreeMap<String, Failure>,
    next: u64,
    connections: BTreeMap<u64, Connection>,
    writes: Vec<Write>,
    asked: Vec<Open>,
}

/// 测试用的本机管道与域套接字服务端。按归一化后的地址预置应答，不碰系统接口，不走时钟。
/// 没有可读数据且还没结束时立即报 `timeout`。
#[derive(Default)]
#[non_exhaustive]
pub struct FakeIpc {
    state: Mutex<State>,
    blobs: Arc<FakeBlob>,
}

impl FakeIpc {
    /// 与测试用的 [`FakeBlob`] 共用大块数据存储。
    pub fn keeping(blobs: Arc<FakeBlob>) -> Self {
        Self { state: Mutex::default(), blobs }
    }

    /// 注册一个当前用户拥有的本机管道或域套接字，给之后的每条连接准备初始数据。
    pub fn serve(&self, address: &str, data: Bytes, end: bool) {
        self.register(address, Endpoint { data, end, same_user: true });
    }

    /// 注册一个属于其他用户的端点：`same_user` 为 `true` 时报 `protected`，为 `false` 时允许连。
    pub fn serve_other_user(&self, address: &str, data: Bytes, end: bool) {
        self.register(address, Endpoint { data, end, same_user: false });
    }

    /// 让指定地址的建连直接返回指定错误（如 `unsupported`、`refused`）。
    pub fn refuse(&self, address: &str, failure: Failure) {
        let key = normalize(address);
        let mut state = self.lock();
        state.endpoints.remove(&key);
        state.refusals.insert(key, failure);
    }

    /// 追加服务端发来的字节。设了 `end` 后，插件读完这些字节再读就会收到 EOF。
    pub fn send(&self, id: u64, data: Bytes, end: bool) -> Result<(), Failure> {
        let mut state = self.lock();
        let line = state.connections.get_mut(&id).filter(|line| !line.end).ok_or_else(gone)?;
        line.incoming.extend(data.0);
        line.end = end;
        Ok(())
    }

    /// 模拟服务端异常断开。
    pub fn cut(&self, id: u64) {
        self.lock().connections.remove(&id);
    }

    /// 模拟插件结束运行，收回该插件的全部连接。
    pub fn release(&self, owner: &str) {
        self.lock().connections.retain(|_, line| line.owner != owner);
    }

    /// 取走插件通过 `write` 与 `write_blob` 成功写出的各块数据。
    pub fn take_writes(&self) -> Vec<Write> {
        std::mem::take(&mut self.lock().writes)
    }

    /// 返回迄今收到的所有 `open` 请求。
    pub fn asked(&self) -> Vec<Open> {
        self.lock().asked.clone()
    }

    /// 还没关闭的连接总数。
    pub fn open_count(&self) -> usize {
        self.lock().connections.len()
    }

    fn register(&self, address: &str, endpoint: Endpoint) {
        let key = normalize(address);
        let mut state = self.lock();
        state.refusals.remove(&key);
        state.endpoints.insert(key, endpoint);
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn normalize(address: &str) -> String {
    parse_address(address).map(|parsed| parsed.as_str().to_owned()).unwrap_or_else(|_| address.to_owned())
}

fn gone() -> Failure {
    Error::gone("IPC connection closed").into()
}

impl State {
    fn owned(&mut self, caller: &Caller, id: u64) -> Result<&mut Connection, Failure> {
        self.connections
            .get_mut(&id)
            .filter(|line| line.owner == caller.plugin().unwrap_or(""))
            .ok_or_else(gone)
    }
}

impl Ipc for FakeIpc {
    fn open(&self, caller: Caller, request: Open) -> Reply<'_, Opened> {
        Box::pin(async move {
            let key = request.validate()?.as_str().to_owned();
            let owner = caller.plugin().unwrap_or("");
            let mut state = self.lock();
            state.asked.push(request.clone());
            if state.connections.values().filter(|line| line.owner == owner).count() >= MAX_OPEN {
                return Err(Error::busy("too many IPC connections").into());
            }
            if let Some(failure) = state.refusals.get(&key) {
                return Err(failure.clone());
            }
            let endpoint = state
                .endpoints
                .get(&key)
                .ok_or_else(|| Error::not_found("no such IPC endpoint"))?;
            if request.same_user && !endpoint.same_user {
                return Err(Error::protected("IPC endpoint belongs to another user").into());
            }
            let data = endpoint.data.0.clone();
            let end = endpoint.end;
            state.next += 1;
            let id = state.next;
            state.connections.insert(id, Connection {
                owner: owner.to_owned(),
                incoming: data.into(),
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

    fn write_blob(&self, caller: Caller, request: WriteBlob) -> Reply<'_, ()> {
        Box::pin(async move {
            request.validate()?;
            let size = self.blobs.size(caller.clone(), BlobId::new(request.blob)).await?;
            if request.offset > size {
                return Err(Error::invalid("IPC blob offset is past end").into());
            }
            let avail = size - request.offset;
            let total = match request.length {
                Some(length) if length > avail => {
                    return Err(Error::invalid("IPC blob length exceeds remaining size").into());
                }
                Some(length) => length,
                None => avail,
            };
            if !(1..=MAX_BLOB).contains(&total) {
                return Err(Error::invalid("IPC blob write length is out of range").into());
            }
            self.lock().owned(&caller, request.id)?;
            let mut collected = Vec::with_capacity(total as usize);
            let mut pos = request.offset;
            let mut left = total;
            while left > 0 {
                let take = left.min(BLOB_MAX_READ);
                let chunk = self
                    .blobs
                    .read(
                        caller.clone(),
                        BlobRead::new(request.blob).with_offset(pos).with_length(Some(take)),
                    )
                    .await?;
                collected.extend_from_slice(&chunk.0);
                pos += take;
                left -= take;
            }
            let mut state = self.lock();
            state.owned(&caller, request.id)?;
            state.writes.push(Write::new(request.id, Bytes(collected)));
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
                return Err(Error::timeout("IPC read timed out").into());
            }
            state.connections.remove(&request.id);
            Ok(Got::new(Bytes::default()))
        })
    }

    fn read_blob(&self, caller: Caller, request: ReadBlob) -> Reply<'_, Kept> {
        Box::pin(async move {
            request.validate()?;
            let owner = caller.plugin().unwrap_or("");
            let (data, end) = {
                let mut state = self.lock();
                let line = state.owned(&caller, request.id)?;
                let wanted = usize::try_from(request.most).unwrap_or(usize::MAX);
                if line.incoming.len() < wanted && !line.end {
                    state.connections.remove(&request.id);
                    return Err(Error::timeout("IPC read timed out").into());
                }
                let take = line.incoming.len().min(wanted);
                let data: Vec<u8> = line.incoming.drain(..take).collect();
                let end = take < wanted && line.end;
                if end {
                    state.connections.remove(&request.id);
                }
                (data, end)
            };
            let size = data.len() as u64;
            let blob = self.blobs.put(owner, data);
            Ok(Kept::new(blob, size, end))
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
