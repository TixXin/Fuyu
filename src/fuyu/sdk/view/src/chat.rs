use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{Broken, Code, Diff, base::is_default};

/// 一次对话最多 200 轮、共 500 块。正文和思考用 Markdown。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ChatBlock {
    Text(String),
    Thinking(String),
    Code(Code),
    Diff(Diff),
    Tool { name: String, output: String },
    Error(String),
}

/// 一轮只放一个人说的话。自己的气泡靠右。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChatTurn {
    pub id: String,
    pub author: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub mine: bool,
    pub blocks: Vec<ChatBlock>,
}

impl ChatTurn {
    pub fn new(id: impl Into<String>, author: impl Into<String>, blocks: impl IntoIterator<Item = ChatBlock>) -> Self {
        Self { id: id.into(), author: author.into(), mine: false, blocks: blocks.into_iter().collect() }
    }

    pub fn mine(mut self) -> Self {
        self.mine = true;
        self
    }
}

/// 只给最后一轮的最后一个文字、思考或代码块加字。序号从上次的下一号开始。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChatAppend {
    pub turn: String,
    pub seq: u32,
    pub text: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub done: bool,
}

/// 第一次和重开页面给完整记录。中间可以只交 append。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chat {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub turns: Vec<ChatTurn>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub writing: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub seq: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub append: Option<ChatAppend>,
}

pub fn chat(id: impl Into<String>, name: impl Into<String>, turns: impl IntoIterator<Item = ChatTurn>) -> Chat {
    Chat { id: id.into(), name: name.into(), turns: turns.into_iter().collect(), writing: false, seq: 0, append: None }
}

impl ChatBlock {
    fn tail(&mut self) -> Option<&mut String> {
        match self {
            Self::Text(s) | Self::Thinking(s) | Self::Code(Code { source: s, .. }) => Some(s),
            _ => None,
        }
    }
}

impl Chat {
    pub fn writing(mut self, seq: u32) -> Self {
        self.writing = true;
        self.seq = seq;
        self
    }

    pub fn append(mut self, part: ChatAppend) -> Self {
        self.append = Some(part);
        self
    }

    pub fn check(&self) -> Result<(), Broken> {
        if self.name.trim().is_empty() {
            return Err(Broken::Unnamed("对话"));
        }
        if self.id.trim().is_empty() || self.turns.len() > 200 {
            return Err(Broken::InvalidChat);
        }
        if let Some(part) = &self.append {
            if !self.turns.is_empty() || self.seq != 0 || self.writing || part.turn.trim().is_empty() || part.seq == 0 || part.text.len() > 8192 || (part.text.is_empty() && !part.done) {
                return Err(Broken::InvalidChat);
            }
            return Ok(());
        }
        let mut ids = BTreeSet::new();
        let mut count = 0;
        for turn in &self.turns {
            if !ids.insert(&turn.id) {
                return Err(Broken::DuplicateId(turn.id.clone()));
            }
            count += turn.blocks.len();
            if turn.id.trim().is_empty() || turn.author.trim().is_empty() || turn.blocks.is_empty() || count > 500 {
                return Err(Broken::InvalidChat);
            }
            for block in &turn.blocks {
                if let ChatBlock::Tool { name, output } = block
                    && (name.trim().is_empty() || output.len() > 8192)
                {
                    return Err(Broken::InvalidChat);
                }
            }
        }
        let tail = self.turns.last().and_then(|t| t.blocks.last());
        if self.writing && !matches!(tail, Some(ChatBlock::Text(_) | ChatBlock::Thinking(_) | ChatBlock::Code(_))) {
            return Err(Broken::InvalidChat);
        }
        Ok(())
    }

    /// 顺序不对、末轮不对或内容太长时保留原文，返回 false。
    pub fn apply(&mut self, part: &ChatAppend) -> bool {
        if !self.writing || self.seq.checked_add(1) != Some(part.seq) || part.text.len() > 8192 || (part.text.is_empty() && !part.done) {
            return false;
        }
        let Some(turn) = self.turns.last_mut().filter(|t| t.id == part.turn) else { return false };
        let Some(tail) = turn.blocks.last_mut().and_then(ChatBlock::tail) else { return false };
        if tail.len() + part.text.len() > 64 * 1024 {
            return false;
        }
        tail.push_str(&part.text);
        self.seq = part.seq;
        self.writing = !part.done;
        true
    }
}
