use app_kit::switch_table::{Switch, SwitchRow, SwitchTable, SwitchTableSpec, Way};
use gpui::{App, AppContext, IntoElement, ParentElement, Styled, Window, div, px};

use super::{State, say, state};

fn spec(cx: &App, rows: bool) -> SwitchTableSpec {
    let ways = vec![
        Way::new("bar", say(cx, "收起的岛", "Closed island"), "rectangle-horizontal").short(say(cx, "收起", "Closed")),
        Way::new("pages", say(cx, "展开的页面", "Open island"), "app-window").short(say(cx, "展开", "Open")),
        Way::new("desk", say(cx, "桌面组件", "Desktop"), "layout-grid").short(say(cx, "桌面", "Desktop")),
        Way::new("tray", say(cx, "托盘卡片", "Tray card"), "panel-bottom").short(say(cx, "托盘", "Tray")),
    ];
    let one = |id: &str, title: &str, on: bool| Switch::new(id.to_owned(), title.to_owned(), on);
    let rows = if rows {
        vec![
            SwitchRow::new("timer", say(cx, "计时器", "Timer")).icon("timer").opens(true)
                .cell(vec![one("timer#left", "还剩多久", true)]).cell(vec![one("timer#main", "计时器", true)])
                .cell(vec![one("timer#one", "倒计时", true), one("timer#two", "番茄钟", true), one("timer#three", "世界时钟", false)]).cell(Vec::new()),
            SwitchRow::new("music", say(cx, "音乐", "Music")).icon("music").opens(true)
                .cell(vec![one("music#now", "正在播放", false)]).cell(Vec::new()).cell(Vec::new()).cell(vec![one("music", "正在播放", true)]),
            SwitchRow::new("notes", say(cx, "Aero 便笺，名字很长很长也只占一行", "Aero Notes with a name that goes on and on")).icon("notebook").opens(true)
                .cell(Vec::new()).cell(vec![one("notes#main", "便笺", false)]).cell(vec![one("notes#desk", "便笺", false)])
                .cell(vec![one("notes", "便笺", false).blocked(say(cx, "最多同时显示 4 张", "Up to 4 at once"))]),
        ]
    } else {
        Vec::new()
    };
    SwitchTableSpec {
        name: say(cx, "界面布局", "Layout"),
        head: say(cx, "插件", "Plugin"),
        ways,
        rows,
        on: say(cx, "已显示", "Shown"),
        off: say(cx, "没显示", "Hidden"),
        none: say(cx, "没有这种内容", "Nothing of this kind"),
        opens: say(cx, "进它的设置页", "Opens its settings"),
        empty: None,
    }
}

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let filled = spec(cx, true);
    let wide = cx.new(|cx| SwitchTable::new(filled.clone(), cx));
    let narrow = cx.new(|cx| SwitchTable::new(filled, cx));
    let empty = spec(cx, false);
    let none = cx.new(|cx| SwitchTable::new(empty, cx));
    vec![
        state("wide, a menu cell, a blocked switch", move |_, _| div().w(px(620.0)).h(px(200.0)).child(wide.clone()).into_any_element()),
        state("narrow, switches with words", move |_, _| div().w(px(300.0)).h(px(320.0)).child(narrow.clone()).into_any_element()),
        state("nothing", move |_, _| div().w(px(480.0)).h(px(160.0)).child(none.clone()).into_any_element()),
    ]
}
