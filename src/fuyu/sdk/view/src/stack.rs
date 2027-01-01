use serde::{Deserialize, Serialize};

use crate::Node;
use crate::base::{Action, Color, Size, is_default};
use crate::image::Radius;
use crate::motion::Motion;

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

/// 一块里面的整套配色。只填要换的，其余照浮屿的主题。
///
/// 换了 `base`，这一块会铺上它当底，里面的字、按钮、输入框都按它重新配。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Colors {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ink: Option<Color>,
}

impl Colors {
    pub fn new() -> Self {
        Self::default()
    }

    /// 强调色：主按钮、选中、开关、进度。
    pub fn accent(mut self, color: Color) -> Self {
        self.accent = Some(color);
        self
    }

    /// 底色。
    pub fn base(mut self, color: Color) -> Self {
        self.base = Some(color);
        self
    }

    /// 文字色。太淡时会调到看得清。
    pub fn ink(mut self, color: Color) -> Self {
        self.ink = Some(color);
        self
    }
}

/// 一块的底：纯色或双色渐变，可以加边框和圆角。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Backdrop {
    pub color: Color,
    /// 渐变的另一头。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Color>,
    /// 渐变从左往右，默认从上往下。
    #[serde(default, skip_serializing_if = "is_default")]
    pub across: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<Radius>,
}

impl Backdrop {
    pub const fn new(color: Color) -> Self {
        Self { color, to: None, across: false, border: None, radius: None }
    }

    pub const fn fading(mut self, to: Color) -> Self {
        self.to = Some(to);
        self
    }

    pub const fn across(mut self) -> Self {
        self.across = true;
        self
    }

    pub const fn border(mut self, color: Color) -> Self {
        self.border = Some(color);
        self
    }

    pub const fn radius(mut self, radius: Radius) -> Self {
        self.radius = Some(radius);
        self
    }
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
    /// 这一行放进面板的底栏，见 [`Stack::foot`]。
    #[serde(default, skip_serializing_if = "is_default")]
    pub foot: bool,
    /// 里面的整套配色。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colors: Option<Box<Colors>>,
    /// 自己的底，填了就不看 `fill`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop: Option<Box<Backdrop>>,
    /// 怎么进场、离场。列表的行里不动。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<Box<Motion>>,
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

    /// 里面换一套配色。整页都换就写在最外面那一层。
    pub fn colors(mut self, colors: Colors) -> Self {
        self.colors = Some(Box::new(colors));
        self
    }

    /// 铺自己的底，里面留出边距，字按它调深浅。
    pub fn backdrop(mut self, backdrop: Backdrop) -> Self {
        self.backdrop = Some(Box::new(backdrop));
        self.padded = true;
        self
    }

    /// 怎么进场、离场，例如 `Motion::enter(Pose::hidden().shifted(0.0, 12.0))`。
    pub fn motion(mut self, motion: Motion) -> Self {
        self.motion = Some(Box::new(motion));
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

    /// 这一行放进面板最底下那条栏的左边，和锁、设置按钮并排。写在岛上的页最外层 `column` 的直接子项上，只认最后一个。
    ///
    /// 放不下时，字、时间、图标和标签从后往前收起，按钮和菜单排在它们后面，一直留着。页放在侧边翼里，或浮屿旧到不认识它时，照旧画在原来的位置。
    pub fn foot(mut self) -> Self {
        self.foot = true;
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
