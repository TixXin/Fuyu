use serde::{Deserialize, Serialize};

use crate::Node;
use crate::base::{Action, Size, is_default};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Align {
    #[default]
    Stretch,
    Start,
    Center,
    End,
    /// 两头对齐，中间撑开。
    Between,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Fill {
    #[default]
    None,
    Card,
    Sunken,
    #[serde(other)]
    Unknown,
}

/// 排版：一排或一列。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Stack {
    /// 能折叠、能两栏的要写，主程序按它记住展开和选中。
    #[serde(default, skip_serializing_if = "is_default")]
    pub key: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub across: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub gap: Size,
    #[serde(default, skip_serializing_if = "is_default")]
    pub padded: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub align: Align,
    #[serde(default, skip_serializing_if = "is_default")]
    pub fill: Fill,
    #[serde(default, skip_serializing_if = "is_default")]
    pub grow: bool,
    /// 放不下就换行。
    #[serde(default, skip_serializing_if = "is_default")]
    pub wrap: bool,
    /// 宽度小于这个数时横排改竖排，0 是不改。
    #[serde(default, skip_serializing_if = "is_default")]
    pub narrow: u32,
    /// 标题行。
    #[serde(default, skip_serializing_if = "is_default")]
    pub title: String,
    /// 有值就能折叠，值是一开始开不开。要有 `title` 和 `key`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open: Option<bool>,
    /// 点整块。要同时写 `name`。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on: Action,
    #[serde(default, skip_serializing_if = "is_default")]
    pub name: String,
    /// 按 Esc 先做什么，见 [`Stack::on_escape`]。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_escape: Action,
    pub children: Vec<Node>,
}

impl Stack {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Stack {
    with_across => across: bool,
    with_fill => fill: Fill,
    with_narrow => narrow: u32,
    with_open => open: Option<bool>,
    with_name => name: String,
    with_children => children: Vec<Node>,
});

/// 竖着排。
pub fn column<N: Into<Node>>(children: impl IntoIterator<Item = N>) -> Stack {
    Stack { children: children.into_iter().map(Into::into).collect(), ..Stack::default() }
}

/// 横着排。
pub fn row<N: Into<Node>>(children: impl IntoIterator<Item = N>) -> Stack {
    Stack { across: true, ..column(children) }
}

impl Stack {
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = key.into();
        self
    }

    pub fn gap(mut self, gap: Size) -> Self {
        self.gap = gap;
        self
    }

    pub fn padded(mut self) -> Self {
        self.padded = true;
        self
    }

    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    pub fn card(mut self) -> Self {
        self.fill = Fill::Card;
        self.padded = true;
        self
    }

    pub fn grow(mut self) -> Self {
        self.grow = true;
        self
    }

    pub fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn foldable(mut self, key: impl Into<String>, open: bool) -> Self {
        self.key = key.into();
        self.open = Some(open);
        self
    }

    pub fn on<T: Serialize>(mut self, act: T, name: impl Into<String>) -> Self {
        self.on = Action::of(&act);
        self.name = name.into();
        self
    }

    /// 这一页按 Esc 先做这个，岛（小窗）留着。只在真有东西要先收的时候写，没有就别写，再按才关得掉。
    ///
    /// 写了几个时用套得最里面的，一样深用后面的。列表行、弹层和预览里面的不算。
    pub fn on_escape<T: Serialize>(mut self, act: T) -> Self {
        self.on_escape = Action::of(&act);
        self
    }

    pub fn push(mut self, node: impl Into<Node>) -> Self {
        self.children.push(node.into());
        self
    }
}

impl Node {
    /// 这棵树按 Esc 要先做的动作，没写就是 `None`。
    pub fn escape(&self) -> Option<&Action> {
        fn look<'a>(node: &'a Node, depth: usize, best: &mut Option<(usize, &'a Action)>) {
            let Node::Stack(stack) = node else { return };
            if !stack.on_escape.is_empty() && best.is_none_or(|(there, _)| depth >= there) {
                *best = Some((depth, &stack.on_escape));
            }
            stack.children.iter().for_each(|child| look(child, depth + 1, best));
        }
        let mut best = None;
        look(self, 0, &mut best);
        best.map(|(_, action)| action)
    }
}
