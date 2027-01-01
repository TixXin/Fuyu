use serde::{Deserialize, Serialize};

use crate::Node;
use crate::base::{Action, Size, Tone, is_default};
use crate::button::Button;
use crate::menu::Menu;
use crate::text::Span;

/// 列表的一行：左边一块，中间最多三行，右边一排，鼠标移上去才出现的按钮，展开后的子块。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Row {
    /// 在这个列表里固定不变的编号。主程序按它认行，点击时带回来。
    pub id: String,
    /// 勾选框、状态灯、图标或缩略图。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead: Option<Box<Node>>,
    pub title: Vec<Span>,
    /// 第二行：几个小标和时间。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub meta: Vec<Node>,
    /// 第三行：任意一块。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<Box<Node>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trail: Vec<Node>,
    /// 右边第二行，在 `trail` 下面，小字。宫格里不画。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub below: Vec<Node>,
    /// 画成一张卡：自己的底和边，和上下的行隔开。边的颜色照语气，[`Tone::Plain`] 是普通的线。
    /// [`Tone::Dim`] 只在液态玻璃材质下画。液态玻璃下的卡是玻璃的。宫格里不画。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<Tone>,
    /// 鼠标移上来时 `trail` 留下前几样，其余的让位给 `buttons` 和「更多」。空着时按钮盖在右边。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keeps: Option<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<Button>,
    /// 点整行。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on: Action,
    /// 双击整行，格子一样。第一下照单击处理，第二下只发这个，单击做的事不会再做一遍。
    /// 行上没有 [`on`](Row::on) 时，回车也发它。带 Ctrl、Shift 的点击不算双击。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_double: Action,
    /// 右键、Shift+F10 和行上的「更多」打开的菜单。
    /// 点一项交回它的 `on`：`cx.row()` 是第一行，`cx.value::<Vec<String>>()` 是说的那几行。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub menu: Option<Box<Menu>>,
    /// 展开后放的东西；空着就不能展开。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Node>,
    /// 把这一行往别的程序里拖时带走的文件，完整路径；相对路径和磁盘上没有的不带。
    /// 多选时拖一行选中的，各选中行的文件一起带走。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
}

impl Row {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Row {
    with_id => id: String,
    with_lead => lead: Option<Box<Node>>,
    with_title => title: Vec<Span>,
    with_buttons => buttons: Vec<Button>,
    with_children => children: Vec<Node>,
});

pub fn row_item(id: impl Into<String>, title: impl Into<String>) -> Row {
    Row { id: id.into(), title: vec![Span::new(title)], ..Row::default() }
}

impl Row {
    pub fn lead(mut self, node: impl Into<Node>) -> Self {
        self.lead = Some(Box::new(node.into()));
        self
    }

    pub fn meta(mut self, node: impl Into<Node>) -> Self {
        self.meta.push(node.into());
        self
    }

    pub fn extra(mut self, node: impl Into<Node>) -> Self {
        self.extra = Some(Box::new(node.into()));
        self
    }

    pub fn trail(mut self, node: impl Into<Node>) -> Self {
        self.trail.push(node.into());
        self
    }

    /// 右边第二行，见 [`Row::below`](Row#structfield.below)。
    pub fn below(mut self, node: impl Into<Node>) -> Self {
        self.below.push(node.into());
        self
    }

    /// 画成一张卡，见 [`Row::card`](Row#structfield.card)。
    pub fn card(mut self, tone: Tone) -> Self {
        self.card = Some(tone);
        self
    }

    /// 移上来时右边留几样，见 [`Row::keeps`](Row#structfield.keeps)。
    pub fn keeps(mut self, count: u8) -> Self {
        self.keeps = Some(count);
        self
    }

    pub fn button(mut self, button: Button) -> Self {
        self.buttons.push(button);
        self
    }

    pub fn on<T: Serialize>(mut self, act: T) -> Self {
        self.on = Action::of(&act);
        self
    }

    /// 双击整行时做的事，见 [`Row::on_double`](Row#structfield.on_double)。
    pub fn on_double<T: Serialize>(mut self, act: T) -> Self {
        self.on_double = Action::of(&act);
        self
    }

    pub fn menu(mut self, menu: Menu) -> Self {
        self.menu = Some(Box::new(menu));
        self
    }

    pub fn files(mut self, files: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.files = files.into_iter().map(Into::into).collect();
        self
    }
}

/// 一组行。组头和折叠归主程序：它照 `count` 算出每组占哪几行。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Group {
    pub id: String,
    pub title: String,
    pub count: u32,
    #[serde(default, skip_serializing_if = "is_default")]
    pub collapsed: bool,
    /// 组头数字那个位置改放的字。不填放 `count`，空字符串什么都不放。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge: Option<String>,
}

