use serde::{Deserialize, Serialize};

use crate::Node;
use crate::base::{Action, Tone, is_default};

/// 表格里一列的字靠哪边。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum ColumnSide {
    #[default]
    Start,
    Center,
    /// 数字列常用。
    End,
    #[serde(other)]
    Unknown,
}

/// 列宽：定死，或按比例分剩下的。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum ColumnWidth {
    Fixed(f32),
    Share(f32),
    #[serde(untagged)]
    Unknown(#[serde(deserialize_with = "crate::unknown")] ()),
}

impl Default for ColumnWidth {
    fn default() -> Self {
        Self::Share(1.0)
    }
}

/// 表格的一列。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TableColumn {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub side: ColumnSide,
    #[serde(default, skip_serializing_if = "is_default")]
    pub width: ColumnWidth,
    /// 最窄多少，0 是用默认的 72。
    #[serde(default, skip_serializing_if = "is_default")]
    pub least: u32,
    /// 点表头能排序。
    #[serde(default, skip_serializing_if = "is_default")]
    pub sorts: bool,
    /// 用户拖出来的宽度。要记住就从 [`Table::on_width`] 存下来，下次填在这里。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wide: Option<f32>,
}

impl TableColumn {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(TableColumn {
    with_id => id: String,
    with_title => title: String,
    with_side => side: ColumnSide,
    with_width => width: ColumnWidth,
});

pub fn table_column(id: impl Into<String>, title: impl Into<String>) -> TableColumn {
    TableColumn { id: id.into(), title: title.into(), ..TableColumn::default() }
}

impl TableColumn {
    /// 字靠右。
    pub fn end(mut self) -> Self {
        self.side = ColumnSide::End;
        self
    }

    pub fn center(mut self) -> Self {
        self.side = ColumnSide::Center;
        self
    }

    pub fn fixed(mut self, width: f32) -> Self {
        self.width = ColumnWidth::Fixed(width);
        self
    }

    pub fn share(mut self, share: f32) -> Self {
        self.width = ColumnWidth::Share(share);
        self
    }

    pub fn least(mut self, least: u32) -> Self {
        self.least = least;
        self
    }

    pub fn sorts(mut self) -> Self {
        self.sorts = true;
        self
    }

    pub fn wide(mut self, wide: f32) -> Self {
        self.wide = Some(wide);
        self
    }
}

/// 表格的一格。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TableCell {
    /// 显示的字；这一格画节点时给读屏和按字排序用。
    #[serde(default, skip_serializing_if = "is_default")]
    pub text: String,
    /// 排序用的数。整列有数时第一次点从大到小排。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<f64>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub tone: Tone,
    /// 不画字，画这个节点。输入框、列表这类要记状态的放不了。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<Box<Node>>,
}

impl TableCell {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(TableCell { with_text => text: String });

pub fn table_cell(text: impl Into<String>) -> TableCell {
    TableCell { text: text.into(), ..TableCell::default() }
}

impl TableCell {
    /// 显示的字和排序用的数分开给。
    pub fn number(text: impl Into<String>, number: f64) -> Self {
        Self { number: Some(number), ..table_cell(text) }
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    pub fn node(mut self, node: impl Into<Node>) -> Self {
        self.node = Some(Box::new(node.into()));
        self
    }
}

impl From<&str> for TableCell {
    fn from(text: &str) -> Self {
        table_cell(text)
    }
}

impl From<String> for TableCell {
    fn from(text: String) -> Self {
        table_cell(text)
    }
}

/// 表格的一行。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TableRow {
    pub id: String,
    /// 和列一一对应，少了的空着。
    pub cells: Vec<TableCell>,
    /// 点整行。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on: Action,
}

impl TableRow {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(TableRow { with_id => id: String, with_cells => cells: Vec<TableCell> });

pub fn table_row<C: Into<TableCell>>(id: impl Into<String>, cells: impl IntoIterator<Item = C>) -> TableRow {
    TableRow { id: id.into(), cells: cells.into_iter().map(Into::into).collect(), on: Action::default() }
}

impl TableRow {
    pub fn on<T: Serialize>(mut self, act: T) -> Self {
        self.on = Action::of(&act);
        self
    }
}

/// 按哪一列排。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Sort {
    pub column: String,
    /// 从大到小。
    #[serde(default, skip_serializing_if = "is_default")]
    pub down: bool,
}

impl Sort {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Sort { with_column => column: String, with_down => down: bool });

/// 用户拖了一列的宽度。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Resized {
    pub column: String,
    /// 双击表头的边恢复原样时是 `None`。
    pub wide: Option<f32>,
}

impl Resized {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Resized { with_column => column: String, with_wide => wide: Option<f32> });

/// 表格：表头不动、点表头排序、拖表头的边改列宽。行整份给，最多 [`crate::TABLE_LIMIT`] 行。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Table {
    /// 同一棵树里唯一。
    pub id: String,
    /// 读屏名字。
    #[serde(default, skip_serializing_if = "is_default")]
    pub name: String,
    pub columns: Vec<TableColumn>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<TableRow>,
    /// 最底下的合计行。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub totals: Vec<TableCell>,
    /// 一开始按哪一列排。之后用户点了别的列，这里的值没变就照用户的。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort: Option<Sort>,
    /// 选了一行：带回来的值是只有这个行 id 的数组。填了行才能选中。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_pick: Action,
    /// 点表头换了排法：带回来的值是 [`Sort`]。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_sort: Action,
    /// 拖完列宽：带回来的值是 [`Resized`]。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_width: Action,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empty: Option<Box<Node>>,
}

impl Table {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Table {
    with_id => id: String,
    with_columns => columns: Vec<TableColumn>,
    with_on_pick => on_pick: Action,
});

pub fn table(id: impl Into<String>, columns: impl IntoIterator<Item = TableColumn>) -> Table {
    Table { id: id.into(), columns: columns.into_iter().collect(), ..Table::default() }
}

impl Table {
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    pub fn rows(mut self, rows: impl IntoIterator<Item = TableRow>) -> Self {
        self.rows = rows.into_iter().collect();
        self
    }

    pub fn totals<C: Into<TableCell>>(mut self, cells: impl IntoIterator<Item = C>) -> Self {
        self.totals = cells.into_iter().map(Into::into).collect();
        self
    }

    pub fn sort(mut self, column: impl Into<String>, down: bool) -> Self {
        self.sort = Some(Sort { column: column.into(), down });
        self
    }

    pub fn picks<T: Serialize>(mut self, on_pick: T) -> Self {
        self.on_pick = Action::of(&on_pick);
        self
    }

    pub fn on_sort<T: Serialize>(mut self, act: T) -> Self {
        self.on_sort = Action::of(&act);
        self
    }

    pub fn on_width<T: Serialize>(mut self, act: T) -> Self {
        self.on_width = Action::of(&act);
        self
    }

    pub fn empty(mut self, node: impl Into<Node>) -> Self {
        self.empty = Some(Box::new(node.into()));
        self
    }
}
