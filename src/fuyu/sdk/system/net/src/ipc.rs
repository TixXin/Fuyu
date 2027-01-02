mod fake;

use fuyu_api::{Failure, service};
use fuyu_system_base::{Bytes, Error};
use serde::{Deserialize, Serialize};

pub use fake::FakeIpc;

/// 本机命名管道和 Unix 域套接字客户端服务。
pub const SERVICE: &str = "ipc/v1";
/// 每个插件的连接上限。正在建立的也占一个名额。
pub const MAX_OPEN: usize = 16;
/// 一次内联读取最多 256 KiB。大块数据改用 [`ReadBlob`]。
pub const MAX_READ: u32 = 256 * 1024;
/// 一次内联写入最多 1 MiB。大块数据改用 [`WriteBlob`]。
pub const MAX_WRITE: usize = 1024 * 1024;
/// 单次通过 blob 读入或写出的字节上限，64 MiB。
pub const MAX_BLOB: u64 = 64 * 1024 * 1024;
/// 建连和单次读取的最长等待时间，单位为毫秒。
pub const MAX_WAIT_MS: u32 = 60_000;
/// 单次内联写完的时限，单位为毫秒。
pub const WRITE_MS: u32 = 30_000;
/// 单次流式写出 blob 的时限，单位为毫秒。
pub const WRITE_BLOB_MS: u32 = 120_000;
/// 建连后迟迟没有首次读写，主程序会收回无人接手的连接。
pub const FIRST_USE_MS: u32 = 60_000;
/// Windows 命名管道完整路径的 UTF-16 字符上限。
pub const MAX_PIPE_NAME_CHARS: usize = 256;
/// macOS Unix 域套接字路径的 UTF-8 字节上限（不含结尾空字节）。
pub const MAX_UNIX_PATH_BYTES: usize = 103;

fn same_user_default() -> bool {
    true
}

fn check_wait(ms: u32) -> Result<(), Failure> {
    if !(1..=MAX_WAIT_MS).contains(&ms) {
        return Err(Error::invalid("IPC timeout is out of range").into());
    }
    Ok(())
}

/// 校验并归一化后的本机通信地址。
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Address {
    /// Windows 命名管道，归一化为 `\\.\pipe\<名称>`。
    NamedPipe(String),
    /// Unix 域套接字的绝对路径。
    UnixSocket(String),
}

impl Address {
    /// 归一化后的地址文本。
    pub fn as_str(&self) -> &str {
        match self {
            Self::NamedPipe(path) | Self::UnixSocket(path) => path,
        }
    }
}

/// 校验并解析本机管道或域套接字地址。
pub fn parse_address(address: &str) -> Result<Address, Failure> {
    let invalid = || Error::invalid("expected a local \\\\.\\pipe\\ name or absolute Unix socket path");
    if address.is_empty() || address.chars().any(|ch| ch == '\0' || ch.is_control()) {
        return Err(invalid().into());
    }
    if let Some(rest) = address.strip_prefix(r"\\.\").or_else(|| address.strip_prefix("//./")) {
        if rest.len() < 5
            || !rest.as_bytes()[..4].eq_ignore_ascii_case(b"pipe")
            || !matches!(rest.as_bytes()[4], b'\\' | b'/')
        {
            return Err(invalid().into());
        }
        let name = &rest[5..];
        if name.is_empty() {
            return Err(invalid().into());
        }
        let mut segments = Vec::new();
        for segment in name.split(['\\', '/']) {
            if segment.is_empty()
                || segment == "."
                || segment == ".."
                || segment.chars().any(|ch| matches!(ch, '?' | '*' | ':' | '<' | '>' | '|' | '"'))
            {
                return Err(invalid().into());
            }
            segments.push(segment);
        }
        let normalized = format!(r"\\.\pipe\{}", segments.join(r"\"));
        if normalized.encode_utf16().count() > MAX_PIPE_NAME_CHARS {
            return Err(invalid().into());
        }
        return Ok(Address::NamedPipe(normalized));
    }
    if address.starts_with(r"\\") || address.starts_with("//") {
        return Err(invalid().into());
    }
    if let Some(rest) = address.strip_prefix('/') {
        if rest.is_empty()
            || address.ends_with('/')
            || address.len() > MAX_UNIX_PATH_BYTES
            || rest.split('/').any(|segment| segment.is_empty() || segment == "." || segment == "..")
        {
            return Err(invalid().into());
        }
        return Ok(Address::UnixSocket(address.to_owned()));
    }
    Err(invalid().into())
}

/// 连接一个本机命名管道或 Unix 域套接字。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Open {
    /// Windows 传 `\\.\pipe\<名称>`（也可写 `//./pipe/<名称>`）；macOS 传绝对路径（如 `/tmp/app.sock`）。
    pub address: String,
    /// 建连时限，1 到 [`MAX_WAIT_MS`] 毫秒。
    pub timeout_ms: u32,
    /// 只连当前登录用户启动的服务，默认打开（`true`）。
    #[serde(default = "same_user_default")]
    pub same_user: bool,
}

impl Open {
    /// 指定地址和建连时限，默认开启只连同一用户。
    pub fn new(address: impl Into<String>, timeout_ms: u32) -> Self {
        Self { address: address.into(), timeout_ms, same_user: true }
    }

    /// 设置是否只允许连接当前用户启动的服务端。
    pub fn with_same_user(mut self, same_user: bool) -> Self {
        self.same_user = same_user;
        self
    }

    /// 校验地址和时限，返回归一化后的地址。
    pub fn validate(&self) -> Result<Address, Failure> {
        check_wait(self.timeout_ms)?;
        parse_address(&self.address)
    }
}

/// 仅当前插件的这次运行可用。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Opened {
    /// 连接编号。首次读写要在 [`FIRST_USE_MS`] 毫秒内开始。
    pub id: u64,
}

