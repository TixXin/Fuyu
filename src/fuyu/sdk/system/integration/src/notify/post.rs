use std::collections::HashSet;

use fuyu_api::Failure;
use serde::{Deserialize, Serialize};

use super::{Access, FakeNotify, MAX_TEXT};

/// 通知上的一个按钮。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Button {
    /// 在这条通知里唯一。
    pub id: String,
    /// 给人看的字。
    pub label: String,
}

/// 插件自己的系统通知。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Post {
    /// 同一个插件内的编号，最多 128 字节。再次发送会替换原通知。
    pub id: String,
    /// 标题，必填。
    pub title: String,
    /// 正文。
    pub body: String,
    /// 至多三个。系统可能折叠在菜单里。
    pub buttons: Vec<Button>,
    /// 图片的本机绝对路径，PNG、JPEG 或 GIF。只在用户操作时使用。Mac 上限 8 MiB。
    pub image: Option<String>,
    /// 不播放提示音。
    pub silent: bool,
}

impl Post {
    /// 检查长度、空标题和重复按钮。
    pub fn valid(&self) -> bool {
        let short = |s: &str| !s.trim().is_empty() && s.len() <= 128 && !s.contains('\0');
        let mut ids = HashSet::new();
        short(&self.id)
            && !self.title.trim().is_empty()
            && self.title.len() <= MAX_TEXT
            && self.body.len() <= MAX_TEXT
            && !self.title.contains('\0')
            && !self.body.contains('\0')
            && self.buttons.len() <= 3
            && self
                .buttons
                .iter()
                .all(|b| short(&b.id) && short(&b.label) && ids.insert(&b.id))
    }
}

/// 点击的是哪一条。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pressed {
    /// 通知编号。
    pub id: String,
    /// 按钮编号。点正文时为空。
    pub button: Option<String>,
}

/// 系统允许显示通知吗。查不到的设置留空。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Quiet {
    /// 发送权限，与读其他程序的通知分开。
    pub access: Access,
    /// 系统建议暂不打扰用户。
    pub quiet: Option<bool>,
    /// 锁屏时隐藏正文。
    pub hide_locked: Option<bool>,
}

impl FakeNotify {
    /// 模拟发送权限和勿扰状态。
    pub fn set_quiet(&self, state: Quiet) {
        self.lock().quiet = state;
    }

    /// 假装锁屏或解锁。锁着时 [`posted`](Self::posted) 给出遮住后的样子，按不让锁屏显示内容算。
    pub fn set_locked(&self, locked: bool) {
        self.lock().locked = locked;
    }

    /// 还没撤的通知。
    pub fn posted(&self) -> Vec<Post> {
        let held = self.lock();
        let posts = held.posts.values().cloned();
        if !held.locked {
            return posts.collect();
        }
        posts
            .map(|post| Post {
                title: "Fuyu".into(),
                body: "1 new reminder".into(),
                buttons: Vec::new(),
                image: None,
                ..post
            })
            .collect()
    }

    pub(super) fn put(&self, plugin: &str, post: Post, update: bool) -> Result<(), Failure> {
        if !post.valid() {
            return Err(Failure::new("bad-params", "invalid notification"));
        }
        let mut held = self.lock();
        let key = (plugin.to_owned(), post.id.clone());
        if update && !held.posts.contains_key(&key) {
            return Err(Failure::new("not-found", "notification is gone"));
        }
        if held.quiet.access != Access::Allowed {
            return Err(Failure::new("os-permission", "notifications: not allowed"));
        }
        held.posts.insert(key, post);
        Ok(())
    }
}
