use fuyu_plugin::{
    Env, Node,
    view::{
        Button, ChartKind, EmptyKind, Opt, Size, Tab, TableCell, Tone, WeekStart, badge, button,
        chart, column, empty, metric, row, select, series, table, table_column, table_row, tabs,
        text,
    },
};

use crate::{
    Act, PageTab,
    day::local_date_key,
    entries::AgentSource,
    history::{
        HeatmapCell, HeatmapGrid, TokenCounts, TokenHistoryDay, TokenRange, build_heatmap_grid,
        compute_overview, compute_share, format_compact_tokens, visible_heatmap_weeks,
    },
    totals::{
        BreakdownPeriod, BreakdownTab, CostReport, DEFAULT_BREAKDOWN_LIMIT, RankedBreakdown,
        format_share, format_usd, overview_rows, ranked_rows,
    },
};

pub struct ViewState<'a> {
    pub tab: PageTab,
    pub dimension: BreakdownTab,
    pub period: BreakdownPeriod,
    pub token_range: TokenRange,
    pub picked_day: Option<&'a str>,
    pub sort: Option<(&'a str, bool)>,
    pub widths: &'a [(String, f32)],
    pub report: &'a CostReport,
    pub days: &'a [TokenHistoryDay],
    pub claude_on: bool,
    pub codex_on: bool,
    pub daily_budget: f64,
    pub weekly_budget: f64,
    pub scanning: bool,
    pub loaded: bool,
    pub problem: Option<&'a str>,
    pub db_reset: bool,
    pub skipped_compressed: bool,
    pub write_failed: bool,
    pub offset_min: i32,
}

fn source_label(source: AgentSource) -> &'static str {
    match source {
        AgentSource::Claude => "Claude Code",
        AgentSource::Codex => "Codex",
    }
}

fn month_name(env: &Env, month: u32) -> &str {
    let key = match month {
        1 => "months.m1",
        2 => "months.m2",
        3 => "months.m3",
        4 => "months.m4",
        5 => "months.m5",
        6 => "months.m6",
        7 => "months.m7",
        8 => "months.m8",
        9 => "months.m9",
        10 => "months.m10",
        11 => "months.m11",
        _ => "months.m12",
    };
    env.t(key)
}

fn header(env: &Env, scanning: bool, has_data: bool) -> Node {
    let mut items: Vec<Node> = vec![text(env.t("page.title")).bold().grow().into()];
    if scanning && has_data {
        items.push(badge(env.t("page.scanningBadge")).tone(Tone::Info).into());
    }
    items.push(
        Button::icon_only("refresh-cw", env.t("page.refresh"))
            .busy(scanning)
            .ghost()
            .on(Act::Refresh)
            .into(),
    );
    row(items).into()
}

fn notices(env: &Env, state: &ViewState<'_>) -> Vec<Node> {
    let mut out = Vec::new();
    if state.db_reset {
        out.push(text(env.t("page.dbReset")).tone(Tone::Warn).size(Size::S).lines(2).into());
    }
    if state.write_failed {
        out.push(
            text(env.t("page.dbWriteFailed"))
                .tone(Tone::Warn)
                .size(Size::S)
                .lines(2)
                .into(),
        );
    }
    if let Some(problem) = state.problem {
        out.push(text(problem).tone(Tone::Danger).size(Size::S).lines(2).into());
    }
    if state.skipped_compressed {
        out.push(compressed_note(env));
    }
    out
}

fn compressed_note(env: &Env) -> Node {
    text(env.t("page.compressed")).tone(Tone::Warn).size(Size::S).lines(3).into()
}

fn metric_card(value: String, caption: String) -> Node {
    column([Node::from(metric(value).caption(caption))])
        .card()
        .grow()
        .into()
}

fn breakdown_data(env: &Env, state: &ViewState<'_>) -> RankedBreakdown {
    match state.dimension {
        BreakdownTab::Overview => overview_rows(
            state.report,
            state.period,
            "Claude Code",
            "Codex",
        ),
        BreakdownTab::Project => ranked_rows(
            &state.report.breakdown.by_project,
            state.period,
            env.t("cost.noProject"),
            |count| env.tf("cost.otherItems", &[("count", &count)]),
            DEFAULT_BREAKDOWN_LIMIT,
        ),
        BreakdownTab::Model => ranked_rows(
            &state.report.breakdown.by_model,
            state.period,
            env.t("cost.noProject"),
            |count| env.tf("cost.otherItems", &[("count", &count)]),
            DEFAULT_BREAKDOWN_LIMIT,
        ),
    }
}

