use fuyu_plugin::view::{
    Align, Amount, Button, ChartKind, List, Size, Tab, TableCell, Tone, badge, button, chart,
    column, empty, menu, menu_item, metric, progress, ref_line, row, row_item, series, table,
    table_cell, table_column, table_row, tabs, text,
};
use fuyu_plugin::{Env, Node};

use crate::market::{local_clock, quote_clock};
use crate::model::{
    ColorScheme, FeedStatus, LayoutMode, Quote, StockItem, TrendSeries, chart_tone_of,
    decimals_for, format_change, format_percent, format_price, market_badge, market_of,
    tally_quotes, tone_of, trend_of,
};
use crate::{Act, OldNotice, Stock};

pub const WATCHLIST_ID: &str = "watchlist";
pub const TABLE_ID: &str = "stocks-table";
pub const SEARCH_INPUT: &str = "search";
pub const SEARCH_RESULTS_ID: &str = "search-results";
pub const EDIT_LIST_ID: &str = "watchlist-edit";

pub(crate) fn status_words(stock: &Stock, status: FeedStatus, env: &Env) -> (String, Tone) {
    let label = match status {
        FeedStatus::Idle => String::new(),
        FeedStatus::Live => env.t("status.live").to_owned(),
        FeedStatus::Closed => env.t("status.closed").to_owned(),
        FeedStatus::Holiday => env.t("status.holiday").to_owned(),
        FeedStatus::Offline => {
            let key = if stock.quotes.is_empty() {
                "status.offlineEmpty"
            } else {
                "status.offline"
            };
            env.t(key).to_owned()
        }
    };
    let tone = match status {
        FeedStatus::Live => Tone::Good,
        FeedStatus::Offline => Tone::Warn,
        FeedStatus::Idle | FeedStatus::Closed | FeedStatus::Holiday => Tone::Dim,
    };
    let updated = stock
        .updated_at
        .map(|at| local_clock(at, stock.utc_offset_minutes(env)))
        .unwrap_or_default();
    let joined = match (label.is_empty(), updated.is_empty()) {
        (true, true) => String::new(),
        (false, true) => label,
        (true, false) => updated,
        (false, false) => format!("{label} · {updated}"),
    };
    (joined, tone)
}

pub(crate) fn old_notice_node(stock: &Stock, env: &Env) -> Option<Node> {
    let key = match stock.old_notice? {
        OldNotice::Damaged => "settings.oldDamaged",
        OldNotice::Unread => "settings.oldUnread",
        OldNotice::TooLarge => "settings.oldTooLarge",
    };
    Some(text(env.t(key)).tone(Tone::Warn).size(Size::S).into())
}

fn view_menu(stock: &Stock, env: &Env, compact: bool) -> Node {
    let layout = stock.effective_layout(env);
    let scheme = stock.effective_color(env);
    let title = env.t("view.menu");
    let layouts = [
        menu_item("layout:split", env.t("layout.split"))
            .checked(layout == LayoutMode::Split)
            .on(Act::SetLayout(LayoutMode::Split)),
        menu_item("layout:table", env.t("layout.table"))
            .checked(layout == LayoutMode::Table)
            .on(Act::SetLayout(LayoutMode::Table)),
    ];
    let colors = [
        menu_item("color:redUp", env.t("color.redUp"))
            .checked(scheme == ColorScheme::RedUp)
            .stays()
            .on(Act::SetColor(ColorScheme::RedUp)),
        menu_item("color:greenUp", env.t("color.greenUp"))
            .checked(scheme == ColorScheme::GreenUp)
            .stays()
            .on(Act::SetColor(ColorScheme::GreenUp)),
    ];
    let mut made = menu(title, [])
        .icon("sliders-horizontal")
        .size(Size::S)
        .group(env.t("view.layoutGroup"), layouts)
        .group(env.t("view.colorGroup"), colors);
    if !compact {
        made = made.label(title);
    }
    made.into()
}

