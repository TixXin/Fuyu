use fuyu_api::Surface;
use fuyu_view::{Calendar, Chart, List, Moved, Node, Resized, ROWS_PER_ASK, Sort, Table, TimedNow, TimedText};
use serde_json::{Value, json};

use super::Fake;
use crate::Plugin;

impl<P: Plugin> Fake<P> {
    fn table_at(&mut self, surface: &Surface, table: &str) -> Table {
        let tables = self.nodes(surface, |node| if let Node::Table(made) = node { Some((**made).clone()) } else { None });
        tables.into_iter().find(|one| one.id == table).unwrap_or_else(|| panic!("没有表格 {table}"))
    }

    fn calendar_at(&mut self, surface: &Surface, name: &str) -> Calendar {
        let calendars = self.nodes(surface, |node| if let Node::Calendar(made) = node { Some((**made).clone()) } else { None });
        calendars.into_iter().find(|one| one.name == name).unwrap_or_else(|| panic!("没有月历 {name}"))
    }

    fn chart_at(&mut self, surface: &Surface, name: &str) -> Chart {
        let charts = self.nodes(surface, |node| if let Node::Chart(made) = node { Some((**made).clone()) } else { None });
        charts.into_iter().find(|one| one.name == name).unwrap_or_else(|| panic!("没有图表 {name}"))
    }

    fn timed_at(&mut self, surface: &Surface, name: &str) -> TimedText {
        let timed = self.nodes(surface, |node| if let Node::TimedText(made) = node { Some((**made).clone()) } else { None });
        timed.into_iter().find(|one| one.name == name).unwrap_or_else(|| panic!("没有带时间的文字 {name}"))
    }

    fn taking(&mut self, surface: &Surface, list: &str) -> List {
        let made = self.list_at(surface, list);
        assert!(made.takes && !made.on_files.is_empty(), "列表 {list} 不收文件");
        made
    }

    /// 把文件拖到列表或宫格的空白处，只带列表编号和完整路径，不带行号。
    pub fn drop_files(&mut self, surface: &Surface, list: &str, paths: &[&str]) {
        let made = self.taking(surface, list);
        self.send_action(surface, made.on_files, Some(list), None, Some(json!(paths)));
    }

    /// 把文件拖到指定列表的一行或宫格的一格。路径原样传给插件。
    /// 只认这次画面自带的行，不请求分页。列表不收文件、行号为空或找不到目标时会 panic。
    pub fn drop_files_on(&mut self, surface: &Surface, list: &str, row: &str, paths: &[&str]) {
        let made = self.taking(surface, list);
        assert!(!row.is_empty(), "列表 {list} 的目标行号为空");
        let loaded = made.rows.iter().take(made.total as usize).any(|item| item.id == row);
        assert!(loaded, "列表 {list} 里没有已加载的行 {row}");
        self.send_action(surface, made.on_files, Some(list), Some(row), Some(json!(paths)));
    }

    /// 双击列表或宫格的一行：行上有 `on` 先发 `on`，再发 `on_double`，和主程序里一样。
    /// 长列表里没加载的行会按范围去要。行上没有 `on_double` 或找不到行时会 panic。
    pub fn double_tap(&mut self, surface: &Surface, row_id: &str) {
        let lists = self.nodes(surface, |node| if let Node::List(made) = node { Some((**made).clone()) } else { None });
        let mut hit = None;
        for list in lists {
            let mut row = list.rows.iter().find(|row| row.id == row_id).cloned();
            let mut from = 0;
            while row.is_none() && list.total as usize > list.rows.len() && from < list.total {
                let rows = self.rows(surface, &list.id, from, from + ROWS_PER_ASK);
                if rows.is_empty() {
                    break;
                }
                from += ROWS_PER_ASK;
                row = rows.into_iter().find(|row| row.id == row_id);
            }
            if let Some(row) = row {
                hit = Some((list.id, row));
                break;
            }
        }
        let (list, row) = hit.unwrap_or_else(|| panic!("没有行 {row_id}"));
        assert!(!row.on_double.is_empty(), "行 {row_id} 没有双击动作");
        if !row.on.is_empty() {
            self.send_action(surface, row.on, Some(&list), Some(row_id), None);
        }
        self.send_action(surface, row.on_double, Some(&list), Some(row_id), None);
    }