fn render_cost_tab(env: &Env, state: &ViewState<'_>, narrow: bool) -> Vec<Node> {
    let daily_budget = state.daily_budget;
    let weekly_budget = state.weekly_budget;

    let today_caption = if daily_budget > 0.0 {
        format!(
            "{} · {}",
            env.t("cost.today"),
            env.tf("cost.budgetOf", &[("limit", &format_usd(daily_budget))])
        )
    } else {
        env.t("cost.today").to_owned()
    };
    let week_caption = if weekly_budget > 0.0 {
        format!(
            "{} · {}",
            env.t("cost.week"),
            env.tf("cost.budgetOf", &[("limit", &format_usd(weekly_budget))])
        )
    } else {
        env.t("cost.week").to_owned()
    };

    let summary = row([
        metric_card(format_usd(state.report.today_total()), today_caption),
        metric_card(format_usd(state.report.week_total()), week_caption),
        metric_card(
            format_usd(state.report.five_hour_total()),
            env.t("cost.fiveHour").to_owned(),
        ),
    ])
    .gap(Size::S)
    .wrap()
    .into();

    let dim_select = select(
        env.t("cost.dimension"),
        [
            Opt::new("overview", env.t("cost.tabOverview")),
            Opt::new("project", env.t("cost.tabProject")),
            Opt::new("model", env.t("cost.tabModel")),
        ],
    )
    .value(state.dimension.id())
    .on(Act::Dimension);

    let period_select = select(
        env.t("cost.period"),
        [
            Opt::new("day", env.t("cost.periodDay")),
            Opt::new("week", env.t("cost.periodWeek")),
        ],
    )
    .value(state.period.id())
    .on(Act::Period);

    let controls = row([Node::from(dim_select), period_select.into()])
        .gap(Size::S)
        .wrap()
        .into();

    let mut out = vec![summary, controls];
    let ranked = breakdown_data(env, state);

    if ranked.rows.is_empty() {
        let empty_key = match state.period {
            BreakdownPeriod::Day => "cost.emptyDay",
            BreakdownPeriod::Week => "cost.emptyWeek",
        };
        out.push(empty(env.t(empty_key)).into());
    } else {
        let mut share_chart = chart(env.t("cost.shareChart"), ChartKind::Share)
            .prefix("$")
            .digits(2);
        for item in &ranked.rows {
            share_chart = share_chart.series(series(item.label.clone(), [Some(item.amount)]));
        }
        out.push(share_chart.into());

        let first_col_title = match state.dimension {
            BreakdownTab::Overview => env.t("cost.colSource"),
            BreakdownTab::Project => env.t("cost.colName"),
            BreakdownTab::Model => env.t("cost.colModel"),
        };
        let apply_wide = |id: &str, col: fuyu_plugin::view::TableColumn| {
            match state.widths.iter().find(|(k, _)| k == id) {
                Some((_, wide)) => col.wide(*wide),
                None => col,
            }
        };
        let columns = if narrow {
            vec![
                apply_wide("name", table_column("name", first_col_title).share(2.0).sorts()),
                apply_wide("amount", table_column("amount", env.t("cost.colAmount")).end().sorts()),
                apply_wide("share", table_column("share", env.t("cost.colShare")).end().sorts()),
            ]
        } else {
            vec![
                apply_wide("name", table_column("name", first_col_title).share(2.0).sorts()),
                apply_wide("today", table_column("today", env.t("cost.colToday")).end().sorts()),
                apply_wide("week", table_column("week", env.t("cost.colWeek")).end().sorts()),
                apply_wide("share", table_column("share", env.t("cost.colShare")).end().sorts()),
            ]
        };

        let table_rows = ranked.rows.iter().map(|item| {
            let cells = if narrow {
                vec![
                    TableCell::from(item.label.clone()),
                    TableCell::number(format_usd(item.amount), item.amount),
                    TableCell::number(format_share(item.share), item.share),
                ]
            } else {
                vec![
                    TableCell::from(item.label.clone()),
                    TableCell::number(format_usd(item.today), item.today),
                    TableCell::number(format_usd(item.week), item.week),
                    TableCell::number(format_share(item.share), item.share),
                ]
            };
            table_row(item.key.clone(), cells)
        });

        let totals_cells = if narrow {
            vec![
                TableCell::from(env.t("cost.totalRow")),
                TableCell::number(format_usd(ranked.total), ranked.total),
                TableCell::from("100%"),
            ]
        } else {
            vec![
                TableCell::from(env.t("cost.totalRow")),
                TableCell::number(format_usd(ranked.today_total), ranked.today_total),
                TableCell::number(format_usd(ranked.week_total), ranked.week_total),
                TableCell::from("100%"),
            ]
        };

        let mut breakdown_table = table("cost-breakdown", columns)
            .name(env.t("cost.tableName"))
            .rows(table_rows)
            .totals(totals_cells)
            .on_sort(Act::SortTable)
            .on_width(Act::ResizeColumn);
        if let Some((col_id, down)) = state.sort {
            breakdown_table = breakdown_table.sort(col_id.to_owned(), down);
        }
        out.push(breakdown_table.into());
    }

    let unpriced = state.report.unpriced_models();
    if !unpriced.is_empty() {
        let joined = unpriced.join(", ");
        out.push(
            text(env.tf("cost.unpriced", &[("models", &joined)]))
                .dim()
                .size(Size::S)
                .lines(2)
                .into(),
        );
    }

    let prices_line = match state.report.prices_updated_at {
        Some(updated_ms) => {
            let date = local_date_key(updated_ms, state.offset_min);
            env.tf("cost.pricesUpdated", &[("date", &date)])
        }
        None => env.t("cost.pricesBuiltIn").to_owned(),
    };
    out.push(text(prices_line).dim().size(Size::Xs).into());
    out
}

