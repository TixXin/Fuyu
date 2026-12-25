use std::panic::{AssertUnwindSafe, catch_unwind};

use fuyu_plugin::fake::{Fake, LOCALES, assert_texts};
use fuyu_plugin::view::{
    Action, Badge, BadgeKind, Button, Control, Field, Hover, Icon, IconSource, Opt, Playhead, Section, Sung, Tab,
    TableCell, TimedFill, Trail, badge, button, choice, column, empty, form, icon, input, list, menu, menu_item,
    moment, popover, row, row_item, select, table, table_column, table_row, tabs, text, timed_line, timeline, toast,
    toggle,
};
use fuyu_plugin::{Cx, Env, Node, Plugin, Point, Row, Surface, Texts};
use serde::{Deserialize, Serialize};

const ZH: &str = r#"
[page]
title = "任务面板"
search = "搜索"
search_hint = "按标题筛选"
add = "添加"
count = "共 {n} 项"
empty = "暂无条目"
more = "更多操作"
export = "导出"
filter = "筛选条件"
open_only = "只看未完"
unit = "单位"
opt_day = "天"
opt_week = "周"
city = "分组"
tab_all = "全部"
tab_done = "已完成"
card = "展开概览"
tip = "说明提示"
tip_body = "停一下可查看说明"
list_name = "任务列表"
col_name = "名称"
col_state = "状态"
time_name = "日程线"
toast_msg = "已归档一条"
form_sec = "偏好"
form_sound = "提示音"
bar_name = "歌词进度"
hover_title = "当前播放"
hover_body = "测试乐队"
hover_badge = "直播"

[row]
item = "第 {n} 条记录"
remove = "删除第 {n} 条"
"#;

const EN: &str = r#"
[page]
title = "Task Board"
search = "Search"
search_hint = "Filter by title"
add = "Add"
count = "{n} items"
empty = "Nothing here yet"
more = "More actions"
export = "Export"
filter = "Filters"
open_only = "Open only"
unit = "Unit"
opt_day = "Day"
opt_week = "Week"
city = "Group"
tab_all = "All"
tab_done = "Done"
card = "Open overview"
tip = "Details"
tip_body = "Rest pointer to read"
list_name = "Tasks"
col_name = "Name"
col_state = "Status"
time_name = "Schedule"
toast_msg = "Archived one item"
form_sec = "Preferences"
form_sound = "Sound cue"
bar_name = "Lyrics"
hover_title = "Now Playing"
hover_body = "Test Ensemble"
hover_badge = "LIVE"

[row]
item = "Entry #{n}"
remove = "Remove entry #{n}"
"#;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct AuditFixture {
    tag: u8,
}

#[derive(Serialize, Deserialize)]
enum Act {
    Noop,
}

impl Plugin for AuditFixture {
    type Act = Act;

    const TEXT: Texts = Texts { zh: ZH, en: EN };

