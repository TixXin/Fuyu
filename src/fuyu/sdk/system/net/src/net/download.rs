use std::{
    collections::VecDeque,
    sync::{Mutex, PoisonError},
};

use fuyu_api::{Failure, Out};
use serde::{Deserialize, Serialize};

/// 一次可以同时试的地址数。
pub const MAX_MIRRORS: usize = 4;

/// 下载同一份文件。再次给出相同路径和摘要，就会尝试接着下。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    /// 一到四个 HTTP 或 HTTPS 地址。
    pub urls: Vec<String>,
    /// 插件数据目录下的相对路径。父目录须已存在。
    pub path: String,
    /// 预计字节数，最多接收两倍。
    pub size: u64,
    /// 必填，64 位十六进制。校验通过才替换目标。
    pub sha256: String,
}

/// 当前进度。服务器不支持续传时会从零重新报。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// 包括续传前的字节。
    pub received: u64,
    /// 服务器说的完整大小。没说就留空。
    pub total: Option<u64>,
    /// 已经核对并保存。
    pub done: bool,
}

#[derive(Default)]
pub(super) struct Transfers {
    asked: Mutex<Vec<Download>>,
    cancelled: Mutex<Vec<String>>,
    answers: Mutex<VecDeque<Result<Vec<Progress>, Failure>>>,
}

impl super::FakeNet {
    /// 排好下一次下载的进度或失败。不会写文件。
    pub fn answer_download(&self, answer: Result<Vec<Progress>, Failure>) {
        self.transfers
            .answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(answer);
    }

    /// 假实现立即返回排好的结果，没有在途任务。这里记录插件要求取消的路径。
    pub fn cancelled_downloads(&self) -> Vec<String> {
        self.transfers
            .cancelled
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// 看插件要求下载什么。
    pub fn downloads(&self) -> Vec<Download> {
        self.transfers
            .asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Transfers {
    pub(super) fn cancel(&self, path: String) -> bool {
        self.cancelled
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(path);
        false
    }

    pub(super) fn send(&self, ask: Download, out: Out<Progress>) -> Result<(), Failure> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(ask);
        let answer = self
            .answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front();
        let steps = answer.ok_or_else(|| Failure::new("unreachable", "offline"))??;
        steps.iter().try_for_each(|step| out.send(step))
    }
}
