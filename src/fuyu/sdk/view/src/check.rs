use std::collections::BTreeSet;

use crate::{Button, Columns, Control, Field, List, Menu, MenuGroup, Node, Opt, Playhead, Row, Selection, Table, TimedLine, Timeline};

/// 一棵树最多多少个节点。列表里直接带的行也算。
pub const NODE_LIMIT: usize = 500;
/// 一棵树写成 JSON 最多多少字节。
pub const BYTE_LIMIT: usize = 256 * 1024;
pub const DEPTH_LIMIT: usize = 12;
/// 一个列表最多多少行。
pub const LIST_LIMIT: u32 = 100_000;
/// 一张表格最多多少行。
pub const TABLE_LIMIT: usize = 1_000;
/// 一次最多要多少行。
pub const ROWS_PER_ASK: u32 = 60;
/// 一个菜单最多多少项，子页里的也算。
pub const MENU_LIMIT: usize = 100;

const FORM_ITEMS: usize = 100;
/// 瀑布流最多多少格。
pub const WATERFALL_LIMIT: usize = 5_000;
const GRID_COLUMNS: u32 = 32;
const CHART_SERIES: usize = 32;
const CHART_POINTS: usize = 16_384;
const CHART_CELLS: usize = 32_768;
const LAST_MILLIS: u64 = (1 << 53) - 1;

/// 树为什么不能画。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Broken {
    TooManyNodes,
    TooDeep,
    TooManyRows,
    /// 两个列表或输入框用了同一个 id，或一组选项、行、标签里有两个一样的。
    DuplicateId(String),
    /// 列表的行里又放了列表。
    NestedList,
    /// 能点的东西没有读屏名字。
    Unnamed(&'static str),
    TooManyItems,
    TooManyFormItems,
    InvalidColumns,
    InvalidWaterfall,
    ChartTooLarge,
    InvalidTime,
    InvalidCanvas,
    InvalidChat,
    InvalidSprite,
    InvalidImage,
    /// 列表的行里放了提示条。
    ToastInRow,
    TooManyLines,
    /// 这种节点不能放在那里：第一个是节点，第二个是那个地方。
    Misplaced(&'static str, &'static str),
}

impl std::fmt::Display for Broken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Broken::TooManyNodes => write!(f, "界面超过 {NODE_LIMIT} 个节点"),
            Broken::TooDeep => write!(f, "界面超过 {DEPTH_LIMIT} 层"),
            Broken::TooManyRows => write!(f, "列表超过 {LIST_LIMIT} 行"),
            Broken::DuplicateId(id) => write!(f, "同一处有两个一样的 id：{id}"),
            Broken::NestedList => write!(f, "列表的行里不能再放列表"),
            Broken::Unnamed(kind) => write!(f, "能点的{kind}没有读屏名字"),
            Broken::TooManyItems => write!(f, "菜单超过 {MENU_LIMIT} 项"),
            Broken::TooManyFormItems => write!(f, "表单小列表超过 {FORM_ITEMS} 项"),
            Broken::InvalidColumns => write!(f, "宫格须设置 1 到 {GRID_COLUMNS} 列，或指定有限的正列宽"),
            Broken::InvalidWaterfall => write!(f, "瀑布流最多 {WATERFALL_LIMIT} 格，不能分组"),
            Broken::ChartTooLarge => write!(f, "图表最多 {CHART_SERIES} 组，每组最多 {CHART_POINTS} 点，组数乘最长点数不能超过 {CHART_CELLS}"),
            Broken::InvalidImage => write!(f, "图片网址或二维码内容不合要求"),
            Broken::InvalidSprite => write!(f, "雪碧图的图集、格子或动作帧不合要求"),
            Broken::InvalidChat => write!(f, "对话的轮次、内容块或追加片段不合要求"),
            Broken::InvalidCanvas => write!(f, "画布尺寸、绘图指令或裁剪范围不合要求"),
            Broken::InvalidTime => write!(f, "走字时刻超过 {LAST_MILLIS} 毫秒"),
            Broken::ToastInRow => write!(f, "列表的行里不能放提示条"),
            Broken::TooManyLines => write!(f, "表格超过 {TABLE_LIMIT} 行"),
            Broken::Misplaced(kind, place) => write!(f, "{place}里不能放{kind}"),
        }
    }
}