fn day_detail_card(env: &Env, cell: &HeatmapCell) -> Node {
    if cell.total == 0 {
        return column([Node::from(
            text(env.tf("tokens.dayEmpty", &[("date", &cell.date)])).dim(),
        )])
        .card()
        .into();
    }
    let merged: TokenCounts = cell.claude.plus(cell.codex);
    let summary = env.tf(
        "tokens.daySummary",
        &[
            ("date", &cell.date),
            ("total", &format_compact_tokens(cell.total)),
        ],
    );
    let split = env.tf(
        "tokens.dayBreakdown",
        &[
            ("input", &format_compact_tokens(merged.input)),
            ("output", &format_compact_tokens(merged.output)),
            ("cache", &format_compact_tokens(merged.cache_total())),
        ],
    );
    let mut parts = Vec::new();
    let claude_total = cell.claude.total();
    if claude_total > 0 {
        parts.push(env.tf(
            "tokens.daySourcePart",
            &[
                ("name", &"Claude Code"),
                ("total", &format_compact_tokens(claude_total)),
            ],
        ));
    }
    let codex_total = cell.codex.total();
    if codex_total > 0 {
        parts.push(env.tf(
            "tokens.daySourcePart",
            &[
                ("name", &"Codex"),
                ("total", &format_compact_tokens(codex_total)),
            ],
        ));
    }
    let mut rows: Vec<Node> = vec![
        text(summary).bold().into(),
        text(split).dim().size(Size::S).into(),
    ];
    if !parts.is_empty() {
        let joined = parts.join(" · ");
        rows.push(
            text(env.tf("tokens.daySources", &[("parts", &joined)]))
                .size(Size::S)
                .into(),
        );
    }
    column(rows).card().into()
}

pub fn heatmap_for(env: &Env, days: &[TokenHistoryDay], today: &str) -> HeatmapGrid {
    let weeks = visible_heatmap_weeks(env.frame().width);
    build_heatmap_grid(days, today, weeks)
}