impl Group {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Group {
    with_id => id: String,
    with_title => title: String,
    with_count => count: u32,
    with_collapsed => collapsed: bool,
    with_badge => badge: Option<String>,
});

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Selection {
    #[default]
    None,
    Single,
    Multi,
    #[serde(other)]
    Unknown,
}

/// 格子一排放几个。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Columns {
    /// 定死几列。
    Count(u32),
    /// 按宽度算，每列至少这么宽。
    Least(f32),
    #[serde(untagged)]
    Unknown(#[serde(deserialize_with = "crate::unknown")] ()),
}

impl Default for Columns {
    fn default() -> Self {
        Self::Least(140.0)
    }
}

/// 格子的样子。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Look {
    /// 图片格子：`lead` 放在上面撑满。
    #[default]
    Picture,
    /// 图标、按键：居中的小卡片。
    Tile,
    /// 瀑布流：同样宽，高度照 [`List::ratios`]，`lead` 铺满整格。
    Waterfall,
    #[serde(other)]
    Unknown,
}

/// 把列表画成一格一格。
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Cells {
    #[serde(default, skip_serializing_if = "is_default")]
    pub columns: Columns,
    #[serde(default, skip_serializing_if = "is_default")]
    pub look: Look,
    #[serde(default, skip_serializing_if = "is_default")]
    pub gap: Size,
}

impl Cells {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Cells { with_columns => columns: Columns });

/// 拖到了哪一组的哪里，[`List::crosses`] 带回来的值。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Moved {
    pub group: String,
    /// 现在排在它前面那一行的编号，排到组尾是 `None`。
    pub before: Option<String>,
}

impl Moved {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Moved { with_group => group: String, with_before => before: Option<String> });

/// 列表。短的直接把行放进 `rows`；长的只报 `total`，主程序按范围要行。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct List {
    /// 同一棵树里唯一。要行的时候用它指明是哪个列表。
    pub id: String,
    /// 这个列表装的是什么，读屏用。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// 不含组头的总行数。
    pub total: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<Row>,
    /// 分组时各组按顺序排，`count` 加起来等于 `total`。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<Group>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub selection: Selection,
    /// 能不能在组里拖动排序。
    #[serde(default, skip_serializing_if = "is_default")]
    pub sorts: bool,
    /// 按 1–9 直接按行：填 1 对应的是从头数第几行（从 0 起），前面有固定的行要跳过时填大于 0 的数。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digits: Option<u32>,
    /// 选中变了：带回来的值是选中的行编号数组。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_pick: Action,
    /// 拖动放下：带回来的行是拖的那一行，值是现在排在它前面那一行的编号，排到组尾是 `null`。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_sort: Action,
    /// 能不能就地改一行的名字（F2，或菜单里带 `renames` 的项）。
    #[serde(default, skip_serializing_if = "is_default")]
    pub renames: bool,
    /// 改完名：带回来的行是那一行，值是新名字。插件改好状态再画出来。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_rename: Action,
    /// 能不能按住空格看一行。
    #[serde(default, skip_serializing_if = "is_default")]
    pub peeks: bool,
    /// 按住和松开空格：带回来的行是那一行，值是 `true`（开始看）或 `false`（看完了）。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_peek: Action,
    /// 能不能拖到别的组。开着时 `on_sort` 带回来的值是 [`Moved`]。
    #[serde(default, skip_serializing_if = "is_default")]
    pub crosses: bool,
    /// 能不能把别的程序里的文件拖进来。
    #[serde(default, skip_serializing_if = "is_default")]
    pub takes: bool,
    /// 拖入文件时带列表编号和完整路径数组。能确认落在哪一行或哪一格时，另带该行的固定编号。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_files: Action,
    /// 带 [`Row::files`] 的行拖到了别的程序里：值是这些行 id 的数组。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_dragged: Action,
    /// 填了就画成一格一格。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cells: Option<Cells>,
    /// 瀑布流里每格的宽除以高，从第 0 行数，缺的当正方形。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ratios: Vec<f32>,
    /// `total` 是 0 时显示什么。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empty: Option<Box<Node>>,
    /// 同一棵树里一个 [`Input`](crate::Input) 的 `key`：光标留在那个框里，方向键、翻页键、回车归这个列表。
    /// 框要用 [`SendWhen::Every`](crate::SendWhen)。画成宫格时不起作用。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keys_from: Option<String>,
}