impl std::error::Error for Broken {}

fn menu(menu: &Menu) -> Result<(), Broken> {
    if blank(&menu.name) || blank(&menu.label) {
        return Err(Broken::Unnamed("菜单"));
    }
    items(&menu.groups, 1, &mut BTreeSet::new())
}

fn blank(text: &str) -> bool {
    !text.is_empty() && text.trim().is_empty()
}

fn named_options(items: &[Opt]) -> Result<(), Broken> {
    if items.iter().any(|item| item.label.trim().is_empty()) { Err(Broken::Unnamed("选项")) } else { Ok(()) }
}

fn items<'a>(groups: &'a [MenuGroup], depth: usize, seen: &mut BTreeSet<&'a str>) -> Result<(), Broken> {
    if depth > DEPTH_LIMIT {
        return Err(Broken::TooDeep);
    }
    for item in groups.iter().flat_map(|group| &group.items) {
        if item.label.trim().is_empty() {
            return Err(Broken::Unnamed("菜单项"));
        }
        if !seen.insert(&item.id) {
            return Err(Broken::DuplicateId(item.id.clone()));
        }
        if seen.len() > MENU_LIMIT {
            return Err(Broken::TooManyItems);
        }
        items(&item.inside, depth + 1, seen)?;
    }
    Ok(())
}

const ROW: &str = "列表的行";
const CELL: &str = "表格的格子";
const PREVIEW: &str = "预览";

fn stateful(node: &Node) -> Option<&'static str> {
    Some(match node {
        Node::Input(_) | Node::Textarea(_) => "输入框",
        Node::Form(_) => "表单",
        Node::List(_) => "列表",
        Node::Table(_) => "表格",
        Node::Chat(_) => "对话",
        Node::Timeline(_) => "时间线",
        Node::Viewer(_) => "看图框",
        Node::Popover(_) => "弹层",
        Node::Toast(_) => "提示条",
        Node::Preview(_) => "预览",
        _ => return None,
    })
}

struct Walk {
    inside: Option<&'static str>,
    nodes: usize,
    ids: BTreeSet<String>,
    toasts: BTreeSet<String>,
}

/// 检查一棵树能不能画。字节上限另在收到 JSON 时查。
pub fn check(root: &Node) -> Result<(), Broken> {
    Walk { inside: None, nodes: 0, ids: BTreeSet::new(), toasts: BTreeSet::new() }.node(root, 1, false)
}

/// 检查按范围要回来的行。
pub fn check_rows(rows: &[Row]) -> Result<(), Broken> {
    if rows.len() > ROWS_PER_ASK as usize {
        return Err(Broken::TooManyRows);
    }
    let mut walk = Walk { inside: None, nodes: 0, ids: BTreeSet::new(), toasts: BTreeSet::new() };
    unique(rows.iter().map(|row| row.id.as_str()))?;
    rows.iter().try_for_each(|row| walk.row(row, 1, false))
}

impl Row {
    /// 收到分页时，按所在列表能否选中行补查读屏名字。
    pub fn check_title(&self, selectable: bool) -> Result<(), Broken> {
        if (selectable || !self.on.is_empty() || !self.on_double.is_empty() || !self.children.is_empty()) && self.title.iter().all(|span| span.text.trim().is_empty()) {
            return Err(Broken::Unnamed("行"));
        }
        Ok(())
    }
}

impl TimedLine {
    /// 页面和收起条上的走字都要能用浮点数精确表示每一毫秒。
    pub fn check_time(&self) -> Result<(), Broken> {
        if self.from > LAST_MILLIS || self.until.is_some_and(|end| end > LAST_MILLIS)
            || self.words.iter().any(|word| word.from > LAST_MILLIS || word.until > LAST_MILLIS)
        {
            return Err(Broken::InvalidTime);
        }
        Ok(())
    }
}