    /// 把一行拖到某一组里 `before` 这行前面，`None` 是拖到这一组末尾。没开 `crosses` 的列表只能在原来那组里挪。
    pub fn move_row(&mut self, surface: &Surface, list: &str, row: &str, group: &str, before: Option<&str>) {
        let made = self.list_at(surface, list);
        assert!(made.sorts && !made.on_sort.is_empty(), "列表 {list} 不能拖动排序");
        self.listed(surface, list, row);
        let value = if made.crosses {
            serde_json::to_value(Moved::new().with_group(group.to_owned()).with_before(before.map(str::to_owned))).expect("moved")
        } else {
            before.map_or(Value::Null, Value::from)
        };
        self.send_action(surface, made.on_sort, Some(list), Some(row), Some(value));
    }

    /// 在能选行的表格里选中一行。
    pub fn choose(&mut self, surface: &Surface, table: &str, row: &str) {
        let made = self.table_at(surface, table);
        assert!(!made.on_pick.is_empty(), "表格 {table} 不能选行");
        assert!(made.rows.iter().any(|one| one.id == row), "表格 {table} 里没有行 {row}");
        self.send_action(surface, made.on_pick, Some(table), None, Some(json!([row])));
    }

    /// 点表头，让表格按一列排。
    pub fn sort(&mut self, surface: &Surface, table: &str, column: &str, down: bool) {
        let made = self.table_at(surface, table);
        assert!(made.columns.iter().any(|one| one.id == column && one.sorts), "表格 {table} 的 {column} 列不能排序");
        let value = serde_json::to_value(Sort::new().with_column(column.to_owned()).with_down(down)).expect("sort");
        self.send_action(surface, made.on_sort, Some(table), None, Some(value));
    }

    /// 拖完一列的宽度。`wide` 是 `None` 时和双击列边一样，恢复默认宽度。
    pub fn resize(&mut self, surface: &Surface, table: &str, column: &str, wide: Option<f32>) {
        let made = self.table_at(surface, table);
        assert!(made.columns.iter().any(|one| one.id == column), "表格 {table} 没有 {column} 列");
        let value = serde_json::to_value(Resized::new().with_column(column.to_owned()).with_wide(wide)).expect("resized");
        self.send_action(surface, made.on_width, Some(table), None, Some(value));
    }

    /// 在月历上点一天，写成 `"2026-12-24"`。
    pub fn pick_day(&mut self, surface: &Surface, name: &str, day: &str) {
        let made = self.calendar_at(surface, name);
        assert!(!made.on_pick.is_empty(), "月历 {name} 不能点日子");
        self.send_action(surface, made.on_pick, None, None, Some(day.into()));
    }

    /// 把月历翻到另一个月，写成 `"2026-12"`。
    pub fn turn_month(&mut self, surface: &Surface, name: &str, month: &str) {
        let made = self.calendar_at(surface, name);
        assert!(!made.on_turn.is_empty(), "月历 {name} 没有 on_turn");
        self.send_action(surface, made.on_turn, None, None, Some(month.into()));
    }

    /// 在图表上点第几个点（从 0 数）。
    pub fn pick_point(&mut self, surface: &Surface, name: &str, point: usize) {
        let made = self.chart_at(surface, name);
        assert!(!made.on_pick.is_empty(), "图表 {name} 不能点");
        self.send_action(surface, made.on_pick, None, None, Some(point.into()));
    }

    /// 在带时间的文字上点第几句（从 0 数），交给插件的是这一句开始的毫秒数。
    pub fn pick_line(&mut self, surface: &Surface, name: &str, line: usize) {
        let made = self.timed_at(surface, name);
        assert!(!made.on_pick.is_empty(), "{name} 的句子不能点");
        let from = made.lines.get(line).unwrap_or_else(|| panic!("{name} 没有第 {line} 句")).from;
        self.send_action(surface, made.on_pick, None, None, Some(from.into()));
    }

    /// 读到了哪儿变了：和主程序一样把 [`TimedNow`] 交给 `on_now`。
    pub fn reach(&mut self, surface: &Surface, name: &str, now: TimedNow) {
        let made = self.timed_at(surface, name);
        assert!(!made.on_now.is_empty(), "{name} 没有 on_now");
        let value = serde_json::to_value(now).expect("now");
        self.send_action(surface, made.on_now, None, None, Some(value));
    }
}