impl Opened {
    /// 返回新连接的编号。
    pub const fn new(id: u64) -> Self {
        Self { id }
    }
}

/// 要发给对端的一小块字节。大块数据改用 [`WriteBlob`]。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Write {
    /// [`Opened::id`]。
    pub id: u64,
    /// 1 到 [`MAX_WRITE`] 个字节，可含零字节。
    pub data: Bytes,
}

impl Write {
    /// 指定连接和要发的字节。
    pub const fn new(id: u64, data: Bytes) -> Self {
        Self { id, data }
    }

    /// 发送前检查字节长度。
    pub fn validate(&self) -> Result<(), Failure> {
        if !(1..=MAX_WRITE).contains(&self.data.0.len()) {
            return Err(Error::invalid("IPC write length is out of range").into());
        }
        Ok(())
    }
}

/// 将主程序持有的 blob 流式写出到连接，大块数据不进插件内存。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct WriteBlob {
    /// [`Opened::id`]。
    pub id: u64,
    /// `blob/v1` 返回的编号。
    pub blob: u64,
    /// 从 blob 的第几个字节开始写，默认为 0。
    #[serde(default)]
    pub offset: u64,
    /// 最多写出的字节数；留空表示从 `offset` 写到末尾，单次最多 [`MAX_BLOB`] 字节。
    #[serde(default)]
    pub length: Option<u64>,
}

impl WriteBlob {
    /// 指定连接和要写出的 blob 编号。
    pub const fn new(id: u64, blob: u64) -> Self {
        Self { id, blob, offset: 0, length: None }
    }

    /// 指定从 blob 的哪个偏移开始写。
    pub const fn with_offset(mut self, offset: u64) -> Self {
        self.offset = offset;
        self
    }

    /// 指定最多写出的字节数。
    pub const fn with_length(mut self, length: Option<u64>) -> Self {
        self.length = length;
        self
    }

    /// 发送前检查长度上限。
    pub fn validate(&self) -> Result<(), Failure> {
        if let Some(length) = self.length
            && !(1..=MAX_BLOB).contains(&length)
        {
            return Err(Error::invalid("IPC blob write length is out of range").into());
        }
        Ok(())
    }
}

/// 最多取一块数据，不等待凑满。大块数据改用 [`ReadBlob`]。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Read {
    /// [`Opened::id`]。
    pub id: u64,
    /// 1 到 [`MAX_READ`] 个字节。
    pub most: u32,
    /// 单次读取的时限，1 到 [`MAX_WAIT_MS`] 毫秒。
    pub timeout_ms: u32,
}

impl Read {
    /// 指定连接、字节数上限和时限。
    pub const fn new(id: u64, most: u32, timeout_ms: u32) -> Self {
        Self { id, most, timeout_ms }
    }