impl Playhead {
    /// 检查播放位置和开始计时的时刻。
    pub fn check_time(&self) -> Result<(), Broken> {
        match self {
            Self::At(millis) if *millis > LAST_MILLIS => Err(Broken::InvalidTime),
            Self::Walking { millis, at, .. } if *millis > LAST_MILLIS || *at > LAST_MILLIS => Err(Broken::InvalidTime),
            _ => Ok(()),
        }
    }
}

fn unique<'a>(ids: impl IntoIterator<Item = &'a str>) -> Result<(), Broken> {
    let mut seen = BTreeSet::new();
    ids.into_iter().try_for_each(|id| if seen.insert(id) { Ok(()) } else { Err(Broken::DuplicateId(id.to_owned())) })
}

impl Walk {
    fn id(&mut self, id: &str) -> Result<(), Broken> {
        if self.ids.insert(id.to_owned()) { Ok(()) } else { Err(Broken::DuplicateId(id.to_owned())) }
    }

    fn all(&mut self, nodes: &[Node], depth: usize, in_row: bool) -> Result<(), Broken> {
        nodes.iter().try_for_each(|node| self.node(node, depth, in_row))
    }

    fn maybe(&mut self, node: Option<&Node>, depth: usize, in_row: bool) -> Result<(), Broken> {
        node.map_or(Ok(()), |node| self.node(node, depth, in_row))
    }

    fn button(&mut self, button: &Button) -> Result<(), Broken> {
        let name = if button.name.is_empty() { &button.label } else { &button.name };
        if name.trim().is_empty() || blank(&button.confirm) { Err(Broken::Unnamed("按钮")) } else { Ok(()) }
    }

    fn field(&mut self, field: &Field) -> Result<(), Broken> {
        self.count()?;
        if field.title.trim().is_empty() {
            return Err(Broken::Unnamed("表单行"));
        }
        match &field.control {
            Control::List { items, .. } => {
                let reset = field.default.as_ref().and_then(|value| value.as_array()).map_or(0, Vec::len);
                let count = items.len().max(reset);
                if count > FORM_ITEMS {
                    return Err(Broken::TooManyFormItems);
                }
                (0..count).try_for_each(|_| self.count())
            }
            Control::Button { label, .. } if label.trim().is_empty() => Err(Broken::Unnamed("表单按钮")),
            Control::Choice { options: items, .. } | Control::Multi { options: items, .. }
            | Control::Select { options: items, .. } | Control::Switches { options: items, .. } => named_options(items),
            _ => Ok(()),
        }
    }

    fn row(&mut self, row: &Row, depth: usize, selectable: bool) -> Result<(), Broken> {
        self.count()?;
        row.check_title(selectable)?;
        self.maybe(row.lead.as_deref(), depth + 1, true)?;
        self.all(&row.meta, depth + 1, true)?;
        self.maybe(row.extra.as_deref(), depth + 1, true)?;
        self.all(&row.trail, depth + 1, true)?;
        self.all(&row.below, depth + 1, true)?;
        row.buttons.iter().try_for_each(|button| self.button(button))?;
        row.menu.as_deref().map_or(Ok(()), menu)?;
        self.all(&row.children, depth + 1, true)
    }

    fn list(&mut self, list: &List, depth: usize, in_row: bool) -> Result<(), Broken> {
        if in_row {
            return Err(Broken::NestedList);
        }
        self.id(&list.id)?;
        if list.total > LIST_LIMIT {
            return Err(Broken::TooManyRows);
        }
        if list.ratios.len() > WATERFALL_LIMIT
            || list.cells.is_some_and(|cells| cells.look == crate::Look::Waterfall) && (list.total as usize > WATERFALL_LIMIT || !list.groups.is_empty())
        {
            return Err(Broken::InvalidWaterfall);
        }
        if let Some(cells) = list.cells {
            match cells.columns {
                Columns::Count(count) if !(1..=GRID_COLUMNS).contains(&count) => return Err(Broken::InvalidColumns),
                Columns::Least(width) if !width.is_finite() || width <= 0.0 => return Err(Broken::InvalidColumns),
                _ => {}
            }
        }
        if list.groups.iter().any(|group| group.title.trim().is_empty()) {
            return Err(Broken::Unnamed("列表分组"));
        }
        unique(list.rows.iter().map(|row| row.id.as_str()))?;
        unique(list.groups.iter().map(|group| group.id.as_str()))?;
        list.rows.iter().try_for_each(|row| self.row(row, depth + 1, list.selection != Selection::None))?;
        self.maybe(list.empty.as_deref(), depth + 1, false)
    }