fn panel_header(stock: &Stock, status: FeedStatus, show_status: bool, extra: Option<Node>, env: &Env) -> Node {
    let scheme = stock.effective_color(env);
    let tally = tally_quotes(&stock.stocks, &stock.quotes);
    let mut left: Vec<Node> = Vec::new();
    if show_status {
        let (words, tone) = status_words(stock, status, env);
        if !words.is_empty() {
            left.push(text(words).tone(tone).size(Size::S).into());
        }
    }
    if tally.up > 0 {
        left.push(badge(format!("↑{}", tally.up)).tone(tone_of(crate::model::TrendDir::Up, scheme)).into());
    }
    if tally.down > 0 {
        left.push(badge(format!("↓{}", tally.down)).tone(tone_of(crate::model::TrendDir::Down, scheme)).into());
    }
    if stock.sample {
        let sample_label = format!("{} · {}", env.t("page.sampleTag"), env.t("page.manage"));
        let mut sample_btn = button(sample_label).ghost().on(Act::OpenSettings);
        sample_btn.size = Size::S;
        left.push(sample_btn.into());
    }

    let width = env.frame().width;
    let compact_menu = width > 0 && width <= 440;
    let mut right: Vec<Node> = Vec::new();
    if let Some(node) = extra {
        right.push(node);
    }
    right.push(view_menu(stock, env, compact_menu));
    let refresh_label = env.t(if stock.loading { "page.refreshing" } else { "page.refresh" });
    right.push(Button::icon_only("refresh-cw", refresh_label).busy(stock.loading).on(Act::Refresh).into());
    right.push(Button::icon_only("settings", env.t("page.settingsTip")).on(Act::OpenSettings).into());

    let left_row = row(left).gap(Size::Xs).align(Align::Center).wrap().grow();
    let right_row = row(right).gap(Size::Xs).align(Align::Center).wrap();
    row([Node::from(left_row), right_row.into()])
        .gap(Size::S)
        .align(Align::Between)
        .wrap()
        .into()
}

fn focus_chart_or_range(
    active: &StockItem,
    quote: Option<&Quote>,
    series_opt: Option<&TrendSeries>,
    scheme: ColorScheme,
    env: &Env,
) -> Node {
    let trend = trend_of(quote);
    let tone = chart_tone_of(trend, scheme);
    let pre_close = quote.and_then(|q| q.pre_close).or_else(|| series_opt.and_then(|s| s.pre_close));
    if let Some(found) = series_opt.filter(|s| s.points.len() >= 2) {
        let basis = quote.and_then(|q| q.price).or_else(|| found.points.last().copied()).unwrap_or(1.0);
        let digits = u8::try_from(decimals_for(basis)).unwrap_or(2);
        let mut made = chart(env.tf("chart.intraday", &[("name", &active.name)]), ChartKind::Area)
            .series(series(&active.name, found.points.iter().copied()).tone(tone))
            .digits(digits)
            .no_axes()
            .legend(false)
            .height(104);
        if let Some(pre) = pre_close {
            made = made.reference(ref_line(pre, env.tf("chart.preClose", &[("price", &format_price(Some(pre)))])));
        }
        return made.into();
    }
    let low = quote.and_then(|q| q.low);
    let high = quote.and_then(|q| q.high);
    let price = quote.and_then(|q| q.price);
    let ratio = match (low, high, price) {
        (Some(l), Some(h), Some(p)) if h > l => ((p - l) / (h - l)).clamp(0.06, 0.94),
        _ => 0.5,
    };
    let label = env.t("quote.dayRange");
    column([
        Node::from(text(label).tone(Tone::Dim).size(Size::Xs)),
        row([
            Node::from(text(format_price(low)).tone(Tone::Dim).size(Size::Xs)),
            progress(label, Amount::Value(ratio)).tone(tone).into(),
            text(format_price(high)).tone(Tone::Dim).size(Size::Xs).into(),
        ])
        .gap(Size::S)
        .align(Align::Center)
        .into(),
    ])
    .gap(Size::Xs)
    .into()
}

fn watch_row(stock: &Stock, stock_item: &StockItem, hide_spark: bool, env: &Env) -> fuyu_plugin::Row {
    let scheme = stock.effective_color(env);
    let quote = stock.quotes.get(&stock_item.id);
    let series_opt = stock.trends.get(&stock_item.id);
    let now_ms = env.now_ms() as i64;
    let offset_min = stock.utc_offset_minutes(env);
    let trend = trend_of(quote);
    let tone = tone_of(trend, scheme);
    let code_text = format!("{} {}", market_badge(stock_item), stock_item.code.replace('_', "."));
    let mut item = row_item(stock_item.id.as_str(), stock_item.name.as_str())
        .meta(text(code_text).tone(Tone::Dim).size(Size::Xs))
        .on(Act::Select(stock_item.id.clone()));
    if let Some(at) = quote.and_then(|q| q.time) {
        let clock = quote_clock(at, now_ms, offset_min);
        item = item.meta(text(env.tf("status.quoteTime", &[("clock", &clock)])).tone(Tone::Dim).size(Size::Xs));
    }
    if !hide_spark
        && let Some(found) = series_opt.filter(|s| s.points.len() >= 2)
    {
        let spark = chart(env.tf("chart.spark", &[("name", &stock_item.name)]), ChartKind::Spark)
            .series(series(&stock_item.name, found.points.iter().copied()).tone(chart_tone_of(trend, scheme)))
            .height(20);
        item = item.trail(spark);
    }
    if let Some(q) = quote.filter(|q| q.price.is_some()) {
        item = item
            .trail(text(format_price(q.price)))
            .trail(badge(format_percent(q.percent)).tone(tone));
    } else {
        item = item.trail(text(env.t("quote.none")).tone(Tone::Dim).size(Size::S));
    }
    item
}