fn render_tokens_tab(env: &Env, state: &ViewState<'_>, today: &str) -> Vec<Node> {
    if state.days.is_empty() {
        if state.scanning {
            return vec![
                empty(env.t("tokens.scanning"))
                    .kind(EmptyKind::Loading)
                    .into(),
            ];
        }
        return vec![
            empty(env.t("tokens.empty"))
                .hint(env.t("page.emptyHint"))
                .into(),
        ];
    }

    let overview = compute_overview(state.days, today);
    let overview_row = row([
        metric_card(
            format_compact_tokens(overview.day),
            env.t("tokens.period1d").to_owned(),
        ),
        metric_card(
            format_compact_tokens(overview.week),
            env.t("tokens.period1w").to_owned(),
        ),
        metric_card(
            format_compact_tokens(overview.month),
            env.t("tokens.period1m").to_owned(),
        ),
        metric_card(
            format_compact_tokens(overview.year),
            env.t("tokens.period1y").to_owned(),
        ),
    ])
    .gap(Size::S)
    .wrap()
    .into();

    let range_select = select(
        env.t("tokens.shareRange"),
        [
            Opt::new("1D", "1D"),
            Opt::new("1W", "1W"),
            Opt::new("1M", "1M"),
            Opt::new("1Y", "1Y"),
        ],
    )
    .value(state.token_range.id())
    .on(Act::TokenRange);

    let share_head = row([
        Node::from(text(env.t("tokens.shareTitle")).bold().grow()),
        range_select.into(),
    ])
    .into();

    let mut out = vec![
        text(env.t("tokens.overviewTitle")).bold().into(),
        overview_row,
        share_head,
    ];

    let share = compute_share(state.days, today, state.token_range);
    if share.slices.is_empty() {
        out.push(text(env.t("tokens.shareEmpty")).dim().size(Size::S).into());
    } else {
        let mut share_chart = chart(env.t("tokens.shareTitle"), ChartKind::Share)
            .unit(format!(" {}", env.t("tokens.unit")))
            .digits(0);
        let mut legend_parts = Vec::new();
        for slice in &share.slices {
            let name = source_label(slice.source);
            share_chart = share_chart.series(series(name, [Some(slice.total as f64)]));
            legend_parts.push(env.tf(
                "tokens.sharePart",
                &[("name", &name), ("percent", &slice.percent)],
            ));
        }
        out.push(share_chart.into());
        let joined = legend_parts.join(" · ");
        out.push(
            text(env.tf(
                "tokens.shareSummary",
                &[
                    ("parts", &joined),
                    ("total", &format_compact_tokens(share.total)),
                ],
            ))
            .dim()
            .size(Size::S)
            .into(),
        );
    }

    let grid = heatmap_for(env, state.days, today);
    let heat_values: Vec<Option<f64>> = grid
        .cells
        .iter()
        .map(|cell| (!cell.future).then_some(cell.total as f64))
        .collect();
    let heat_labels: Vec<String> = grid.cells.iter().map(|cell| cell.date.clone()).collect();
    let summary_label = env.tf("tokens.activityLabel", &[("weeks", &grid.weeks)]);
    let heat = chart(env.t("tokens.activityTitle"), ChartKind::Heat)
        .first_day(grid.first_day.clone())
        .week_start(WeekStart::Sunday)
        .series(series(env.t("tokens.activityTitle"), heat_values))
        .labels(heat_labels)
        .unit(format!(" {}", env.t("tokens.unit")))
        .digits(0)
        .summary(summary_label)
        .on_pick(Act::PickDay);

    out.push(text(env.t("tokens.activityTitle")).bold().into());
    out.push(heat.into());

    if !grid.month_labels.is_empty() {
        let names: Vec<&str> = grid
            .month_labels
            .iter()
            .map(|item| month_name(env, item.month))
            .collect();
        let joined = names.join(" · ");
        out.push(
            text(env.tf("tokens.monthsLine", &[("months", &joined)]))
                .dim()
                .size(Size::Xs)
                .into(),
        );
    }

    let selected = state
        .picked_day
        .and_then(|date| grid.cells.iter().find(|cell| !cell.future && cell.date == date))
        .or_else(|| grid.cells.iter().rfind(|cell| !cell.future));
    if let Some(cell) = selected {
        out.push(day_detail_card(env, cell));
    }

    out
}

pub fn render_page(env: &Env, state: &ViewState<'_>) -> Node {
    let claude_on = state.claude_on;
    let codex_on = state.codex_on;
    let has_data = !state.report.is_empty() || !state.days.is_empty();
    let narrow = env.frame().width > 0 && env.frame().width < 360;

    let mut body: Vec<Node> = vec![header(env, state.scanning, has_data)];

    if !claude_on && !codex_on {
        body.extend(notices(env, state));
        body.push(
            empty(env.t("page.allOff"))
                .hint(env.t("page.allOffHint"))
                .icon("coins")
                .into(),
        );
        return column(body).gap(Size::S).padded().into();
    }

    if !has_data {
        if state.db_reset {
            body.push(text(env.t("page.dbReset")).tone(Tone::Warn).size(Size::S).into());
        }
        if state.skipped_compressed {
            body.push(compressed_note(env));
        }
        if state.scanning || !state.loaded {
            body.push(
                empty(env.t("page.scanning"))
                    .kind(EmptyKind::Loading)
                    .into(),
            );
            return column(body).gap(Size::S).padded().into();
        }
        if let Some(problem) = state.problem {
            body.push(
                empty(env.t("page.failed"))
                    .hint(problem)
                    .kind(EmptyKind::Failed)
                    .action(button(env.t("page.retry")).on(Act::Refresh))
                    .into(),
            );
            return column(body).gap(Size::S).padded().into();
        }
        body.push(
            empty(env.t("page.empty"))
                .hint(env.t("page.emptyHint"))
                .icon("coins")
                .into(),
        );
        return column(body).gap(Size::S).padded().into();
    }

    body.extend(notices(env, state));

    let switcher = tabs(
        state.tab.id(),
        [
            Tab {
                id: PageTab::Cost.id().to_owned(),
                label: env.t("tabs.cost").to_owned(),
                ..Tab::default()
            },
            Tab {
                id: PageTab::Tokens.id().to_owned(),
                label: env.t("tabs.tokens").to_owned(),
                ..Tab::default()
            },
        ],
    )
    .name(env.t("tabs.name"))
    .on(Act::SwitchTab);
    body.push(switcher.into());

    let now_ms = i64::try_from(env.now_ms()).unwrap_or(i64::MAX);
    let today = local_date_key(now_ms, state.offset_min);

    match state.tab {
        PageTab::Cost => body.extend(render_cost_tab(env, state, narrow)),
        PageTab::Tokens => body.extend(render_tokens_tab(env, state, &today)),
    }

    column(body).gap(Size::S).padded().into()
}