    fn within(&mut self, place: &'static str, node: &Node, depth: usize) -> Result<(), Broken> {
        let before = self.inside.replace(place);
        let made = self.node(node, depth, false);
        self.inside = before;
        made
    }

    fn table(&mut self, table: &Table, depth: usize, in_row: bool) -> Result<(), Broken> {
        if in_row {
            return Err(Broken::Misplaced("表格", ROW));
        }
        self.id(&table.id)?;
        if table.rows.len() > TABLE_LIMIT {
            return Err(Broken::TooManyLines);
        }
        if table.columns.iter().any(|column| column.title.trim().is_empty()) {
            return Err(Broken::Unnamed("表格列"));
        }
        for row in &table.rows {
            if (!table.on_pick.is_empty() || !row.on.is_empty()) && row.cells.first().is_none_or(|cell| cell.text.trim().is_empty()) {
                return Err(Broken::Unnamed("表格行"));
            }
        }
        unique(table.columns.iter().map(|column| column.id.as_str()))?;
        unique(table.rows.iter().map(|row| row.id.as_str()))?;
        let cells = table.rows.iter().flat_map(|row| &row.cells).chain(&table.totals);
        for node in cells.filter_map(|cell| cell.node.as_deref()) {
            self.within(CELL, node, depth + 1)?;
        }
        self.maybe(table.empty.as_deref(), depth + 1, false)
    }

    fn timeline(&mut self, timeline: &Timeline, depth: usize, in_row: bool) -> Result<(), Broken> {
        if in_row {
            return Err(Broken::Misplaced("时间线", ROW));
        }
        self.id(&timeline.id)?;
        unique(timeline.moments.iter().map(|moment| moment.id.as_str()))?;
        for moment in &timeline.moments {
            self.count()?;
            if (!moment.on.is_empty() || !moment.inside.is_empty()) && moment.title.iter().all(|span| span.text.trim().is_empty()) {
                return Err(Broken::Unnamed("时刻"));
            }
            self.all(&moment.meta, depth + 1, true)?;
            moment.buttons.iter().try_for_each(|button| self.button(button))?;
            self.all(&moment.inside, depth + 1, true)?;
        }
        self.maybe(timeline.empty.as_deref(), depth + 1, false)
    }

    fn count(&mut self) -> Result<(), Broken> {
        self.nodes += 1;
        if self.nodes > NODE_LIMIT { Err(Broken::TooManyNodes) } else { Ok(()) }
    }