impl List {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(List {
    with_id => id: String,
    with_total => total: u32,
    with_rows => rows: Vec<Row>,
    with_groups => groups: Vec<Group>,
    with_on_pick => on_pick: Action,
    with_on_sort => on_sort: Action,
    with_on_rename => on_rename: Action,
    with_on_peek => on_peek: Action,
    with_on_files => on_files: Action,
    with_cells => cells: Option<Cells>,
});

/// 长列表：只报总数。
pub fn list(id: impl Into<String>, total: u32) -> List {
    List { id: id.into(), total, ..List::default() }
}

impl List {
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// 短列表：行直接带上，总数照行数算。
    pub fn of(id: impl Into<String>, rows: impl IntoIterator<Item = Row>) -> Self {
        let rows: Vec<Row> = rows.into_iter().collect();
        Self { id: id.into(), total: u32::try_from(rows.len()).unwrap_or(u32::MAX), rows, ..Self::default() }
    }

    pub fn group(mut self, id: impl Into<String>, title: impl Into<String>, count: u32) -> Self {
        self.groups.push(Group { id: id.into(), title: title.into(), count, collapsed: false, badge: None });
        self
    }

    /// 换掉一组组头上的数字，要写在那一组的 [`List::group`] 后面。
    pub fn group_badge(mut self, id: &str, text: impl Into<String>) -> Self {
        if let Some(group) = self.groups.iter_mut().find(|group| group.id == id) {
            group.badge = Some(text.into());
        }
        self
    }

    pub fn selection<T: Serialize>(mut self, selection: Selection, on_pick: T) -> Self {
        self.selection = selection;
        self.on_pick = Action::of(&on_pick);
        self
    }

    pub fn sorts<T: Serialize>(mut self, on_sort: T) -> Self {
        self.sorts = true;
        self.on_sort = Action::of(&on_sort);
        self
    }

    /// 能拖动排序，也能拖到别的组。放下时 `cx.value()` 是 [`Moved`]。
    pub fn crosses<T: Serialize>(mut self, on_sort: T) -> Self {
        self.crosses = true;
        self.sorts(on_sort)
    }

    /// 让列表或宫格收文件。`cx.list()` 是列表编号，`cx.row()` 是目标行编号。
    /// 落在空白处或无法确认目标时，行号是 `None`。不要用选中项补行号。
    /// `cx.value::<Vec<String>>()` 按原顺序给出完整路径，保留重复项。
    pub fn takes<T: Serialize>(mut self, on_files: T) -> Self {
        self.takes = true;
        self.on_files = Action::of(&on_files);
        self
    }

    /// 带 [`Row::files`] 的行拖到别的程序里放下以后叫一次，`cx.value::<Vec<String>>()` 是这些行的 id。
    /// 按 Esc 取消、放回浮屿自己的窗口、或者系统说不准放没放成，都不叫。
    pub fn on_dragged<T: Serialize>(mut self, act: T) -> Self {
        self.on_dragged = Action::of(&act);
        self
    }

    /// 画成一格一格。行还是 [`Row`]，不能就地改名，也不能展开。
    pub fn grid(mut self, columns: Columns) -> Self {
        self.cells.get_or_insert_default().columns = columns;
        self
    }

    /// 格子的样子，写了就画成一格一格。
    pub fn look(mut self, look: Look) -> Self {
        self.cells.get_or_insert_default().look = look;
        self
    }

    /// 画成瀑布流，`ratios` 是每一行图片的宽除以高，要一次给齐。
    ///
    /// 最多 5000 格，不能分组，也不能拖动排序。标题不画出来，只给读屏。老主程序画成普通宫格。
    pub fn waterfall(mut self, columns: Columns, ratios: impl IntoIterator<Item = f32>) -> Self {
        self.ratios = ratios.into_iter().collect();
        self.grid(columns).look(Look::Waterfall)
    }

    /// 格子之间的间距。
    pub fn gap(mut self, gap: Size) -> Self {
        self.cells.get_or_insert_default().gap = gap;
        self
    }

    pub fn renames<T: Serialize>(mut self, on_rename: T) -> Self {
        self.renames = true;
        self.on_rename = Action::of(&on_rename);
        self
    }

    pub fn peeks<T: Serialize>(mut self, on_peek: T) -> Self {
        self.peeks = true;
        self.on_peek = Action::of(&on_peek);
        self
    }

    pub fn digits(mut self, first: u32) -> Self {
        self.digits = Some(first);
        self
    }

    pub fn empty(mut self, node: impl Into<Node>) -> Self {
        self.empty = Some(Box::new(node.into()));
        self
    }

    pub fn keys_from(mut self, key: impl Into<String>) -> Self {
        self.keys_from = Some(key.into());
        self
    }
}

/// 按范围要行的回答：从第 `from` 行起的几行。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Rows {
    pub from: u32,
    pub rows: Vec<Row>,
}

impl Rows {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Rows { with_from => from: u32, with_rows => rows: Vec<Row> });