fn split_view(stock: &Stock, active: &StockItem, status: FeedStatus, env: &Env) -> Node {
    let scheme = stock.effective_color(env);
    let quote = stock.quotes.get(&active.id);
    let series_opt = stock.trends.get(&active.id);
    let trend = trend_of(quote);
    let tone = tone_of(trend, scheme);
    let has_quote = quote.is_some_and(|q| q.price.is_some());
    let pre_close = quote.and_then(|q| q.pre_close).or_else(|| series_opt.and_then(|s| s.pre_close));

    let (status_text, status_tone) = status_words(stock, status, env);
    let mut focus_head = vec![
        Node::from(text(active.name.as_str()).bold()),
        badge(market_badge(active)).into(),
        text(active.code.replace('_', ".")).tone(Tone::Dim).size(Size::S).grow().into(),
    ];
    if !status_text.is_empty() {
        focus_head.push(text(status_text).tone(status_tone).size(Size::Xs).into());
    }

    let hero = if has_quote { format_price(quote.and_then(|q| q.price)) } else { "--".to_owned() };
    let mut price_row = vec![Node::from(metric(hero).size(Size::L))];
    if let Some(q) = quote.filter(|q| q.price.is_some()) {
        price_row.push(text(format_change(q.change, q.price)).tone(tone).size(Size::S).into());
        price_row.push(badge(format_percent(q.percent)).tone(tone).into());
    }

    let metrics = row([
        Node::from(text(format!("{} {}", env.t("quote.open"), format_price(quote.and_then(|q| q.open)))).tone(Tone::Dim).size(Size::Xs)),
        text(format!("{} {}", env.t("quote.high"), format_price(quote.and_then(|q| q.high)))).tone(Tone::Dim).size(Size::Xs).into(),
        text(format!("{} {}", env.t("quote.low"), format_price(quote.and_then(|q| q.low)))).tone(Tone::Dim).size(Size::Xs).into(),
        text(format!("{} {}", env.t("quote.preClose"), format_price(pre_close))).tone(Tone::Dim).size(Size::Xs).into(),
    ])
    .gap(Size::S)
    .wrap();

    let mut focus_blocks = vec![
        Node::from(row(focus_head).gap(Size::Xs).align(Align::Center).wrap()),
        row(price_row).gap(Size::S).align(Align::Center).wrap().into(),
        focus_chart_or_range(active, quote, series_opt, scheme, env),
        metrics.into(),
    ];
    if let Some(src) = stock.source {
        let name = env.t(src.text_key());
        focus_blocks.push(text(env.tf("status.sourceNote", &[("name", &name)])).tone(Tone::Dim).size(Size::Xs).into());
    }
    let focus_card = column(focus_blocks).card().gap(Size::S).grow();

    let width = env.frame().width;
    let narrow = width > 0 && width <= 520;
    let rows = stock.stocks.iter().map(|item| watch_row(stock, item, narrow, env));
    let list_node = List::of(WATCHLIST_ID, rows).name(env.t("page.watchlist"));
    let right_panel = column([panel_header(stock, status, narrow, None, env), list_node.into()]).gap(Size::S).grow();

    if narrow {
        column([Node::from(right_panel), focus_card.into()]).gap(Size::S).into()
    } else {
        let mut layout = row([Node::from(focus_card), right_panel.into()]).gap(Size::M);
        layout.narrow = 520;
        layout.into()
    }
}

