mod fake;

use std::net::{IpAddr, Ipv6Addr};

use fuyu_api::{Failure, service};
use fuyu_system_base::{Bytes, Error};
use serde::{Deserialize, Serialize};

pub use fake::FakeTcp;

/// 直连设备的明文 TCP 服务。
pub const SERVICE: &str = "tcp/v1";
/// 每个插件的连接上限。正在建立的也占一个名额。
pub const MAX_OPEN: usize = 16;
/// 一次最多读 256 KiB。
pub const MAX_READ: u32 = 256 * 1024;
/// 一次最多写 1 MiB。
pub const MAX_WRITE: usize = 1024 * 1024;
/// 建连和单次读取的最长等待时间，单位为毫秒。
pub const MAX_WAIT_MS: u32 = 60_000;
/// 写完一整块的时限，单位为毫秒。
pub const WRITE_MS: u32 = 30_000;
/// 建连后迟迟没有首次读写，主程序会收回无人接手的连接。
pub const FIRST_USE_MS: u32 = 60_000;

fn check_wait(ms: u32) -> Result<(), Failure> {
    if !(1..=MAX_WAIT_MS).contains(&ms) {
        return Err(Error::invalid("TCP timeout is out of range").into());
    }
    Ok(())
}

/// 一次只连用户指定的一个端点。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Open {
    /// 域名、IPv4 或 IPv6。IPv6 可以带一对方括号。端口单独传。
    pub host: String,
    /// 设备端口，不能为零。
    pub port: u16,
    /// 解析域名和建立连接共用的时限，1 到 [`MAX_WAIT_MS`] 毫秒。
    pub timeout_ms: u32,
}

impl Open {
    /// 指定设备地址、端口和时限。
    pub fn new(host: impl Into<String>, port: u16, timeout_ms: u32) -> Self {
        Self { host: host.into(), port, timeout_ms }
    }

    /// 校验参数，去掉 IPv6 外面的方括号。域名由主程序转成 ASCII 后解析。
    pub fn checked_host(&self) -> Result<&str, Failure> {
        check_wait(self.timeout_ms)?;
        let invalid = || Error::invalid("expected a TCP host and a nonzero port");
        let host = self.host.as_str();
        if self.port == 0 || host.is_empty() || host.len() > 1024 {
            return Err(invalid().into());
        }
        if let Some(ip) = host.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            ip.parse::<Ipv6Addr>().map_err(|_| invalid())?;
            return Ok(ip);
        }
        if host.parse::<IpAddr>().is_ok() {
            return Ok(host);
        }
        let name = host.strip_suffix('.').unwrap_or(host);
        if (name.is_ascii() && name.len() > 253)
            || name.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            || name.split('.').any(|label| {
                label.is_empty()
                    || (label.is_ascii() && label.len() > 63)
                    || label.starts_with('-')
                    || label.ends_with('-')
                    || !label.chars().all(|c| c.is_alphanumeric() || c == '-')
            })
        {
            return Err(invalid().into());
        }
        Ok(host)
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

/// 要发给设备的字节。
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

    /// 在向设备发送之前检查长度。
    pub fn validate(&self) -> Result<(), Failure> {
        if !(1..=MAX_WRITE).contains(&self.data.0.len()) {
            return Err(Error::invalid("TCP write length is out of range").into());
        }
        Ok(())
    }
}

/// 最多取一块数据，不等待凑满。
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

    /// 在读取之前检查长度和时限。
    pub fn validate(&self) -> Result<(), Failure> {
        if !(1..=MAX_READ).contains(&self.most) {
            return Err(Error::invalid("TCP read length is out of range").into());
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
    /// 从一次非零长度的系统读取构造结果。读到零字节就是 EOF。
    pub fn new(data: Bytes) -> Self {
        Self { end: data.0.is_empty(), data }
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
    /// 直连明文 TCP。需要加密时用 `tls/v1`。每条连接可以同时有一次读和一次写，
    /// 同方向重复调用报 `busy`。停用、升级或崩溃后连接失效。
    pub trait Tcp as TcpV1 = "tcp/v1" {
        /// 取消正在建立的连接会释放名额。解析失败报 `no-host`，拒接报 `refused`，
        /// 不可达报 `unreachable`，超时报 `timeout`，名额用尽报 `busy`。
        async fn open(Open) -> Opened, within 70;
        /// 在 [`WRITE_MS`] 毫秒内全部交给系统，设备可能还没收到。
        /// 写到一半出错、超时或取消会断开，已经发出的部分无法撤回，不要自动重发。
        async fn write(Write) -> (), within 40;
        /// 等到有数据或 EOF。等待超时报 `timeout`，等待期间取消或超时后仍可读。
        async fn read(Read) -> Got, within 70;
        /// 唤醒等待者并让它们收到 `gone`。重复关闭或关闭别人的编号都没有效果。
        async fn close(Close) -> ();
    }
}

#[cfg(test)]
mod tests;
