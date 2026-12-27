use fuyu_system_base::Bytes;
use serde::{Deserialize, Serialize};

/// 摘要输入。文件名用正斜杠，可以相对插件数据目录。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Input {
    /// 直接传入的字节，最多 1 MiB。
    Bytes(Bytes),
    /// 文件路径。
    Path(String),
    /// 大块数据的编号。
    Blob(u64),
}

/// 用主程序保管的对称密钥做 HMAC-SHA-256。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hmac {
    /// 专门用于签消息的密钥编号，由 make_secret 或 load_secret 取得。
    pub key: u64,
    /// 要签的内容。
    pub data: Input,
}

/// 一次要的随机字节上限。
pub const MAX_RANDOM: u32 = 65_536;
