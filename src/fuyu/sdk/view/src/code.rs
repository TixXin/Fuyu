use serde::{Deserialize, Serialize};

use crate::base::{Size, is_default};

/// 一段代码：等宽字、按语言上色、带复制按钮。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Code {
    pub source: String,
    /// 例如 `rust`、`ts`、`json`，不填不上色。
    #[serde(default, skip_serializing_if = "is_default")]
    pub language: String,
    /// 超过几行先折起来，0 是不折。
    #[serde(default, skip_serializing_if = "is_default")]
    pub lines: u32,
    /// 长行不折行，横着滚。
    #[serde(default, skip_serializing_if = "is_default")]
    pub nowrap: bool,
}

impl Code {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Code { with_source => source: String });

pub fn code(source: impl Into<String>) -> Code {
    Code { source: source.into(), ..Code::default() }
}

impl Code {
    pub fn language(mut self, language: impl Into<String>) -> Self {
        self.language = language.into();
        self
    }

    pub fn lines(mut self, lines: u32) -> Self {
        self.lines = lines;
        self
    }

    pub fn nowrap(mut self) -> Self {
        self.nowrap = true;
        self
    }
}

/// 改动里的一行。行号从 1 起。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum DiffRow {
    #[non_exhaustive]
    Same { old: u32, new: u32, text: String },
    #[non_exhaustive]
    Added { new: u32, text: String },
    #[non_exhaustive]
    Removed { old: u32, text: String },
    /// 中间省掉了几行没改的。
    Skipped(u32),
    #[serde(untagged)]
    Unknown(serde_json::Value),
}

impl DiffRow {
    pub fn same(old: u32, new: u32, text: String) -> Self {
        Self::Same { old, new, text }
    }

    pub fn added(new: u32, text: String) -> Self {
        Self::Added { new, text }
    }

    pub fn removed(old: u32, text: String) -> Self {
        Self::Removed { old, text }
    }
}

/// 改了什么。给前后两份全文让主程序比，或者给已经比好的行。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Diff {
    #[serde(default, skip_serializing_if = "is_default")]
    pub before: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub after: String,
    /// 填了就用它，`before` 和 `after` 不看。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<DiffRow>,
    /// 文件名或路径，画在顶上。
    #[serde(default, skip_serializing_if = "is_default")]
    pub name: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub language: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub lines: u32,
}

impl Diff {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Diff { with_before => before: String, with_after => after: String, with_rows => rows: Vec<DiffRow> });

pub fn diff(before: impl Into<String>, after: impl Into<String>) -> Diff {
    Diff { before: before.into(), after: after.into(), ..Diff::default() }
}

pub fn diff_rows(rows: impl IntoIterator<Item = DiffRow>) -> Diff {
    Diff { rows: rows.into_iter().collect(), ..Diff::default() }
}

impl Diff {
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    pub fn language(mut self, language: impl Into<String>) -> Self {
        self.language = language.into();
        self
    }

    pub fn lines(mut self, lines: u32) -> Self {
        self.lines = lines;
        self
    }
}

/// Markdown 正文。链接只有 `http`、`https`、`mailto` 能点，点了由主程序打开；不认 HTML。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Markdown {
    pub source: String,
    /// 超过几行先收起来，0 是不收。
    #[serde(default, skip_serializing_if = "is_default")]
    pub lines: u32,
    /// 还在往后写（流式回答）。
    #[serde(default, skip_serializing_if = "is_default")]
    pub writing: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub size: Size,
}

impl Markdown {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Markdown { with_source => source: String });

pub fn markdown(source: impl Into<String>) -> Markdown {
    Markdown { source: source.into(), ..Markdown::default() }
}

impl Markdown {
    pub fn lines(mut self, lines: u32) -> Self {
        self.lines = lines;
        self
    }

    pub fn writing(mut self, writing: bool) -> Self {
        self.writing = writing;
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }
}