    /// 读取前检查长度和时限。
    pub fn validate(&self) -> Result<(), Failure> {
        if !(1..=MAX_READ).contains(&self.most) {
            return Err(Error::invalid("IPC read length is out of range").into());
        }
        check_wait(self.timeout_ms)
    }
}

/// 一块字节或明确的流结束标记。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Got {
    /// 只在正常结束时为空。一次读可能只拿到一帧的一部分，也可能包含多帧。
    pub data: Bytes,
    /// 对端正常结束发送，主程序已收回连接。异常断开报 `gone`。
    pub end: bool,
}

impl Got {
    /// 从一次读取构造结果。读到零字节即 EOF。
    pub fn new(data: Bytes) -> Self {
        Self { end: data.0.is_empty(), data }
    }
}

/// 将连接上的大块数据流式读入新 blob，不进插件内存。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ReadBlob {
    /// [`Opened::id`]。
    pub id: u64,
    /// 最多读入多少字节，1 到 [`MAX_BLOB`]。会持续读取直到凑满或对端关闭。
    pub most: u64,
    /// 等待下一块数据的最长静默时间，1 到 [`MAX_WAIT_MS`] 毫秒。
    pub timeout_ms: u32,
}

impl ReadBlob {
    /// 指定连接、最多读入字节数和静默时限。
    pub const fn new(id: u64, most: u64, timeout_ms: u32) -> Self {
        Self { id, most, timeout_ms }
    }

    /// 读取前检查长度和时限。
    pub fn validate(&self) -> Result<(), Failure> {
        if !(1..=MAX_BLOB).contains(&self.most) {
            return Err(Error::invalid("IPC blob read length is out of range").into());
        }
        check_wait(self.timeout_ms)
    }
}

/// 流式读入 blob 后的结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Kept {
    /// 新建的 blob 编号，可用 `blob/v1` 分段读取、保存或释放。
    pub blob: u64,
    /// 实际存入的字节数。
    pub size: u64,
    /// 对端正常结束发送，主程序已收回连接。
    pub end: bool,
}

impl Kept {
    /// 构造存入结果。
    pub const fn new(blob: u64, size: u64, end: bool) -> Self {
        Self { blob, size, end }
    }
}

/// 主动关闭连接。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Close {
    /// [`Opened::id`]。
    pub id: u64,
}

impl Close {
    /// 指定要关闭的连接。
    pub const fn new(id: u64) -> Self {
        Self { id }
    }
}

service! {
    /// 连接本机命名管道（Windows）和 Unix 域套接字（macOS），只做客户端。
    /// 每条连接可以同时有一次读和一次写，同方向重复调用报 `busy`。
    /// 停用、升级或崩溃后连接失效。
    pub trait Ipc as IpcV1 = "ipc/v1" {
        /// 建立连接。取消正在建立的连接会释放名额。
        /// 系统不支持该路径类型报 `unsupported`，不存在报 `not-found`，
        /// 拒接报 `refused`，不属于同一用户或拒绝访问报 `protected`，
        /// 超时报 `timeout`，名额用尽报 `busy`。
        async fn open(Open) -> Opened, within 70;
        /// 在 [`WRITE_MS`] 毫秒内发完一小块字节。
        /// 写到一半出错、超时或取消会断开，已发出的部分无法撤回。
        async fn write(Write) -> (), within 40;
        /// 将 blob 里的字节流式写出，单次最多 [`MAX_BLOB`] 字节。
        /// 写到一半出错、超时或取消会断开。主程序未启用 blob 时报 `unsupported`。
        async fn write_blob(WriteBlob) -> (), within 130;
        /// 等到有数据或 EOF。等待超时报 `timeout`，超时或取消后仍可继续读。
        async fn read(Read) -> Got, within 70;
        /// 将后续字节流式存入新 blob，单次最多 [`MAX_BLOB`] 字节，直到凑满或对端关闭。
        /// 中途出错、超时或取消会断开并删掉半成品 blob。主程序未启用 blob 时报 `unsupported`。
        async fn read_blob(ReadBlob) -> Kept, within 300;
        /// 唤醒等待者并让它们收到 `gone`。重复关闭或关闭别人的编号都没有效果。
        async fn close(Close) -> ();
    }
}

#[cfg(test)]
mod tests;