fn table_view(stock: &Stock, status: FeedStatus, env: &Env) -> Node {
    let scheme = stock.effective_color(env);
    let width = env.frame().width;
    let narrow = width > 0 && width <= 580;

    let filter_tabs = tabs(
        stock.table_filter.id().to_owned(),
        [
            Tab { id: "all".into(), label: env.t("filter.all").to_owned(), ..Tab::default() },
            Tab { id: "cn".into(), label: env.t("filter.cn").to_owned(), ..Tab::default() },
            Tab { id: "hk".into(), label: env.t("filter.hk").to_owned(), ..Tab::default() },
            Tab { id: "us".into(), label: env.t("filter.us").to_owned(), ..Tab::default() },
        ],
    )
    .on(Act::TableFilter);

    let apply_wide = |col: fuyu_plugin::view::TableColumn| match stock.column_widths.get(&col.id).copied() {
        Some(w) => col.wide(w),
        None => col,
    };

    let mut cols = vec![
        apply_wide(table_column("symbol", env.t("column.symbol")).share(2.0).sorts()),
        apply_wide(table_column("trend", env.t("column.trend")).fixed(84.0)),
        apply_wide(table_column("price", env.t("column.price")).end().sorts()),
    ];
    if !narrow {
        cols.push(apply_wide(table_column("change", env.t("column.change")).end().sorts()));
    }
    cols.push(apply_wide(table_column("percent", env.t("column.percent")).end().sorts()));
    if !narrow {
        cols.push(apply_wide(table_column("range", env.t("column.range")).end()));
    }

    let rows = stock
        .stocks
        .iter()
        .filter(|item| stock.table_filter.matches(market_of(&item.id)))
        .map(|item| {
            let quote = stock.quotes.get(&item.id);
            let trend = trend_of(quote);
            let tone = tone_of(trend, scheme);
            let has_quote = quote.is_some_and(|q| q.price.is_some());
            let symbol_label = format!("{} {} {}", market_badge(item), item.name, item.code.replace('_', "."));
            let trend_cell = match stock.trends.get(&item.id).filter(|s| s.points.len() >= 2) {
                Some(found) => {
                    let spark = chart(env.tf("chart.spark", &[("name", &item.name)]), ChartKind::Spark)
                        .series(series(&item.name, found.points.iter().copied()).tone(chart_tone_of(trend, scheme)))
                        .height(18);
                    table_cell(&item.name).node(spark)
                }
                None => table_cell("--").tone(Tone::Dim),
            };
            let price_cell = match quote.and_then(|q| q.price).filter(|p| p.is_finite()) {
                Some(p) => TableCell::number(format_price(Some(p)), p),
                None => table_cell("--").tone(Tone::Dim),
            };
            let mut cells = vec![table_cell(symbol_label), trend_cell, price_cell];
            if !narrow {
                let change_cell = match quote.and_then(|q| q.change).filter(|_| has_quote) {
                    Some(c) => TableCell::number(format_change(Some(c), quote.and_then(|q| q.price)), c).tone(tone),
                    None => table_cell("--").tone(Tone::Dim),
                };
                cells.push(change_cell);
            }
            let pct_cell = match quote.and_then(|q| q.percent).filter(|_| has_quote) {
                Some(pct) => TableCell::number(format_percent(Some(pct)), pct).tone(tone),
                None => table_cell("--").tone(Tone::Dim),
            };
            cells.push(pct_cell);
            if !narrow {
                let range_cell = match (quote.and_then(|q| q.low), quote.and_then(|q| q.high), quote.and_then(|q| q.price)) {
                    (Some(l), Some(h), Some(p)) if h > l => {
                        table_cell(format!("{} – {}", format_price(Some(l)), format_price(Some(h))))
                            .tone(if p >= l { Tone::Dim } else { Tone::Plain })
                    }
                    _ => table_cell("--").tone(Tone::Dim),
                };
                cells.push(range_cell);
            }
            table_row(item.id.as_str(), cells).on(Act::Select(item.id.clone()))
        });

    let mut tbl = table(TABLE_ID, cols)
        .name(env.t("page.table"))
        .rows(rows)
        .picks(Act::TablePick)
        .on_sort(Act::TableSort)
        .on_width(Act::TableResize);
    if let Some((col, down)) = &stock.table_sort {
        tbl = tbl.sort(col.clone(), *down);
    }

    column([panel_header(stock, status, true, Some(filter_tabs.into()), env), tbl.into()]).gap(Size::S).into()
}

pub fn island_page(stock: &Stock, env: &Env) -> Node {
    let Some(active) = stock.active_stock() else {
        let empty_node = empty(env.t("page.empty"))
            .icon("trending-up")
            .hint(env.t("page.emptyHint"))
            .action(button(env.t("page.goSettings")).primary().on(Act::OpenSettings));
        let mut blocks: Vec<Node> = vec![
            empty_node.into(),
            row([button(env.t("page.loadSample")).on(Act::RestoreSample)]).align(Align::Center).into(),
        ];
        blocks.extend(old_notice_node(stock, env));
        return column(blocks).gap(Size::S).into();
    };
    let status = stock.current_status(env);
    let body = match stock.effective_layout(env) {
        LayoutMode::Split => split_view(stock, active, status, env),
        LayoutMode::Table => table_view(stock, status, env),
    };
    let mut blocks = vec![body];
    blocks.extend(old_notice_node(stock, env));
    column(blocks).gap(Size::S).grow().into()
}