    fn node(&mut self, node: &Node, depth: usize, in_row: bool) -> Result<(), Broken> {
        if depth > DEPTH_LIMIT {
            return Err(Broken::TooDeep);
        }
        self.count()?;
        if let Some(place) = self.inside
            && let Some(kind) = stateful(node)
        {
            return Err(Broken::Misplaced(kind, place));
        }
        match node {
            Node::Stack(stack) => {
                if (!stack.on.is_empty() && stack.name.trim().is_empty()) || (stack.open.is_some() && stack.title.trim().is_empty()) {
                    return Err(Broken::Unnamed("区块"));
                }
                self.all(&stack.children, depth + 1, in_row)
            }
            Node::Button(button) => self.button(button),
            Node::Empty(empty) => empty.action.as_deref().map_or(Ok(()), |button| self.button(button)),
            Node::Toggle(toggle) if toggle.label.trim().is_empty() => Err(Broken::Unnamed("开关")),
            Node::Choice(choice) if choice.name.trim().is_empty() => Err(Broken::Unnamed("选项组")),
            Node::Select(select) if select.name.trim().is_empty() => Err(Broken::Unnamed("下拉")),
            Node::Choice(choice) => {
                named_options(&choice.options)?;
                unique(choice.options.iter().map(|option| option.id.as_str()))
            }
            Node::Select(select) => {
                named_options(&select.options)?;
                unique(select.options.iter().map(|option| option.id.as_str()))
            }
            Node::Tabs(tabs) if blank(&tabs.name) || tabs.items.iter().any(|tab| tab.label.trim().is_empty()) => Err(Broken::Unnamed("标签页")),
            Node::Tabs(tabs) => unique(tabs.items.iter().map(|tab| tab.id.as_str())),
            Node::Slider(slider) if slider.name.trim().is_empty() => Err(Broken::Unnamed("滑条")),
            Node::Textarea(area) => {
                if area.name.trim().is_empty() {
                    return Err(Broken::Unnamed("输入框"));
                }
                self.id(&area.key)
            }
            Node::Viewer(viewer) if viewer.name.trim().is_empty() => Err(Broken::Unnamed("看图框")),
            Node::Input(input) => {
                if input.name.trim().is_empty() {
                    return Err(Broken::Unnamed("输入框"));
                }
                self.id(&input.key)?;
                self.maybe(input.before.as_deref(), depth + 1, in_row)?;
                self.maybe(input.after.as_deref(), depth + 1, in_row)
            }
            Node::Form(form) => {
                let fields = || form.sections.iter().flat_map(|section| &section.rows);
                fields().try_for_each(|field| self.field(field))?;
                unique(fields().map(|field| field.key.as_str()))
            }
            Node::List(list) => self.list(list, depth, in_row),
            Node::Image(image) => image.check(),
            Node::Menu(made) => menu(made),
            Node::Popover(popover) => {
                if popover.name.trim().is_empty() {
                    return Err(Broken::Unnamed("弹层"));
                }
                self.node(&popover.trigger, depth + 1, in_row)?;
                self.node(&popover.content, depth + 1, in_row)
            }
            Node::Toast(_) if in_row => Err(Broken::ToastInRow),
            Node::Toast(toast) if toast.text.trim().is_empty() || blank(&toast.label) => Err(Broken::Unnamed("提示条")),
            Node::Toast(toast) => {
                if self.toasts.insert(toast.id.clone()) { Ok(()) } else { Err(Broken::DuplicateId(toast.id.clone())) }
            }
            Node::Table(table) => self.table(table, depth, in_row),
            Node::Timeline(timeline) => self.timeline(timeline, depth, in_row),
            Node::Calendar(calendar) if calendar.name.trim().is_empty() => Err(Broken::Unnamed("月历")),
            Node::Chat(_) if in_row => Err(Broken::Misplaced("对话", ROW)),
            Node::Chat(chat) => {
                chat.check()?;
                self.id(&chat.id)
            }
            Node::Sprite(sprite) => sprite.check(),
            Node::Canvas(board) => board.check(),
            Node::Chart(chart) if chart.name.trim().is_empty() => Err(Broken::Unnamed("图表")),
            Node::Chart(chart) => {
                let groups = chart.series.len();
                let longest = chart.series.iter().map(|one| one.values.len()).max().unwrap_or(0);
                if groups > CHART_SERIES || longest > CHART_POINTS || groups.saturating_mul(longest) > CHART_CELLS {
                    return Err(Broken::ChartTooLarge);
                }
                Ok(())
            }
            Node::TimedText(timed) if timed.name.trim().is_empty() => Err(Broken::Unnamed("走字")),
            Node::TimedText(timed) => {
                timed.playhead.check_time()?;
                timed.lines.iter().try_for_each(TimedLine::check_time)
            }
            Node::Preview(preview) if preview.name.trim().is_empty() => Err(Broken::Unnamed("预览")),
            Node::Preview(preview) => self.within(PREVIEW, &preview.content, depth + 1),
            _ => Ok(()),
        }
    }
}