    fn start(&mut self, cx: &mut Cx<Act>) {
        let _ = self.tag;
        let clean_sung = Sung {
            line: timed_line(1_000, "la la").until(3_000),
            playhead: Playhead::At(1_500),
            fill: TimedFill::Words,
            look: Default::default(),
        };
        cx.trail(
            "clean-bar",
            &Trail {
                text: "la la".into(),
                sung: Some(clean_sung),
                name: cx.t("page.bar_name").to_owned(),
                ..Trail::default()
            },
        );
        let bad_words = cx.t("page.bad_lyric").to_owned();
        let bad_sung = Sung {
            line: timed_line(0, bad_words.clone()).until(2_000),
            playhead: Playhead::At(500),
            fill: TimedFill::Smooth,
            look: Default::default(),
        };
        cx.trail(
            "dup-sung-bar",
            &Trail {
                text: bad_words,
                sung: Some(bad_sung),
                name: cx.t("page.bar_name").to_owned(),
                ..Trail::default()
            },
        );
        cx.hover(
            "clean-hover",
            &Hover {
                title: cx.t("page.hover_title").to_owned(),
                body: cx.t("page.hover_body").to_owned(),
                badge: cx.t("page.hover_badge").to_owned(),
                cover: "assets/cover.png".into(),
                ..Hover::default()
            },
        );
        cx.hover(
            "hover-bad-copy",
            &Hover {
                title: cx.t("page.hover_title").to_owned(),
                badge: cx.t("page.bad_hover_badge").to_owned(),
                ..Hover::default()
            },
        );
        cx.hover(
            "hover-unnamed-btn",
            &Hover {
                title: cx.t("page.hover_title").to_owned(),
                buttons: vec![Button::icon_only("skip-forward", "  ").on(Act::Noop)],
                ..Hover::default()
            },
        );
        cx.hover(
            "hover-card-acts",
            &Hover {
                title: cx.t("page.hover_title").to_owned(),
                on: Action::of(&Act::Noop),
                ..Hover::default()
            },
        );
    }

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        match surface.id.as_str() {
            "clean" => clean_page(env),
            "missing-key" => column([Node::from(button(env.t("page.not_translated")).on(Act::Noop))]).into(),
            "unfilled-placeholder" => column([Node::from(text(env.t("page.count")))]).into(),
            "chinese-in-en" => column([Node::from(badge("漏翻的中文角标"))]).into(),
            "virtual-list-bad" => column([Node::from(list("virtual-bad", 60).name(env.t("page.list_name")))]).into(),
            "unnamed-icon-button" => column([Node::from(Button::icon_only("trash-2", "   ").on(Act::Noop))]).into(),
            "unnamed-tab" => column([Node::from(
                tabs(
                    "all",
                    [
                        Tab { id: "all".into(), label: env.t("page.tab_all").into(), ..Tab::default() },
                        Tab { id: "blank-tab".into(), label: String::new(), ..Tab::default() },
                    ],
                )
                .on(Act::Noop),
            )])
            .into(),
            "unnamed-choice-opt" => column([Node::from(
                choice(env.t("page.unit"), [Opt::new("d", env.t("page.opt_day")), Opt::new("blank-opt", "")])
                    .pick("d")
                    .on(Act::Noop),
            )])
            .into(),
            "unnamed-select-opt" => column([Node::from(
                select(env.t("page.city"), [Opt::new("d", env.t("page.opt_day")), Opt::new("blank-sel", " ")])
                    .value("d")
                    .on(Act::Noop),
            )])
            .into(),
            "unnamed-menu-item" => column([Node::from(menu(
                env.t("page.more"),
                [menu_item("blank-menu", "").on(Act::Noop)],
            ))])
            .into(),
            "hover-popover-interactive" => column([Node::from(
                popover(
                    "hover-actions",
                    text(env.t("page.tip")),
                    column([Node::from(toggle(env.t("page.open_only"), false).on(Act::Noop))]),
                )
                .hover(),
            )])
            .into(),
            "hold-popover-button" => column([Node::from(
                popover("hold-preview", button(env.t("page.tip")).on(Act::Noop), text(env.t("page.tip_body"))).hold(),
            )])
            .into(),
            "drag-in" => column([Node::from(
                list("inbox-drop", 0).name(env.t("page.list_name")).takes(Act::Noop),
            )])
            .into(),
            "drag-out" => column([Node::from(
                fuyu_plugin::view::List::of(
                    "shelf-out",
                    [row_item("file-row-1", "report.pdf").files(["/tmp/report.pdf"])],
                )
                .on_dragged(Act::Noop),
            )])
            .into(),
            "narrow-overflow" => column([Node::from(row([
                button("Alpha Action").icon("play").on(Act::Noop),
                button("Bravo Action").icon("plus").on(Act::Noop),
                button("Charlie Action").icon("check").on(Act::Noop),
                button("Delta Action").icon("download").on(Act::Noop),
            ]))])
            .into(),
            "collect-all" => column([
                Node::from(text(env.t("row.missing_entry"))),
                bad_select(env),
                popover("drop-zone", text(env.t("page.tip")), column([Node::from(toggle(env.t("page.open_only"), false).on(Act::Noop))]))
                    .hover()
                    .into(),
                row([
                    button("First Wide Button").on(Act::Noop),
                    button("Second Wide Button").on(Act::Noop),
                    button("Third Wide Button").on(Act::Noop),
                    button("Fourth Wide Button").on(Act::Noop),
                ])
                .into(),
            ])
            .into(),
            _ => empty(env.t("page.empty")).into(),
        }
    }

    fn rows(&self, surface: &Surface, list: &str, from: u32, to: u32, env: &Env) -> Vec<Row> {
        match (surface.id.as_str(), list) {
            ("clean", "virtual-clean") => (from..to.min(80))
                .map(|at| {
                    row_item(format!("item-{at}"), env.tf("row.item", &[("n", &at)]))
                        .lead(icon("page.icon"))
                        .trail(Button::icon_only("x", env.tf("row.remove", &[("n", &at)])).on(Act::Noop))
                        .on(Act::Noop)
                })
                .collect(),
            ("virtual-list-bad", "virtual-bad") => (from..to.min(60))
                .map(|at| {
                    let label = if at == 42 {
                        env.t("row.untranslated_at_42").to_owned()
                    } else {
                        env.tf("row.item", &[("n", &at)])
                    };
                    row_item(format!("v-{at}"), label).on(Act::Noop)
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    fn act(&mut self, _act: Act, _cx: &mut Cx<Act>) {}
}

fn bad_select(env: &Env) -> Node {
    select(env.t("page.city"), [Opt::new("empty-opt", "")]).on(Act::Noop).into()
}

fn clean_page(env: &Env) -> Node {
    let top_bar = row([
        Node::from(
            input("page.id", env.t("page.search"))
                .placeholder(env.t("page.search_hint"))
                .on(Act::Noop),
        ),
        text(env.tf("page.count", &[("n", &80)])).grow().into(),
        popover(
            env.t("page.filter"),
            button(env.t("page.filter")).icon("sliders-horizontal"),
            column([Node::from(toggle(env.t("page.open_only"), true).on(Act::Noop))]),
        )
        .into(),
        menu(
            env.t("page.more"),
            [menu_item("page.action", env.t("page.export")).shortcut("Ctrl+E").on(Act::Noop)],
        )
        .into(),
    ]);
    let wrapped_many = row((1..=8).map(|n| button(format!("Preset {n}")).on(Act::Noop))).wrap();
    let tab_bar = tabs(
        "page.tab",
        [
            Tab { id: "page.tab".into(), label: env.t("page.tab_all").into(), count: Some(3), dot: false },
            Tab { id: "done".into(), label: env.t("page.tab_done").into(), count: None, dot: true },
        ],
    )
    .on(Act::Noop);
    let controls = column([
        Node::from(
            choice(
                env.t("page.unit"),
                [Opt::new("page.day", env.t("page.opt_day")), Opt::new("week", env.t("page.opt_week"))],
            )
            .pick("page.day")
            .on(Act::Noop),
        ),
        select(
            env.t("page.city"),
            [Opt::new("d", env.t("page.opt_day")), Opt::new("w", env.t("page.opt_week"))],
        )
        .value("d")
        .on(Act::Noop)
        .into(),
        Badge::of(BadgeKind::Key("page.key".into())).into(),
        Icon::of(IconSource::Swatch("#ff00aa".into())).name(env.t("page.title")).into(),
        popover(env.t("page.tip"), text(env.t("page.tip")), text(env.t("page.tip_body")))
            .hover()
            .into(),
        column([Node::from(text(env.t("page.title")))]).card().on(Act::Noop, env.t("page.card")).into(),
    ]);
    let virtual_list = list("virtual-clean", 80)
        .name(env.t("page.list_name"))
        .sorts(Act::Noop)
        .empty(empty(env.t("page.empty")).action(button(env.t("page.add")).on(Act::Noop)));
    let data_table = table(
        "summary-table",
        [
            table_column("name", env.t("page.col_name")).sorts(),
            table_column("state", env.t("page.col_state")),
        ],
    )
    .rows([table_row("r1", [TableCell::from("Alpha"), TableCell::from("OK")]).on(Act::Noop)])
    .empty(empty(env.t("page.empty")));
    let schedule = timeline(
        "day-line",
        [moment("m1", env.now_ms(), "Standup").button(button(env.t("page.add")).on(Act::Noop))],
    )
    .name(env.t("page.time_name"))
    .empty(empty(env.t("page.empty")));
    let prefs = form([Section {
        title: env.t("page.form_sec").into(),
        rows: vec![Field::new("sound", env.t("page.form_sound"), Control::Toggle(true))],
        ..Section::default()
    }])
    .on(Act::Noop);
    column([
        Node::from(top_bar),
        wrapped_many.into(),
        tab_bar.into(),
        controls.into(),
        virtual_list.into(),
        data_table.into(),
        schedule.into(),
        prefs.into(),
        toast("t1", env.t("page.toast_msg")).undo(Act::Noop).into(),
    ])
    .into()
}

fn panic_surface(locale: &str, surface: Surface) -> String {
    let result = catch_unwind(AssertUnwindSafe(|| {
        let mut app = Fake::<AuditFixture>::new().locale(locale).start();
        app.audit(&surface);
    }));
    let payload = result.expect_err("expected Fake::audit to panic, but it passed");
    if let Some(msg) = payload.downcast_ref::<String>() {
        msg.clone()
    } else if let Some(msg) = payload.downcast_ref::<&str>() {
        (*msg).to_owned()
    } else {
        panic!("unexpected panic payload")
    }
}

fn panic_text(locale: &str, page_id: &str) -> String {
    panic_surface(locale, Surface::page(page_id))
}

#[test]
fn clean_page_and_slots_pass_in_all_locales() {
    assert_texts(AuditFixture::TEXT);
    for locale in LOCALES {
        let mut app = Fake::<AuditFixture>::new().locale(locale).start();
        app.audit(&Surface::page("clean"));
        app.audit(&Surface::new(Point::Collapsed, "clean-bar"));
        app.audit(&Surface::new(Point::Hover, "clean-hover"));
    }
}

#[test]
fn catches_copy_issues_and_deduplicates_sung_trail() {
    let missing = panic_text("en", "missing-key");
    assert!(missing.contains("[文案]") && missing.contains("page.not_translated"), "{missing}");

    let unfilled = panic_text("zh-CN", "unfilled-placeholder");
    assert!(unfilled.contains("[文案]") && unfilled.contains("{n}"), "{unfilled}");

    let chinese = panic_text("en", "chinese-in-en");
    assert!(chinese.contains("[文案]") && chinese.contains("漏翻的中文角标"), "{chinese}");

    let virtual_bad = panic_text("en", "virtual-list-bad");
    assert!(virtual_bad.contains("[文案]") && virtual_bad.contains("row.untranslated_at_42"), "{virtual_bad}");

    let sung_dup = panic_surface("en", Surface::new(Point::Collapsed, "dup-sung-bar"));
    assert!(
        sung_dup.contains("发现 1 个问题") && sung_dup.contains("page.bad_lyric"),
        "{sung_dup}"
    );

    let hover_copy = panic_surface("en", Surface::new(Point::Hover, "hover-bad-copy"));
    assert!(hover_copy.contains("[文案]") && hover_copy.contains("page.bad_hover_badge"), "{hover_copy}");
}

#[test]
fn catches_missing_screen_reader_names() {
    let icon_btn = panic_text("zh-CN", "unnamed-icon-button");
    assert!(icon_btn.contains("[读屏名字]") && icon_btn.contains("trash-2"), "{icon_btn}");

    let tab = panic_text("en", "unnamed-tab");
    assert!(tab.contains("[读屏名字]") && tab.contains("blank-tab"), "{tab}");

    let choice_opt = panic_text("en", "unnamed-choice-opt");
    assert!(choice_opt.contains("[读屏名字]") && choice_opt.contains("blank-opt"), "{choice_opt}");

    let select_opt = panic_text("en", "unnamed-select-opt");
    assert!(select_opt.contains("[读屏名字]") && select_opt.contains("blank-sel"), "{select_opt}");

    let menu_item = panic_text("en", "unnamed-menu-item");
    assert!(menu_item.contains("[读屏名字]") && menu_item.contains("blank-menu"), "{menu_item}");

    let hover_btn = panic_surface("en", Surface::new(Point::Hover, "hover-unnamed-btn"));
    assert!(hover_btn.contains("[读屏名字]") && hover_btn.contains("skip-forward"), "{hover_btn}");
}

#[test]
fn catches_mouse_only_interactions() {
    let hover_pop = panic_text("en", "hover-popover-interactive");
    assert!(hover_pop.contains("[只靠键盘]") && hover_pop.contains("hover-actions"), "{hover_pop}");

    let hold_pop = panic_text("en", "hold-popover-button");
    assert!(hold_pop.contains("[只靠键盘]") && hold_pop.contains("hold-preview"), "{hold_pop}");
}

#[test]
fn drag_extras_and_hover_card_buttons_are_not_reported() {
    for locale in LOCALES {
        let mut app = Fake::<AuditFixture>::new().locale(locale).start();
        app.audit(&Surface::page("drag-in"));
        app.audit(&Surface::page("drag-out"));
        app.audit(&Surface::new(Point::Hover, "hover-card-acts"));
    }
}

#[test]
fn catches_narrow_window_row_overflow() {
    let narrow = panic_text("en", "narrow-overflow");
    assert!(
        narrow.contains("[窄窗口]")
            && narrow.contains("550px > 440px")
            && narrow.contains("Alpha Action"),
        "{narrow}"
    );
}

#[test]
fn collects_all_categories_into_one_panic() {
    let all = panic_text("en", "collect-all");
    assert!(all.contains("发现 4 个问题"), "{all}");
    assert!(all.contains("[文案]") && all.contains("row.missing_entry"), "{all}");
    assert!(all.contains("[读屏名字]") && all.contains("empty-opt"), "{all}");
    assert!(all.contains("[只靠键盘]") && all.contains("drop-zone"), "{all}");
    assert!(all.contains("[窄窗口]") && all.contains("First Wide Button"), "{all}");
}
